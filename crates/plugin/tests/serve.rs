//! `ut plugin serve` against the pretend plugin: what keepane's server sends, as lines, and what
//! comes back (`docs/plan-plugin-serve.md`).

mod common;

use std::io::{BufReader, Write};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use serde_json::{Value, json};
use unifyterm_plugin::serve::{self, Served};

/// The longest a test waits for a line that should come.
const WAIT: Duration = Duration::from_secs(30);

/// What the bridge writes, a line at a time, to the test.
struct Lines {
    send: Sender<String>,
    kept: Vec<u8>,
}

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.kept.extend_from_slice(bytes);
        while let Some(at) = self.kept.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = self.kept.drain(..=at).collect();
            let _ = self.send.send(String::from_utf8_lossy(&line).trim_end().to_owned());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A bridge running on its own thread: what is written to it, what it said.
struct Bridge {
    to: Option<std::io::PipeWriter>,
    said: Receiver<String>,
    /// What it said that the test has not looked at yet.
    kept: Vec<Value>,
    next: u64,
    thread: Option<std::thread::JoinHandle<()>>,
    folder: tempfile::TempDir,
}

impl Bridge {
    /// The bridge with one plugin, `fake`, the pretend plugin with `args`.
    fn start(args: &[&str]) -> Self {
        let folder = tempfile::tempdir().expect("a folder");
        let served = Served {
            name: "fake".into(),
            command: common::fake(args),
            params: common::hello(folder.path().join("plugins").join("fake")),
            host: common::host(folder.path()),
        };
        let (reader, writer) = std::io::pipe().expect("a pipe");
        let (send, said) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            serve::serve(
                vec![served],
                "0.41.0",
                BufReader::new(reader),
                Box::new(Lines { send, kept: Vec::new() }),
                Box::new(std::io::sink()),
            );
        });
        Self { to: Some(writer), said, kept: Vec::new(), next: 0, thread: Some(thread), folder }
    }

    /// Asks `method` with `params`; its answer (the whole message).
    fn ask(&mut self, method: &str, params: &Value) -> Value {
        let id = self.send(method, params);
        self.answer_to(id)
    }

    /// Asks `method` with `params` and does not wait: the request's id.
    fn send(&mut self, method: &str, params: &Value) -> u64 {
        self.next += 1;
        let id = self.next;
        let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let to = self.to.as_mut().expect("still open");
        writeln!(to, "{line}").expect("written");
        id
    }

    /// The answer to the request `id`, keeping what else came.
    fn answer_to(&mut self, id: u64) -> Value {
        if let Some(at) = self.kept.iter().position(|message| message["id"] == json!(id)) {
            return self.kept.remove(at);
        }
        loop {
            let line =
                self.said.recv_timeout(WAIT).unwrap_or_else(|_| panic!("no answer to {id}; kept {:?}", self.kept));
            let message: Value = serde_json::from_str(&line).expect("a JSON line");
            if message["id"] == json!(id) {
                return message;
            }
            self.kept.push(message);
        }
    }

    /// The notifications `method` that came so far.
    fn told(&mut self, method: &str) -> Vec<Value> {
        while let Ok(line) = self.said.try_recv() {
            self.kept.push(serde_json::from_str(&line).expect("a JSON line"));
        }
        self.kept
            .iter()
            .filter(|message| message["method"] == json!(method))
            .map(|message| message["params"].clone())
            .collect()
    }

    fn hello(&mut self) {
        let greeted = self.ask("hello", &json!({"bridge": 1, "client": {"name": "test", "version": "0"}}));
        assert_eq!(greeted["result"], json!({"bridge": 1, "ut": "0.41.0", "protocol": 1}), "{greeted}");
    }

    /// Writes `bytes` as they are.
    fn write_raw(&mut self, bytes: &[u8]) {
        self.to.as_mut().expect("still open").write_all(bytes).expect("written");
    }

    /// Ends the bridge (its input closed) and waits for it.
    fn end(&mut self) {
        drop(self.to.take());
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the bridge ended");
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.end();
    }
}

fn code(message: &Value) -> i64 {
    message["error"]["code"].as_i64().unwrap_or_else(|| panic!("an error: {message}"))
}

fn call(bridge: &mut Bridge, method: &str, params: &Value) -> Value {
    bridge.ask("plugin/call", &json!({"plugin": "fake", "method": method, "params": params}))
}

#[test]
fn nothing_is_answered_before_hello_and_a_later_bridge_is_refused() {
    let mut bridge = Bridge::start(&[]);
    assert_eq!(code(&bridge.ask("plugins/list", &json!({}))), serve::WRONG_BRIDGE, "hello first");
    assert_eq!(code(&bridge.ask("hello", &json!({"bridge": 2}))), serve::WRONG_BRIDGE, "a later bridge");
    bridge.hello();
    let listed = bridge.ask("plugins/list", &json!({}));
    assert_eq!(listed["result"]["plugins"], json!([{"name": "fake", "state": "stopped"}]), "not started to be listed");
    assert_eq!(code(&bridge.ask("plugin/start", &json!({"plugin": "other"}))), serve::NO_PLUGIN);
    assert_eq!(code(&bridge.ask("later/thing", &json!({}))), -32601, "no such method");
}

#[test]
fn a_view_is_read_through_a_plugin_started_for_the_web() {
    let mut bridge = Bridge::start(&[]);
    bridge.hello();
    let listed = call(&mut bridge, "items/list", &json!({"view": "chats"}));
    let items = listed["result"]["items"].as_array().unwrap_or_else(|| panic!("items: {listed}"));
    assert_eq!(items.len(), 3, "the three chats: {listed}");
    let states: Vec<Value> = bridge.told("plugin/state").iter().map(|state| state["state"].clone()).collect();
    assert_eq!(states, [json!("starting"), json!("running")], "told as it started");
    let running = bridge.ask("plugin/start", &json!({"plugin": "fake"}));
    assert_eq!(running["result"]["state"], json!("running"));
    assert_eq!(running["result"]["manifest"]["startedFor"], json!("web"), "it said it knows the web page");
    let hello = std::fs::read_to_string(bridge.folder.path().join("plugins").join("fake").join("hello.json"))
        .expect("its hello kept");
    assert!(hello.contains("\"startedFor\":\"web\""), "{hello}");
}

#[test]
fn what_the_web_page_may_not_do_is_refused_by_the_bridge() {
    let mut bridge = Bridge::start(&[]);
    bridge.hello();
    let tool = call(&mut bridge, "tool/call", &json!({"name": "chats", "arguments": {}}));
    assert_eq!(code(&tool), serve::NOT_OFFERED, "an agent's: through ut mcp");
    let unknown = call(&mut bridge, "action/run", &json!({"action": "nothing", "view": "chats"}));
    assert_eq!(code(&unknown), serve::NOT_OFFERED);
    let elsewhere = call(&mut bridge, "action/run", &json!({"action": "jump", "view": "calendar", "item": "c1"}));
    assert_eq!(code(&elsewhere), serve::NOT_OFFERED, "jump is the chats' only");
    let reply = json!({"action": "reply", "view": "chats", "item": "c1", "compose": {"body": "on my way"}});
    let unasked = call(&mut bridge, "action/run", &reply);
    assert_eq!(code(&unasked), serve::NOT_CONFIRMED, "it sends: asked first");
    assert_eq!(unasked["error"]["data"]["confirm"], json!("Send this reply?"), "the question to show");
    let mut confirmed = reply;
    confirmed["confirmed"] = json!(true);
    let sent = call(&mut bridge, "action/run", &confirmed);
    assert_eq!(sent["result"]["note"], json!("sent to c1 (not really: a pretend plugin): on my way"), "{sent}");
}

#[test]
fn what_an_action_opens_comes_with_its_answer_for_the_phone() {
    let mut bridge = Bridge::start(&[]);
    bridge.hello();
    let signed = call(&mut bridge, "action/run", &json!({"action": "login", "view": "chats"}));
    assert_eq!(
        signed["result"]["opens"],
        json!([{"url": "https://example.com/fake-sign-in", "local": false}]),
        "{signed}"
    );
    assert!(bridge.told("plugin/notice").iter().all(|notice| notice["method"] != json!("host/open")), "not said twice");
    // A read is no action: nothing may be opened after it.
    let read = call(&mut bridge, "items/list", &json!({"view": "chats"}));
    assert!(read["result"].get("opens").is_none(), "{read}");
}

#[test]
fn a_plugin_that_does_not_know_the_web_page_is_outdated_and_not_started_again_unasked() {
    let mut bridge = Bridge::start(&["--no-web"]);
    bridge.hello();
    let refused = call(&mut bridge, "items/list", &json!({"view": "chats"}));
    assert_eq!(code(&refused), serve::NOT_RUNNING, "{refused}");
    assert!(refused["error"]["message"].as_str().is_some_and(|why| why.contains("update it")), "{refused}");
    let listed = bridge.ask("plugins/list", &json!({}));
    assert_eq!(listed["result"]["plugins"][0]["state"], json!("outdated"), "{listed}");
    let starts = bridge.told("plugin/state").iter().filter(|state| state["state"] == json!("starting")).count();
    let again = call(&mut bridge, "items/list", &json!({"view": "chats"}));
    assert_eq!(code(&again), serve::NOT_RUNNING);
    let after = bridge.told("plugin/state").iter().filter(|state| state["state"] == json!("starting")).count();
    assert_eq!(after, starts, "a call does not start it again: it would only fail again");
    let asked = bridge.ask("plugin/start", &json!({"plugin": "fake"}));
    assert_eq!(asked["result"]["state"], json!("outdated"), "plugin/start tries again (it may have been updated)");
    let tried = bridge.told("plugin/state").iter().filter(|state| state["state"] == json!("starting")).count();
    assert_eq!(tried, starts + 1);
}

#[test]
fn a_stopped_plugin_is_stopped_and_started_again_when_asked() {
    let mut bridge = Bridge::start(&[]);
    bridge.hello();
    assert_eq!(bridge.ask("plugin/start", &json!({"plugin": "fake"}))["result"]["state"], json!("running"));
    assert_eq!(bridge.ask("plugin/stop", &json!({"plugin": "fake"}))["result"], Value::Null);
    let listed = bridge.ask("plugins/list", &json!({}));
    assert_eq!(listed["result"]["plugins"][0]["state"], json!("stopped"), "not outdated: the bridge stopped it");
    let read = call(&mut bridge, "items/list", &json!({"view": "chats"}));
    assert!(read["result"]["items"].is_array(), "started again for a read: {read}");
}

#[test]
fn two_actions_at_once_each_get_what_they_opened() {
    let mut bridge = Bridge::start(&["--slow", "300"]);
    bridge.hello();
    assert_eq!(bridge.ask("plugin/start", &json!({"plugin": "fake"}))["result"]["state"], json!("running"));
    let login = json!({"plugin": "fake", "method": "action/run", "params": {"action": "login", "view": "chats"}});
    let (first, second) = (bridge.send("plugin/call", &login), bridge.send("plugin/call", &login));
    let opened = json!([{"url": "https://example.com/fake-sign-in", "local": false}]);
    for id in [first, second] {
        let answer = bridge.answer_to(id);
        assert_eq!(answer["result"]["opens"], opened, "{answer}");
    }
    assert!(
        bridge.told("plugin/notice").iter().all(|notice| notice["method"] != json!("host/open")),
        "none said apart"
    );
}

#[test]
fn a_line_that_is_not_utf_8_is_answered_as_unreadable_and_the_next_is_read() {
    let mut bridge = Bridge::start(&[]);
    bridge.hello();
    bridge.write_raw(&[0xff, 0xfe, b'\n']);
    let listed = bridge.ask("plugins/list", &json!({}));
    assert!(listed["result"]["plugins"].is_array(), "still read after it: {listed}");
    let unreadable: Vec<&Value> =
        bridge.kept.iter().filter(|message| message["error"]["code"] == json!(-32700)).collect();
    assert_eq!(unreadable.len(), 1, "{:?}", bridge.kept);
}

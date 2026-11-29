//! A pretend plugin, for tests and for trying UnifyTerm's side by hand (as `fake_mailbox` is for
//! the mail): one inbox view of three chats, a reply that asks first, and nothing real behind it.
//! It can be told to go wrong, to see how UnifyTerm takes it:
//!
//!   `fake_plugin [OPTION...]`, each of these:
//!
//! --protocol N       say this protocol version
//! --garbage          write a line that is no message before each answer
//! --slow MS          wait this long before each answer
//! --crash-after N    end, unasked, after N answers
//! --notify-every MS  tell of a new message (and the unread count) this often
//! --stderr           write a line on standard error first, and one for the log (`host/log`)
//! --sloppy           offer an action that sends and asks nothing first
//! --long             write a line longer than a message may be before each answer
//! --deaf             read nothing more after the hello (and end a minute later)
//! --till-eof         answer shutdown but end only when its standard input closes

use std::io::{BufRead as _, Write as _};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use unifyterm_plugin::types::{Badge, Log, Notify};
use unifyterm_plugin::wire::{self, Incoming, Notice};

/// How long `--deaf` reads nothing before it ends.
const DEAF_FOR: Duration = Duration::from_secs(60);

/// The times of the pretend messages (milliseconds since 1970).
const LIN_ASKED: i64 = 1_764_384_120_000;
const LIN_BEFORE: i64 = 1_764_383_880_000;
const OPS_SAID: i64 = 1_764_380_100_000;
const ALEX_SAID: i64 = 1_764_300_000_000;

/// A way it was told to go wrong that takes no number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrong {
    Garbage,
    Stderr,
    Sloppy,
    Long,
    Deaf,
    TillEof,
}

#[derive(Debug, Default)]
struct Asked {
    protocol: Option<u64>,
    slow: Option<u64>,
    crash_after: Option<u64>,
    notify_every: Option<u64>,
    wrong: Vec<Wrong>,
}

impl Asked {
    fn is(&self, wrong: Wrong) -> bool {
        self.wrong.contains(&wrong)
    }
}

fn asked() -> Asked {
    let mut asked = Asked::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut number = || args.next().and_then(|text| text.parse().ok());
        match arg.as_str() {
            "--protocol" => asked.protocol = number(),
            "--slow" => asked.slow = number(),
            "--crash-after" => asked.crash_after = number(),
            "--notify-every" => asked.notify_every = number(),
            "--garbage" => asked.wrong.push(Wrong::Garbage),
            "--stderr" => asked.wrong.push(Wrong::Stderr),
            "--sloppy" => asked.wrong.push(Wrong::Sloppy),
            "--long" => asked.wrong.push(Wrong::Long),
            "--deaf" => asked.wrong.push(Wrong::Deaf),
            "--till-eof" => asked.wrong.push(Wrong::TillEof),
            other => {
                eprintln!("fake_plugin: unknown argument {other}");
                std::process::exit(2);
            }
        }
    }
    asked
}

/// One line out; the lines of the thread that tells of new messages are not mixed into it.
fn send(out: &Mutex<std::io::Stdout>, line: &str) {
    let mut out = out.lock().expect("lock poisoned");
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn manifest(asked: &Asked) -> Value {
    let mut actions = vec![
        json!({"id": "reply", "title": "Reply", "key": "r", "on": "thread", "sends": true,
               "confirm": "Send this reply?", "input": "compose"}),
        json!({"id": "read", "title": "Mark read", "key": "U", "on": "item"}),
        json!({"id": "jump", "title": "Go to the mention", "key": "J", "on": "item", "views": ["chats"]}),
    ];
    if asked.is(Wrong::Sloppy) {
        actions.push(json!({"id": "send-now", "title": "Send now", "on": "thread", "sends": true}));
    }
    json!({
        "protocol": asked.protocol.unwrap_or(u64::from(unifyterm_plugin::PROTOCOL)),
        "name": "fake", "title": "Fake chats", "version": "0.1.0", "icon": "F", "accent": "cyan",
        "views": [{"id": "chats", "kind": "inbox", "title": "Chats", "filters": ["All", "Unread"], "initials": true},
                  {"id": "mentions", "kind": "inbox", "title": "@"}],
        "actions": actions,
        "tools": [{"name": "chats", "title": "Recent chats", "readOnly": true},
                  {"name": "send", "title": "Send a message"}]
    })
}

fn answer(method: &str, params: &Value, asked: &Asked, data_dir: &Mutex<String>) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => {
            if let Some(dir) = params.get("dataDir").and_then(Value::as_str) {
                dir.clone_into(&mut data_dir.lock().expect("lock poisoned"));
            }
            Ok(manifest(asked))
        }
        "items/list" if params.get("view").and_then(Value::as_str) == Some("mentions") => Ok(json!({"items": [
            {"id": "m1", "title": "Mention", "subtitle": "@you the build is green", "time": OPS_SAID}
        ]})),
        "items/list" => Ok(json!({"items": [
            {"id": "c1", "title": "Lin", "subtitle": "Can the release move to Thursday?", "time": LIN_ASKED, "unread": true,
             "tags": [{"text": "release", "color": "red"}], "waiting": "you"},
            {"id": "c2", "title": "Ops", "subtitle": "The download page is back", "time": OPS_SAID, "unread": true},
            {"id": "c3", "title": "Alex", "subtitle": "I will read it and answer", "time": ALEX_SAID}
        ]})),
        "thread/get" => {
            let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
            // Ops' conversation has an answer waiting, written but not sent.
            let draft = (id == "c2").then_some("Thanks: the page is back on our side too.");
            Ok(json!({"id": id, "title": "Lin", "people": ["Lin"], "draft": draft, "messages": [
                {"id": "m1", "author": "Lin", "time": LIN_BEFORE, "text": "The release was Friday; marketing asks for Thursday morning."},
                {"id": "m2", "author": "Lin", "time": LIN_ASKED, "text": "Can the build and the tests make it?",
                 "files": [{"name": "plan.txt", "bytes": 12}]}
            ]}))
        }
        "file/get" => {
            let folder = data_dir.lock().expect("lock poisoned").clone();
            if folder.is_empty() {
                return Err((wire::INVALID_PARAMS, "no folder was given".into()));
            }
            let path = std::path::Path::new(&folder).join("plan.txt");
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(&path, "the plan\n"))
                .map_err(|error| (1, error.to_string()))?;
            Ok(json!({"path": path}))
        }
        "action/run" => match params.get("action").and_then(Value::as_str) {
            Some("reply") => {
                let body = params.pointer("/compose/body").and_then(Value::as_str).unwrap_or_default();
                let item = params.get("item").and_then(Value::as_str).unwrap_or("nothing");
                Ok(json!({"note": format!("sent to {item} (not really: a pretend plugin): {body}")}))
            }
            Some("read") => Ok(json!({"note": "read"})),
            Some("jump") => Ok(json!({"note": "there", "open": {"view": "mentions", "item": "m1"}})),
            other => Err((wire::INVALID_PARAMS, format!("no action {other:?}"))),
        },
        "shutdown" => Ok(Value::Null),
        other => Err((wire::METHOD_NOT_FOUND, format!("no method {other}"))),
    }
}

fn main() {
    let asked = asked();
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let data_dir = Mutex::new(String::new());
    if asked.is(Wrong::Stderr) {
        eprintln!("fake_plugin: started");
        if let Ok(line) = Notice::Log(Log { text: "fake_plugin: a line for the log".into() }).line() {
            send(&out, &line);
        }
    }
    if let Some(every) = asked.notify_every {
        let out = Arc::clone(&out);
        std::thread::spawn(move || {
            let mut count = 2;
            loop {
                std::thread::sleep(Duration::from_millis(every));
                count += 1;
                let notify = Notice::Notify(Notify {
                    view: "chats".into(),
                    item: Some("c1".into()),
                    title: "Lin".into(),
                    body: "One more thing".into(),
                });
                let badge = Notice::Badge(Badge { view: "chats".into(), count });
                for notice in [notify, badge] {
                    if let Ok(line) = notice.line() {
                        send(&out, &line);
                    }
                }
            }
        });
    }
    let mut answered = 0;
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(Incoming::Request { id, method, params }) = wire::decode(&line) else { continue };
        if let Some(slow) = asked.slow {
            std::thread::sleep(Duration::from_millis(slow));
        }
        if asked.is(Wrong::Garbage) {
            send(&out, "this is not a message");
        }
        if asked.is(Wrong::Long) {
            send(
                &out,
                &format!(
                    "{{\"jsonrpc\":\"2.0\",\"method\":\"host/log\",\"params\":{{\"text\":\"{}\"}}}}",
                    "x".repeat(wire::LINE_MOST)
                ),
            );
        }
        let reply = match answer(&method, &params, &asked, &data_dir) {
            Ok(result) => wire::response(&id, &result),
            Err((code, message)) => wire::error_response(&id, code, &message),
        };
        if let Ok(reply) = reply {
            send(&out, &reply);
        }
        answered += 1;
        if asked.is(Wrong::Deaf) {
            std::thread::sleep(DEAF_FOR);
            break;
        }
        if (method == "shutdown" && !asked.is(Wrong::TillEof)) || asked.crash_after.is_some_and(|most| answered >= most)
        {
            break;
        }
    }
}

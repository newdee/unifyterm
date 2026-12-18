//! `ut plugin serve` (0.41, `docs/plan-plugin-serve.md`): the plugins of the settings, for
//! keepane's web page. keepane's server speaks JSON-RPC 2.0 with it, one message a line, on its
//! standard input and output; it starts a plugin the first time one of its views is asked for
//! (`startedFor: "web"`), passes on what is asked and what the plugin says, and answers what the
//! plugin asks of UnifyTerm here (its secrets; never the person: `person/confirm` is `cannot`).
//!
//! What the web page may not do is refused here, not only in keepane: an action it does not know,
//! one that asks first without `confirmed`, a method that is not a view's read or an action. A
//! plugin that does not say back `startedFor: "web"` is not used (`outdated`): run so, it would
//! show nothing and write the window's files.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::net::IpAddr;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::host::{Host, Open};
use crate::manifest::Manifest;
use crate::runtime::{self, Answer, Ask, Event, Request, Restart, Spec, Stop};
use crate::types::InitializeParams;
use crate::wire::{self, Incoming, Notice};

/// The version of what is said here (`hello`'s `bridge`): raised only when a request, a
/// notification or an error of this bridge changes in a way the other side cannot pass over.
pub const BRIDGE: u32 = 1;

/// The bridge's version is not the one the other side speaks, or it has not said hello yet.
pub const WRONG_BRIDGE: i64 = -32001;
/// No plugin of that name in the settings.
pub const NO_PLUGIN: i64 = -32002;
/// A method or an action the web page may not use.
pub const NOT_OFFERED: i64 = -32003;
/// The plugin is not running: it did not start, or it does not know the web page.
pub const NOT_RUNNING: i64 = -32004;
/// The action asks first, and was sent without `confirmed`.
pub const NOT_CONFIRMED: i64 = -32005;
/// What the plugin refused, or could not answer (its words, or why).
pub const REFUSED: i64 = crate::host::REFUSED;
const PARSE_ERROR: i64 = -32700;

/// How long `plugin/start` waits for a plugin's hello: its own wait for the hello, and a little.
const START_WAIT: Duration = Duration::from_secs(15);

/// The plugins' reads the web page may ask: they change nothing but what the plugin marks read.
const READS: [&str; 13] = [
    "items/list",
    "thread/get",
    "rows/list",
    "row/get",
    "stats/get",
    "log/open",
    "log/close",
    "file/get",
    "people/suggest",
    "sources/list",
    "events/list",
    "series/list",
    "spans/list",
];
/// The one change: an action the person chose.
const ACTION: &str = "action/run";

/// A plugin of the settings, as it is started here.
#[derive(Debug, Clone)]
pub struct Served {
    /// Its name in the settings.
    pub name: String,
    pub command: Vec<String>,
    /// What it is greeted with: `started_for` is made [`crate::types::StartedFor::Web`] here.
    pub params: InitializeParams,
    /// Answers what it asks: its secrets.
    pub host: Host,
}

/// How a plugin is, as the web page is told.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Not started yet, or stopped.
    Stopped,
    /// Started, its hello not yet come.
    Starting,
    Running,
    /// It ended or did not start: it is started again at `again`.
    Failed,
    /// It does not know the web page: started again only when asked (`plugin/start`).
    Outdated,
}

/// A plugin as `plugins/list`, `plugin/start` and `plugin/state` give it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub name: String,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// When it is started again, in milliseconds since 1970 (UTC), when it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub again: Option<crate::types::Millis>,
    /// What it offers, as checked, while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<Box<Manifest>>,
    /// What of its manifest was left out, and why, one line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// `hello`: the first request, with the bridge the other side speaks.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Hello {
    pub bridge: u32,
    /// Who speaks (for the log).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<Client>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Client {
    pub name: String,
    #[serde(default)]
    pub version: String,
}

/// `hello`'s answer: the bridge, UnifyTerm's version, the plugin protocol's.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Greeted {
    pub bridge: u32,
    pub ut: String,
    pub protocol: u32,
}

/// `plugins/list`'s answer: every plugin of the settings, started or not.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
pub struct Listed {
    pub plugins: Vec<Shown>,
}

/// `plugin/start` and `plugin/stop`: the plugin named.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Named {
    pub plugin: String,
}

/// `plugin/call`: a method of the plugin protocol, asked of the plugin `plugin`; `params` and the
/// answer are the protocol's (`x-methods`), `action/run`'s answer is [`ActionAnswer`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
pub struct Called {
    pub plugin: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// `plugin/notice`: what a plugin said, as it said it (`method` and `params` are the protocol's),
/// or `host/open` that came after its action was answered.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
pub struct PluginNotice {
    pub plugin: String,
    pub method: String,
    pub params: Value,
}

/// What the plugin asked to open, as the web page is given it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "BridgeOpened")]
pub enum Opened {
    /// An address; `local` when it is this machine's (a sign-in's way back: done on the computer).
    Url { url: String, local: bool },
    /// A file or folder on the computer; `folder` when it is one (nothing to show on the phone).
    Path {
        #[schemars(extend("x-ut-path" = true))]
        path: String,
        folder: bool,
    },
}

/// `action/run`'s answer through the bridge: the plugin's, with what it opened meanwhile.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct ActionAnswer {
    #[serde(flatten)]
    pub done: crate::types::ActionDone,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opens: Vec<Opened>,
}

/// The `data` of the error [`NOT_CONFIRMED`]: the question to show the person.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Confirming {
    pub confirm: String,
}

impl Shown {
    fn stopped(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            state: State::Stopped,
            why: None,
            again: None,
            manifest: None,
            left_out: Vec::new(),
        }
    }
}

/// A plugin's run here: how to stop it, where to ask it, its thread.
struct Run {
    stop: Arc<Stop>,
    asks: Sender<Request>,
    thread: Option<JoinHandle<()>>,
}

struct Slot {
    served: Served,
    shown: Shown,
    run: Option<Run>,
    /// Stopped by the bridge: its end is a stop, not an outdated plugin.
    stopping: bool,
    /// How many of its actions are being answered: what it opens meanwhile goes with them (each
    /// answer takes what came until it, so none is lost when two overlap).
    acting: u32,
    opens: Vec<Open>,
}

/// What every thread here shares.
struct Shared {
    slots: Mutex<BTreeMap<String, Slot>>,
    changed: Condvar,
    out: Mutex<Box<dyn Write + Send>>,
    /// The bridge's own lines for the log (a plugin's standard error, what it said wrong).
    log: Mutex<Box<dyn Write + Send>>,
}

impl Shared {
    fn slots(&self) -> MutexGuard<'_, BTreeMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `message`, one line.
    fn say(&self, message: &Value) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(out, "{message}").and_then(|()| out.flush());
    }

    fn log(&self, line: &str) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(log, "{line}");
    }

    fn notify(&self, method: &str, params: &Value) {
        self.say(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    fn answer(&self, id: &Value, result: Result<Value, Refusal>) {
        match result {
            Ok(result) => self.say(&json!({"jsonrpc": "2.0", "id": id, "result": result})),
            Err(refusal) => {
                let mut error = json!({"code": refusal.code, "message": refusal.message});
                if let Some(data) = refusal.data {
                    error["data"] = data;
                }
                self.say(&json!({"jsonrpc": "2.0", "id": id, "error": error}));
            }
        }
    }

    /// What the plugin `name`'s run tells, as it happens.
    fn told(&self, name: &str, event: Event) {
        let mut slots = self.slots();
        let Some(slot) = slots.get_mut(name) else { return };
        match event {
            Event::Up { manifest, left_out } => {
                slot.shown =
                    Shown { state: State::Running, manifest: Some(manifest), left_out, ..Shown::stopped(name) };
                self.state_changed(slot);
            }
            Event::Down { why, again_in: Some(wait) } => {
                let again = SystemTime::now().checked_add(wait).map(millis);
                slot.shown = Shown { state: State::Failed, why: Some(why), again, ..Shown::stopped(name) };
                self.state_changed(slot);
            }
            Event::Down { why, again_in: None } => {
                slot.shown = if slot.stopping {
                    Shown::stopped(name)
                } else {
                    Shown { state: State::Outdated, why: Some(why), ..Shown::stopped(name) }
                };
                self.state_changed(slot);
            }
            Event::Notice(notice) => {
                if let Notice::ManifestChanged(manifest) = &notice {
                    slot.shown.manifest = Some(manifest.clone());
                }
                if let Some((method, params)) = passed_on(&notice) {
                    self.notice(PluginNotice { plugin: name.to_owned(), method: method.to_owned(), params });
                }
            }
            Event::Log(line) => self.log(&format!("{name}: {line}")),
            Event::Open(open) => {
                if slot.acting > 0 {
                    slot.opens.push(open);
                } else {
                    // Asked for after its action was answered (within the moment it may): said apart.
                    let params = serde_json::to_value(opened(&open)).unwrap_or(Value::Null);
                    self.notice(PluginNotice { plugin: name.to_owned(), method: "host/open".to_owned(), params });
                }
            }
        }
        drop(slots);
        self.changed.notify_all();
    }

    fn notice(&self, notice: PluginNotice) {
        self.notify("plugin/notice", &serde_json::to_value(notice).unwrap_or(Value::Null));
    }

    fn state_changed(&self, slot: &Slot) {
        self.notify("plugin/state", &serde_json::to_value(&slot.shown).unwrap_or(Value::Null));
    }

    /// The plugin `name`'s thread has ended: it is no longer run.
    fn ended(&self, name: &str) {
        let mut slots = self.slots();
        if let Some(slot) = slots.get_mut(name) {
            slot.run = None;
            slot.stopping = false;
            if matches!(slot.shown.state, State::Starting | State::Running | State::Failed) {
                slot.shown = Shown::stopped(name);
                self.state_changed(slot);
            }
        }
        drop(slots);
        self.changed.notify_all();
    }
}

/// A refusal, as JSON-RPC's error says it.
#[derive(Debug, Clone, PartialEq)]
struct Refusal {
    code: i64,
    message: String,
    data: Option<Value>,
}

fn refusal(code: i64, message: impl Into<String>) -> Refusal {
    Refusal { code, message: message.into(), data: None }
}

/// The notice's method and parameters, when the web page is told it: not a count, not a new
/// thing (no news on the web page), not a line for the log, not one this version does not know.
fn passed_on(notice: &Notice) -> Option<(&'static str, Value)> {
    let value = |what: Result<Value, serde_json::Error>| what.unwrap_or(Value::Null);
    Some(match notice {
        Notice::ViewChanged(changed) => ("view/changed", value(serde_json::to_value(changed))),
        Notice::Status(status) => ("status", value(serde_json::to_value(status))),
        Notice::LogLines(lines) => ("log/lines", value(serde_json::to_value(lines))),
        Notice::LogEnded(ended) => ("log/ended", value(serde_json::to_value(ended))),
        Notice::ChartPoints(points) => ("chart/points", value(serde_json::to_value(points))),
        Notice::ManifestChanged(manifest) => ("manifest/changed", value(serde_json::to_value(manifest))),
        Notice::Badge(_) | Notice::Notify(_) | Notice::Log(_) | Notice::Unknown(_) => return None,
    })
}

/// A time as milliseconds since 1970.
fn millis(time: SystemTime) -> crate::types::Millis {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// What the plugin asked to open, as the web page is given it: an address, said `local` when it
/// is this machine's (a sign-in's way back: done on the computer); a path, said `folder` when it
/// is one (nothing to show on the phone).
fn opened(open: &Open) -> Opened {
    match open {
        Open::Url(url) => Opened::Url { url: url.clone(), local: local(url) },
        Open::Path(path) => Opened::Path { path: path.display().to_string(), folder: path.is_dir() },
    }
}

/// Whether the address `url` is of this machine: `localhost`, a loopback address.
fn local(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = if let Some(bracketed) = host.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or_default()
    } else {
        host.rsplit_once(':')
            .map_or(host, |(name, port)| if port.chars().all(|c| c.is_ascii_digit()) { name } else { host })
    };
    let host = host.to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Serves the plugins `plugins` on `input` and `output` until `input` ends, then stops them all;
/// `version` is UnifyTerm's; the bridge's own lines go to `log`.
pub fn serve(
    plugins: Vec<Served>,
    version: &str,
    input: impl BufRead,
    output: Box<dyn Write + Send>,
    log: Box<dyn Write + Send>,
) {
    let slots = plugins
        .into_iter()
        .map(|mut served| {
            served.params.started_for = crate::types::StartedFor::Web;
            let shown = Shown::stopped(&served.name);
            let name = served.name.clone();
            (name, Slot { served, shown, run: None, stopping: false, acting: 0, opens: Vec::new() })
        })
        .collect();
    let shared = Arc::new(Shared {
        slots: Mutex::new(slots),
        changed: Condvar::new(),
        out: Mutex::new(output),
        log: Mutex::new(log),
    });
    let mut hello = false;
    let mut calls: Vec<JoinHandle<()>> = Vec::new();
    for line in wire::lines(input) {
        let line = match line {
            wire::Line::Text(text) if text.trim().is_empty() => continue,
            wire::Line::Text(text) => text,
            wire::Line::TooLong => {
                let why = format!("a line of more than {} bytes: not read", wire::LINE_MOST);
                shared.answer(&Value::Null, Err(refusal(PARSE_ERROR, why)));
                continue;
            }
        };
        let (id, method, params) = match wire::decode(&line) {
            Ok(Incoming::Request { id, method, params }) => (id, method, params),
            // Nothing here is a notification or an answer the bridge waits for.
            Ok(_) => continue,
            Err(error) => {
                shared.answer(&Value::Null, Err(refusal(PARSE_ERROR, format!("{error:#}"))));
                continue;
            }
        };
        if method == "hello" {
            let result = greet(&params, version);
            if let Ok(Hello { client: Some(client), .. }) = serde_json::from_value(params) {
                shared.log(&format!("hello from {} {}", client.name, client.version));
            }
            hello = hello || result.is_ok();
            shared.answer(&id, result);
            continue;
        }
        if !hello {
            shared.answer(&id, Err(refusal(WRONG_BRIDGE, format!("say hello first (bridge {BRIDGE})"))));
            continue;
        }
        // What may wait for a plugin is answered on a thread of its own: another plugin is not held up.
        let for_call = Arc::clone(&shared);
        let call = std::thread::Builder::new().name(format!("serve {method}")).spawn(move || {
            let result = request(&for_call, &method, &params);
            for_call.answer(&id, result);
        });
        match call {
            Ok(call) => calls.push(call),
            Err(error) => shared.log(&format!("no thread to answer a request: {error}")),
        }
        calls.retain(|call| !call.is_finished());
    }
    stop_all(&shared);
    for call in calls {
        let _ = call.join();
    }
}

/// `hello`'s answer, when the other side speaks this bridge.
fn greet(params: &Value, version: &str) -> Result<Value, Refusal> {
    let asked = serde_json::from_value::<Hello>(params.clone()).map(|hello| hello.bridge);
    if asked.as_ref().ok() != Some(&BRIDGE) {
        let asked = asked.map_or_else(|error| error.to_string(), |bridge| bridge.to_string());
        return Err(refusal(WRONG_BRIDGE, format!("this ut speaks bridge {BRIDGE}, and was asked for {asked}")));
    }
    let greeted = Greeted { bridge: BRIDGE, ut: version.to_owned(), protocol: crate::PROTOCOL };
    serde_json::to_value(greeted).map_err(|error| refusal(REFUSED, error.to_string()))
}

fn read<T: for<'de> Deserialize<'de>>(params: &Value) -> Result<T, Refusal> {
    serde_json::from_value(params.clone()).map_err(|error| refusal(wire::INVALID_PARAMS, error.to_string()))
}

/// The answer to `method` with `params`, after hello.
fn request(shared: &Arc<Shared>, method: &str, params: &Value) -> Result<Value, Refusal> {
    match method {
        "plugins/list" => {
            let slots = shared.slots();
            let listed = Listed { plugins: slots.values().map(|slot| slot.shown.clone()).collect() };
            serde_json::to_value(listed).map_err(|error| refusal(REFUSED, error.to_string()))
        }
        "plugin/start" => {
            let Named { plugin } = read(params)?;
            let shown = start(shared, &plugin, Again::Outdated)?;
            serde_json::to_value(shown).map_err(|error| refusal(REFUSED, error.to_string()))
        }
        "plugin/stop" => {
            let Named { plugin } = read(params)?;
            stop(shared, &plugin)?;
            Ok(Value::Null)
        }
        "plugin/call" => {
            let called: Called = read(params)?;
            call(shared, &called)
        }
        other => Err(refusal(wire::METHOD_NOT_FOUND, format!("no method {other}"))),
    }
}

/// Whether a plugin that does not know the web page is started again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Again {
    /// It is (`plugin/start`: the person may have updated it).
    Outdated,
    /// It is not (`plugin/call`: it would only fail again).
    NotOutdated,
}

/// The plugin `name` started, when it does not run, and its hello waited for: how it is then.
fn start(shared: &Arc<Shared>, name: &str, again: Again) -> Result<Shown, Refusal> {
    let mut slots = shared.slots();
    let slot = slots.get_mut(name).ok_or_else(|| refusal(NO_PLUGIN, format!("no plugin {name} in the settings")))?;
    let startable = match slot.shown.state {
        State::Stopped => true,
        State::Outdated => again == Again::Outdated,
        State::Starting | State::Running | State::Failed => false,
    };
    if startable && slot.run.is_none() {
        launch(shared, slot);
    }
    let until = Instant::now() + START_WAIT;
    loop {
        let slot = slots.get(name).ok_or_else(|| refusal(NO_PLUGIN, format!("no plugin {name} in the settings")))?;
        if slot.shown.state != State::Starting {
            return Ok(slot.shown.clone());
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(slot.shown.clone());
        }
        slots = shared.changed.wait_timeout(slots, left).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Starts the plugin of `slot` on a thread of its own.
fn launch(shared: &Arc<Shared>, slot: &mut Slot) {
    let name = slot.served.name.clone();
    if let Err(error) = std::fs::create_dir_all(&slot.served.params.data_dir) {
        slot.shown = Shown { state: State::Failed, why: Some(format!("its folder: {error}")), ..Shown::stopped(&name) };
        shared.state_changed(slot);
        return;
    }
    let spec = Spec {
        command: slot.served.command.clone(),
        params: slot.served.params.clone(),
        restart: Restart::default(),
        answer_within: crate::client::CALL_WAIT,
        act_within: runtime::ACTION_WAIT,
        host: slot.served.host.clone(),
    };
    let stop = Arc::new(Stop::default());
    let (asks, asked) = mpsc::channel::<Request>();
    let (running, for_thread) = (Arc::clone(&stop), Arc::clone(shared));
    let label = name.clone();
    let thread = std::thread::Builder::new().name(format!("plugin {name}")).spawn(move || {
        runtime::run(&spec, &running, &asked, &mut |event| for_thread.told(&label, event));
        for_thread.ended(&label);
    });
    match thread {
        Ok(thread) => {
            slot.run = Some(Run { stop, asks, thread: Some(thread) });
            slot.stopping = false;
            slot.shown = Shown { state: State::Starting, ..Shown::stopped(&name) };
            shared.state_changed(slot);
        }
        Err(error) => {
            slot.shown = Shown {
                state: State::Failed,
                why: Some(format!("no thread to run it: {error}")),
                ..Shown::stopped(&name)
            };
            shared.state_changed(slot);
        }
    }
}

/// The plugin `name` stopped, and its end waited for.
fn stop(shared: &Arc<Shared>, name: &str) -> Result<(), Refusal> {
    let thread = {
        let mut slots = shared.slots();
        let slot =
            slots.get_mut(name).ok_or_else(|| refusal(NO_PLUGIN, format!("no plugin {name} in the settings")))?;
        match slot.run.as_mut() {
            Some(run) => {
                run.stop.stop();
                let thread = run.thread.take();
                slot.stopping = true;
                thread
            }
            None => None,
        }
    };
    if let Some(thread) = thread {
        let _ = thread.join();
    }
    Ok(())
}

/// Every plugin stopped, and their ends waited for.
fn stop_all(shared: &Arc<Shared>) {
    let names: Vec<String> = shared.slots().keys().cloned().collect();
    for name in names {
        let _ = stop(shared, &name);
    }
}

/// The plugin's answer to what the web page asks of it, through the bridge's rules.
fn call(shared: &Arc<Shared>, called: &Called) -> Result<Value, Refusal> {
    let method = called.method.as_str();
    if method != ACTION && !READS.contains(&method) {
        return Err(refusal(NOT_OFFERED, format!("{method}: not offered to the web page")));
    }
    let shown = start(shared, &called.plugin, Again::NotOutdated)?;
    if shown.state != State::Running {
        let why = shown.why.unwrap_or_else(|| "it has not started".to_owned());
        return Err(refusal(NOT_RUNNING, format!("{} is not running: {why}", called.plugin)));
    }
    let params = &called.params;
    let ask = match method {
        "items/list" => Ask::List(read(params)?),
        "thread/get" => Ask::Thread(read(params)?),
        "rows/list" => Ask::Rows(read(params)?),
        "row/get" => Ask::Row(read(params)?),
        "stats/get" => Ask::Stats(read(params)?),
        "log/open" => Ask::LogOpen(read(params)?),
        "log/close" => Ask::LogClose(read(params)?),
        "file/get" => Ask::File(read(params)?),
        "people/suggest" => Ask::People(read(params)?),
        "sources/list" => Ask::Sources(read(params)?),
        "events/list" => Ask::Events(read(params)?),
        "series/list" => Ask::Series(read(params)?),
        "spans/list" => Ask::Spans(read(params)?),
        _ => {
            let run = read(params)?;
            let confirmed =
                if params.get("confirmed").and_then(Value::as_bool) == Some(true) { Said::Yes } else { Said::Not };
            allowed(shown.manifest.as_deref(), &run, confirmed)?;
            Ask::Action(run)
        }
    };
    let (answer, opens) = asked(shared, &called.plugin, ask)?;
    match answer {
        Answer::Action(mut done) => {
            if let Some(path) = done.preview.take_if(|path| !Path::new(path).is_absolute()) {
                // Not read, as the window does not: said in its place.
                let note = done.note.take().map_or_default(|note| format!("{note} "));
                done.note = Some(format!("{note}(not shown: {path} is not a full path)"));
            }
            let answer = ActionAnswer { done, opens: opens.iter().map(opened).collect() };
            serde_json::to_value(answer).map_err(|error| refusal(REFUSED, error.to_string()))
        }
        // A file it hands over is given only from its own folder, as the window opens it.
        Answer::File(got) => {
            let folder = shared.slots().get(&called.plugin).map(|slot| slot.served.params.data_dir.clone());
            let folder = folder.ok_or_else(|| refusal(NO_PLUGIN, "the plugin is gone"))?;
            let path = got.within(&folder).map_err(|error| refusal(REFUSED, format!("{error:#}")))?;
            Ok(json!({"path": path.display().to_string()}))
        }
        other => answer_value(&other),
    }
}

/// Whether the person said yes to an action that asks first (`confirmed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Yes,
    Not,
}

/// Whether the web page may run `run` (an action of `manifest`, confirmed or not).
fn allowed(manifest: Option<&Manifest>, run: &crate::types::ActionRunParams, confirmed: Said) -> Result<(), Refusal> {
    let manifest = manifest.ok_or_else(|| refusal(NOT_RUNNING, "the plugin has said nothing of what it offers"))?;
    let action = manifest
        .actions
        .iter()
        .find(|action| action.id == run.action)
        .ok_or_else(|| refusal(NOT_OFFERED, format!("the plugin has no action {:?}", run.action)))?;
    if !manifest.views.iter().any(|view| view.id == run.view) {
        return Err(refusal(NOT_OFFERED, format!("the plugin has no view {:?}", run.view)));
    }
    if !action.views.is_empty() && !action.views.contains(&run.view) {
        return Err(refusal(NOT_OFFERED, format!("the action {:?} is not in the view {:?}", run.action, run.view)));
    }
    if (action.sends || action.confirm.is_some()) && confirmed == Said::Not {
        let question = action.confirm.clone().unwrap_or_else(|| format!("{}?", action.title));
        return Err(Refusal {
            code: NOT_CONFIRMED,
            message: format!(
                "{} asks first: show the question, and send confirmed once the person says yes",
                action.title
            ),
            data: serde_json::to_value(Confirming { confirm: question }).ok(),
        });
    }
    Ok(())
}

/// Asks the plugin `name` `ask` and waits for its answer; for an action, with what it opened.
fn asked(shared: &Arc<Shared>, name: &str, ask: Ask) -> Result<(Answer, Vec<Open>), Refusal> {
    let acting = matches!(ask, Ask::Action(_));
    let (reply, answer) = mpsc::channel();
    {
        let mut slots = shared.slots();
        let slot = slots.get_mut(name).ok_or_else(|| refusal(NO_PLUGIN, "the plugin is gone"))?;
        let run = slot.run.as_ref().ok_or_else(|| refusal(NOT_RUNNING, format!("{name} is not running")))?;
        run.asks
            .send(Request { ask, reply })
            .map_err(|_| refusal(NOT_RUNNING, format!("{name} is no longer running")))?;
        // Counted once it is asked (the lock held: nothing it opens comes in between).
        if acting {
            if slot.acting == 0 {
                slot.opens.clear();
            }
            slot.acting += 1;
        }
    }
    let got = answer.recv().map_err(|_| refusal(NOT_RUNNING, format!("{name} ended before it answered")));
    let opens = if acting {
        let mut slots = shared.slots();
        slots.get_mut(name).map_or_default(|slot| {
            slot.acting = slot.acting.saturating_sub(1);
            std::mem::take(&mut slot.opens)
        })
    } else {
        Vec::new()
    };
    let got = got?.map_err(|said| refusal(REFUSED, said))?;
    Ok((got, opens))
}

/// An answer as the plugin gave it.
fn answer_value(answer: &Answer) -> Result<Value, Refusal> {
    let value = match answer {
        Answer::List(list) => serde_json::to_value(list),
        Answer::Thread(thread) => serde_json::to_value(thread),
        Answer::File(file) => serde_json::to_value(file),
        Answer::Action(done) => serde_json::to_value(done),
        Answer::Events(events) => serde_json::to_value(events),
        Answer::People(people) => serde_json::to_value(people),
        Answer::Rows(rows) => serde_json::to_value(rows),
        Answer::Row(row) => serde_json::to_value(row),
        Answer::LogOpened(opened) => serde_json::to_value(opened),
        Answer::LogClosed => Ok(json!({})),
        Answer::Series(series) => serde_json::to_value(series),
        Answer::Stats(stats) => serde_json::to_value(stats),
        Answer::Spans(spans) => serde_json::to_value(spans),
        Answer::Sources(sources) => serde_json::to_value(sources),
        Answer::SourceSaved(_) | Answer::SourceRemoved(_) | Answer::SourceDeclined(_) => Ok(Value::Null),
    };
    value.map_err(|error| refusal(REFUSED, error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_this_machine_is_local_and_another_is_not() {
        for url in [
            "http://localhost:8080/callback",
            "http://127.0.0.1:53682/?code=x",
            "https://127.8.0.1/",
            "http://[::1]:9000/",
            "http://user@LOCALHOST/",
            "http://app.localhost/",
        ] {
            assert!(local(url), "{url}");
        }
        for url in [
            "https://github.com/newdee/unifyterm/pull/1",
            "http://192.168.1.2/",
            "https://localhost.example.com/",
            "http://[2001:db8::1]/",
        ] {
            assert!(!local(url), "{url}");
        }
    }

    #[test]
    fn a_count_a_new_thing_and_a_log_line_are_not_passed_on_and_the_rest_are() {
        let notice = |method: &str, params: Value| Notice::parse(method, params).expect("a notice");
        assert!(passed_on(&notice("badge", json!({"view": "chats", "count": 3}))).is_none());
        assert!(
            passed_on(&notice("notify", json!({"view": "chats", "item": "a", "title": "t", "body": "b"}))).is_none()
        );
        assert!(passed_on(&notice("host/log", json!({"text": "x"}))).is_none());
        assert!(passed_on(&Notice::Unknown("later/thing".into())).is_none());
        let (method, params) = passed_on(&notice("view/changed", json!({"view": "chats"}))).expect("passed on");
        assert_eq!((method, params["view"].as_str()), ("view/changed", Some("chats")));
        assert_eq!(passed_on(&notice("status", json!({"text": "synced"}))).map(|(method, _)| method), Some("status"));
    }

    #[test]
    fn the_bridge_is_greeted_with_its_version_only() {
        let greeted = greet(&json!({"bridge": 1, "client": {"name": "keepane"}}), "0.41.0").expect("greeted");
        assert_eq!(greeted, json!({"bridge": 1, "ut": "0.41.0", "protocol": 1}));
        assert_eq!(greet(&json!({"bridge": 2}), "0.41.0").expect_err("a later bridge").code, WRONG_BRIDGE);
        assert_eq!(greet(&json!({}), "0.41.0").expect_err("none").code, WRONG_BRIDGE);
    }
}

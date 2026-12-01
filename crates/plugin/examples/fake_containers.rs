//! A pretend container plugin, for tests and for trying UnifyTerm's table and log views by hand
//! (`docs/plan-plugins.md`, `table` and `log`): six pretend containers whose CPU changes each read,
//! one that keeps restarting, one that has exited; each container's log, and the three `api`
//! containers' merged; nothing real behind any of it. Its actions: `l` the row's log (an action's
//! `open`), `r` restart and `x` remove (both ask first, both act on every row marked), `e` a shell
//! in the container (an action's `tab`: this program again, as a pretend shell).
//!
//!   `fake_containers`                  the plugin, on standard input and output
//!   `fake_containers --shell NAME`     a pretend shell "in" NAME: it says so, and echoes lines till `exit`
//!
//! For a check of the window's bounds, from the environment: `FAKE_CONTAINERS_EMPTY` (no rows),
//! `FAKE_CONTAINERS_PLAIN` (a table with no details, no filters, not read again by itself),
//! `FAKE_CONTAINERS_FLOOD=N` (N lines each time a stream says something, more than may be sent).

use std::io::{BufRead as _, Write as _};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use unifyterm_plugin::types::{Level, LogEnded, LogLine, LogLines};
use unifyterm_plugin::wire::{self, Incoming, Notice};

/// How often an open stream says a line.
const LINE_EVERY: Duration = Duration::from_millis(400);

/// The pretend containers: id, name, image, state and its color, memory in MiB, seconds up.
const CONTAINERS: [(&str, &str, &str, &str, &str, u64, i64); 6] = [
    ("a1f3", "shop-api-1", "shop/api:2.4.1", "running", "green", 214, 3 * 3600),
    ("a2c7", "shop-api-2", "shop/api:2.4.1", "running", "green", 198, 3 * 3600),
    ("a3d9", "shop-api-3", "shop/api:2.4.1", "running", "green", 205, 3 * 3600 - 120),
    ("c9d0", "shop-worker-1", "shop/worker:2.4.1", "restarting", "yellow", 12, 12),
    ("d4e8", "postgres", "postgres:16", "running", "green", 388, 2 * 86_400),
    ("f0a1", "migrate-0412", "shop/api:2.4.0", "exited (0)", "", 0, 86_400),
];

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0))
}

/// One line out; the lines of the stream's thread are not mixed into another.
fn send(out: &Mutex<std::io::Stdout>, line: &str) {
    let mut out = out.lock().expect("lock poisoned");
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn manifest() -> Value {
    let mut manifest = json!({
        "protocol": unifyterm_plugin::PROTOCOL,
        "name": "containers", "title": "Containers", "version": "0.1.0", "icon": "C", "accent": "cyan",
        "views": [
            {"id": "containers", "kind": "table", "title": "Containers", "place": "side",
             "filters": ["All", "Running", "Stopped"], "details": true, "refresh": 3, "keys": ["ctrl-alt-d"],
             "columns": [
                {"id": "name", "title": "Name", "grow": true},
                {"id": "image", "title": "Image"},
                {"id": "state", "title": "State", "kind": "tag"},
                {"id": "cpu", "title": "CPU", "kind": "share"},
                {"id": "memory", "title": "Memory", "kind": "bytes"},
                {"id": "up", "title": "Up", "kind": "time"}
             ]},
            {"id": "logs", "kind": "log", "title": "Logs", "filters": ["All", "Errors"]}
        ],
        "actions": [
            {"id": "logs", "title": "Logs", "key": "l", "on": "item", "views": ["containers"]},
            {"id": "restart", "title": "Restart", "key": "r", "on": "item", "views": ["containers"], "many": true,
             "confirm": "Restart these containers?"},
            {"id": "remove", "title": "Remove", "key": "x", "on": "item", "views": ["containers"], "many": true,
             "confirm": "Remove these containers? They cannot be brought back."},
            {"id": "shell", "title": "Shell", "key": "e", "on": "item", "views": ["containers"]}
        ],
        "tools": [{"name": "containers", "title": "The containers and how they are", "readOnly": true}]
    });
    if std::env::var_os("FAKE_CONTAINERS_PLAIN").is_some() {
        let table = &mut manifest["views"][0];
        table["details"] = json!(false);
        table["filters"] = json!([]);
        if let Some(fields) = table.as_object_mut() {
            fields.remove("refresh");
        }
    }
    manifest
}

/// How many times the rows were read: the CPU changes with it.
static READS: AtomicU64 = AtomicU64::new(0);

fn rows(params: &Value, removed: &Mutex<Vec<String>>) -> Value {
    let read = READS.fetch_add(1, Ordering::Relaxed);
    let filter = params.get("filter").and_then(Value::as_str).unwrap_or("All");
    let query = params.get("query").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    let removed = removed.lock().expect("lock poisoned").clone();
    if std::env::var_os("FAKE_CONTAINERS_EMPTY").is_some() {
        return json!({"rows": []});
    }
    let now = now_ms();
    let rows: Vec<Value> = CONTAINERS
        .iter()
        .enumerate()
        .filter(|(_, (id, ..))| !removed.iter().any(|gone| gone == id))
        .filter(|(_, (_, _, _, state, ..))| match filter {
            "Running" => *state == "running",
            "Stopped" => *state != "running",
            _ => true,
        })
        .filter(|(_, (_, name, ..))| query.is_empty() || name.contains(&query))
        .map(|(at, (id, name, image, state, color, memory, up))| {
            let running = *state == "running";
            // A share that moves a little each read, alike on every run.
            let step = u32::try_from((read + u64::try_from(at).unwrap_or(0)) % 7).unwrap_or(0);
            let busy = if *name == "postgres" { 0.3 } else { 0. };
            let cpu = if running { 0.06f64.mul_add(f64::from(step), 0.04) + busy } else { 0. };
            let state = if color.is_empty() { json!(state) } else { json!({"text": state, "color": color}) };
            let tone = match *id {
                "c9d0" => json!("red"),
                "f0a1" => json!("faint"),
                _ => Value::Null,
            };
            json!({"id": id, "tone": tone, "cells": {
                "name": name, "image": image, "state": state, "cpu": cpu,
                "memory": memory * 1024 * 1024, "up": now - up * 1000
            }})
        })
        .collect();
    json!({"rows": rows})
}

fn details(params: &Value) -> Result<Value, (i64, String)> {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    let Some((_, name, image, state, ..)) = CONTAINERS.iter().find(|(known, ..)| *known == id) else {
        return Err((wire::INVALID_PARAMS, format!("no container {id}")));
    };
    let text = if id == "c9d0" {
        "Restarting (1) 12 seconds ago\nLast exit: 1\n  Error: REDIS_URL is not set\n  at worker/src/main.rs:41"
    } else {
        "Health: healthy\nRestart policy: unless-stopped\nNetwork: shop_default"
    };
    Ok(json!({"title": name, "text": text, "fields": [
        {"label": "Id", "value": format!("{id}e0b7c1d2")},
        {"label": "Image", "value": image},
        {"label": "State", "value": state},
        {"label": "Ports", "value": if name.starts_with("shop-api") { "8080/tcp" } else { "" }}
    ]}))
}

/// The open stream: its id, what it is of (none: the api containers merged), how many lines it
/// has said; none open: `None`.
#[derive(Debug, Clone)]
struct Open {
    id: String,
    item: Option<String>,
    said: u64,
}

/// The line `n` of a stream of `source`: a request most of the time, now and then a warning, an
/// error, a debug line; some requests in ANSI green.
fn log_line(n: u64, source: &str) -> LogLine {
    let (level, text) = match n % 17 {
        0 => (Level::Error, "db: connection reset by peer (postgres:5432), retrying in 2s".to_owned()),
        11 => (Level::Warn, "slow query 1.2s: SELECT * FROM items WHERE tag = $1".to_owned()),
        5 | 10 => (Level::Debug, format!("cache hit cart:{} (ttl 280s)", n % 9)),
        _ => {
            let paths =
                ["/api/cart 200 12ms", "/api/items?page=2 200 31ms", "/healthz 200 1ms", "/api/items/4410 404 3ms"];
            (Level::Info, format!("\u{1b}[32mGET\u{1b}[0m {}", paths[usize::try_from(n % 4).unwrap_or(0)]))
        }
    };
    LogLine { time: now_ms(), text, level: Some(level), source: Some(source.to_owned()) }
}

/// Says the open stream's lines, one each [`LINE_EVERY`] (the exited container's few, then its end).
fn stream_lines(out: &Mutex<std::io::Stdout>, open: &Mutex<Option<Open>>) {
    loop {
        std::thread::sleep(LINE_EVERY);
        let mut held = open.lock().expect("lock poisoned");
        let Some(stream) = held.as_mut() else { continue };
        let n = stream.said;
        stream.said += 1;
        let (id, item) = (stream.id.clone(), stream.item.clone());
        if item.as_deref() == Some("f0a1") && n >= 3 {
            *held = None;
            drop(held);
            let ended = Notice::LogEnded(LogEnded { stream: id, why: "the container exited (0)".into() });
            if let Ok(line) = ended.line() {
                send(out, &line);
            }
            continue;
        }
        drop(held);
        let source = match item.as_deref() {
            Some(item) => CONTAINERS.iter().find(|(known, ..)| *known == item).map_or(item, |(_, name, ..)| name),
            None => ["shop-api-1", "shop-api-2", "shop-api-3"][usize::try_from(n % 3).unwrap_or(0)],
        };
        let flood =
            std::env::var("FAKE_CONTAINERS_FLOOD").ok().and_then(|count| count.parse::<u64>().ok()).unwrap_or(1);
        let lines = Notice::LogLines(LogLines {
            stream: id,
            lines: (0..flood).map(|at| log_line(n * flood + at, source)).collect(),
        });
        if let Ok(line) = lines.line() {
            send(out, &line);
        }
    }
}

static STREAMS: AtomicU64 = AtomicU64::new(1);

fn run(params: &Value, removed: &Mutex<Vec<String>>) -> Result<Value, (i64, String)> {
    let item = params.get("item").and_then(Value::as_str).unwrap_or_default().to_owned();
    let marked: Vec<String> = params.get("items").and_then(Value::as_array).map_or_else(
        || vec![item.clone()],
        |items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
    );
    match params.get("action").and_then(Value::as_str) {
        Some("logs") => Ok(json!({"open": {"view": "logs", "item": item}})),
        Some("restart") => {
            Ok(json!({"note": format!("restarted {} (not really: a pretend plugin)", marked.join(", "))}))
        }
        Some("remove") => {
            removed.lock().expect("lock poisoned").extend(marked.iter().cloned());
            Ok(json!({"note": format!("removed {} (not really: a pretend plugin)", marked.join(", "))}))
        }
        Some("shell") => {
            let me = std::env::current_exe().map_err(|error| (1, error.to_string()))?;
            let name = CONTAINERS.iter().find(|(known, ..)| *known == item).map_or(item.as_str(), |(_, name, ..)| name);
            Ok(json!({"tab": {"title": name, "command": [me.display().to_string(), "--shell", name]}}))
        }
        other => Err((wire::INVALID_PARAMS, format!("no action {other:?}"))),
    }
}

fn answer(
    method: &str,
    params: &Value,
    open: &Mutex<Option<Open>>,
    removed: &Mutex<Vec<String>>,
) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => Ok(manifest()),
        "rows/list" => Ok(rows(params, removed)),
        "row/get" => details(params),
        "log/open" => {
            let item = params.get("item").and_then(Value::as_str).map(str::to_owned);
            let id = format!("s{}", STREAMS.fetch_add(1, Ordering::Relaxed));
            let (title, sources) = match &item {
                Some(item) => {
                    let name =
                        CONTAINERS.iter().find(|(known, ..)| known == item).map_or(item.as_str(), |(_, name, ..)| name);
                    (name.to_owned(), Vec::new())
                }
                None => ("shop-api (3 containers)".to_owned(), vec!["shop-api-1", "shop-api-2", "shop-api-3"]),
            };
            // For a check of the window: when a stream opens, and from when.
            let since = params
                .get("since")
                .and_then(Value::as_i64)
                .map_or_else(|| "none".to_owned(), |since| since.to_string());
            eprintln!("fake_containers: log/open {id} item={item:?} since={since}");
            *open.lock().expect("lock poisoned") = Some(Open { id: id.clone(), item, said: 0 });
            Ok(json!({"stream": id, "title": title, "sources": sources}))
        }
        "log/close" => {
            let stream = params.get("stream").and_then(Value::as_str).unwrap_or_default();
            eprintln!("fake_containers: log/close {stream}");
            let mut held = open.lock().expect("lock poisoned");
            if held.as_ref().is_some_and(|open| open.id == stream) {
                *held = None;
            }
            Ok(Value::Null)
        }
        "action/run" => run(params, removed),
        "tool/call" => {
            Ok(json!({"content": [{"type": "text", "text": "shop-api-1 running, shop-worker-1 restarting"}]}))
        }
        "shutdown" => Ok(Value::Null),
        other => Err((wire::METHOD_NOT_FOUND, format!("no method {other}"))),
    }
}

/// `--shell NAME`: a pretend shell, so that a tab opened for one shows something and ends.
fn pretend_shell(name: &str) {
    println!("a pretend shell in {name} (fake_containers): lines are said back; exit ends it");
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim() == "exit" {
            break;
        }
        println!("{name}$ {line}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, name] = args.as_slice()
        && flag == "--shell"
    {
        return pretend_shell(name);
    }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let open = Arc::new(Mutex::new(None));
    let removed = Mutex::new(Vec::new());
    {
        let (out, open) = (Arc::clone(&out), Arc::clone(&open));
        std::thread::spawn(move || stream_lines(&out, &open));
    }
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(Incoming::Request { id, method, params }) = wire::decode(&line) else { continue };
        let reply = match answer(&method, &params, &open, &removed) {
            Ok(result) => wire::response(&id, &result),
            Err((code, message)) => wire::error_response(&id, code, &message),
        };
        if let Ok(reply) = reply {
            send(&out, &reply);
        }
        if method == "shutdown" {
            break;
        }
    }
}

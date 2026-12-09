//! A pretend container plugin, for tests and for trying UnifyTerm's table, log and chart views by
//! hand (`docs/plan-plugins.md`, `table`, `log` and `chart`): six pretend containers whose CPU
//! changes each read, one that keeps restarting, one that has exited; each container's log, and the
//! three `api` containers' merged (and one container's, opened only from its row); four charts: CPU (lines over time, ranges, new points every two
//! seconds once read, two marks, also at the side), memory (stacked areas of sizes), requests
//! (stacked bars by endpoint) and latency (dots, the slow ones a series of their own); nothing real
//! behind any of it. Its actions: `l` the row's log and `c` its CPU (an action's `open`), `r`
//! restart and `x` remove (both ask first, both act on every row marked), `e` a shell in the
//! container (an action's `tab`: this program again, as a pretend shell).
//!
//!   `fake_containers`                  the plugin, on standard input and output
//!   `fake_containers --tree [flat] --stats view|row`  as the environment's `FAKE_CONTAINERS_TREE` and `_STATS`, below
//!   `fake_containers --shell NAME`     a pretend shell "in" NAME: it says so, and echoes lines till `exit`
//!
//! For a check of the window's bounds, from the environment: `FAKE_CONTAINERS_EMPTY` (no rows),
//! `FAKE_CONTAINERS_PLAIN` (a table with no details, no filters, not read again by itself),
//! `FAKE_CONTAINERS_FLOOD=N` (N lines each time a stream says something, more than may be sent),
//! `FAKE_CONTAINERS_SERIES` = `none` (no series), `one` (each series one point), `empty` (each no points),
//! `FAKE_CONTAINERS_CHART` = `row` or `view` (the CPU chart under the containers' table, of the row at
//! the cursor or of all running ones; 0.23), `FAKE_CONTAINERS_TREE` (the containers' table as a tree,
//! the shop's containers under their Compose project; `flat`: a tree that opens flat; 0.25), `FAKE_CONTAINERS_STATS` = `view` or
//! `row` (a line of numbers over the containers, of all or of the row at the cursor; 0.25), or
//! `broken` (numbers of all that are asked for and never given), `FAKE_CONTAINERS_PANELS` (or
//! `--panels`; 0.26): rules color the CPU and memory, a column and the numbers show the CPU's trend,
//! the CPU chart its steps, the logs their volume (and the last twenty minutes' lines at once), and
//! a timeline, History, the containers' states over the last hour (`c` its row's CPU);
//! `FAKE_CONTAINERS_RICH` (0.38): names with an icon, and details in Markdown, JSON or a file
//! (`FAKE_CONTAINERS_FILE`); `FAKE_CONTAINERS_LATE` (0.26.2): History's first read refused while
//! it is being read, and the view said changed 2 seconds later, as a plugin does that reads slowly; `FAKE_CONTAINERS_MANY=N` (0.33):
//! N running batch containers more, in the table and in History, for a long list.

use std::io::{BufRead as _, Write as _};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use unifyterm_plugin::types::{Level, LogEnded, LogLine, LogLines};
use unifyterm_plugin::wire::{self, Incoming, Notice};

/// Whether History was refused once already (`FAKE_CONTAINERS_LATE`).
static REFUSED_ONCE: AtomicBool = AtomicBool::new(false);

/// How long History takes to be read, with `FAKE_CONTAINERS_LATE`.
const READ_LATE: Duration = Duration::from_secs(2);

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
            {"id": "logs", "kind": "log", "title": "Logs", "filters": ["All", "Errors"]},
            {"id": "log", "kind": "log", "title": "Log", "filters": ["All", "Errors"], "opened": "from-item"},
            {"id": "cpu", "kind": "chart", "title": "CPU", "place": "side", "chart": {"type": "line",
             "x": {"kind": "time"}, "y": {"kind": "share", "title": "CPU", "min": 0, "max": 1},
             "ranges": ["15m", "1h", "6h"]}},
            {"id": "memory", "kind": "chart", "title": "Memory", "chart": {"type": "area", "stacked": true,
             "x": {"kind": "time"}, "y": {"kind": "bytes", "title": "Memory"}, "ranges": ["1h"]}},
            {"id": "requests", "kind": "chart", "title": "Requests", "chart": {"type": "bar", "stacked": true,
             "x": {"kind": "category", "title": "Endpoint"}, "y": {"kind": "number", "title": "Requests"}}},
            {"id": "latency", "kind": "chart", "title": "Latency", "chart": {"type": "scatter",
             "x": {"kind": "number", "title": "Size (KiB)"}, "y": {"kind": "duration", "title": "Latency"}}}
        ],
        "actions": [
            {"id": "logs", "title": "Logs", "key": "l", "on": "item", "views": ["containers"]},
            {"id": "restart", "title": "Restart", "key": "r", "on": "item", "views": ["containers"], "many": true,
             "confirm": "Restart these containers?"},
            {"id": "remove", "title": "Remove", "key": "x", "on": "item", "views": ["containers"], "many": true,
             "confirm": "Remove these containers? They cannot be brought back."},
            {"id": "shell", "title": "Shell", "key": "e", "on": "item", "views": ["containers"]},
            {"id": "cpu", "title": "CPU", "key": "c", "on": "item", "views": ["containers"]}
        ],
        "tools": [{"name": "containers", "title": "The containers and how they are", "readOnly": true}]
    });
    // A table with the CPU chart under it (0.23): of the row at the cursor, or of all running.
    if let Ok(follows) = std::env::var("FAKE_CONTAINERS_CHART") {
        let table = &mut manifest["views"][0];
        table["components"] = json!([{"type": "table"}, {"type": "detail"}, {"type": "chart", "follows": follows}]);
        table["chart"] = json!({"type": "line", "x": {"kind": "time"},
                                "y": {"kind": "share", "title": "CPU", "min": 0, "max": 1}, "ranges": ["15m", "1h"]});
    }
    // A tree, the Compose project over its containers, and a line of numbers (0.25).
    let tree = asked("--tree", "FAKE_CONTAINERS_TREE");
    let stats = asked("--stats", "FAKE_CONTAINERS_STATS");
    if tree.is_some() || stats.is_some() {
        let table = &mut manifest["views"][0];
        let mut components = match table.get("components").and_then(Value::as_array) {
            Some(components) => components.clone(),
            None => vec![json!({"type": "table"}), json!({"type": "detail"})],
        };
        if let Some(tree) = &tree {
            let tree = if tree == "flat" { json!("flat") } else { json!(true) };
            components[0] = json!({"type": "table", "tree": tree});
        }
        if let Some(follows) = stats {
            // `broken`: numbers of the view that are never given.
            let follows = if follows == "broken" { "view".to_owned() } else { follows };
            components.insert(0, json!({"type": "stats", "follows": follows}));
        }
        table["components"] = json!(components);
        // Agents read it, numbers and parents with the rows.
        table["agents"] = json!("read");
    }
    if panels() {
        add_panels(&mut manifest);
    }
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

/// Whether 0.26's panels are asked for.
fn panels() -> bool {
    asked("--panels", "FAKE_CONTAINERS_PANELS").is_some()
}

/// A mebibyte.
const MIB: u64 = 1024 * 1024;

/// 0.26's panels: the rules, the CPU's trend column and step colors, the numbers' trends, the
/// chart's steps, the logs' volume, the History timeline.
fn add_panels(manifest: &mut Value) {
    manifest["rules"] = json!({
        "load": {"base": "green", "steps": [{"from": 0.5, "color": "yellow"}, {"from": 0.8, "color": "red"}]},
        "memory": {"steps": [{"from": 300 * MIB, "color": "yellow"}]},
        "state": {"states": [
            {"state": "exited", "color": "faint"}, {"state": "running", "color": "green"},
            {"state": "restarting", "color": "yellow"}, {"state": "dead", "color": "red"}
        ]}
    });
    let table = &mut manifest["views"][0];
    table["columns"] = json!([
        {"id": "name", "title": "Name", "grow": true},
        {"id": "image", "title": "Image"},
        {"id": "state", "title": "State", "kind": "tag"},
        {"id": "cpu", "title": "CPU", "kind": "share", "rule": "load"},
        {"id": "trend", "title": "CPU, last minute", "kind": "trend", "rule": "load"},
        {"id": "memory", "title": "Memory", "kind": "bytes", "rule": "memory"},
        {"id": "up", "title": "Up", "kind": "time"}
    ]);
    if table.get("components").is_none() {
        table["components"] = json!([{"type": "stats", "follows": "view"}, {"type": "table"}, {"type": "detail"}]);
    }
    if let Some(chart) = table.get_mut("chart") {
        chart["y"]["rule"] = json!("load");
    }
    table["agents"] = json!("read");

    let views = manifest["views"].as_array_mut().expect("views");
    for view in views.iter_mut() {
        match view["id"].as_str() {
            Some("logs" | "log") => view["components"] = json!([{"type": "log", "volume": true}]),
            Some("cpu") => view["chart"]["y"]["rule"] = json!("load"),
            _ => {}
        }
    }
    views.push(json!({"id": "history", "kind": "timeline", "title": "History", "agents": "read",
                      "refresh": 5, "components": [{"type": "timeline", "states": "state"}]}));
    if let Some(cpu) =
        manifest["actions"].as_array_mut().and_then(|all| all.iter_mut().find(|action| action["id"] == "cpu"))
    {
        cpu["views"] = json!(["containers", "history"]);
    }
}

/// `spans/list`: the containers' states over the last hour, by the minute; the shop's under their
/// Compose project, which has none of its own.
fn spans() -> Value {
    const MINUTE: i64 = 60_000;
    let now = now_ms();
    let hour = now - now.rem_euclid(MINUTE) - 60 * MINUTE;
    let at = |minute: i64| hour + minute * MINUTE;
    let segment =
        |from: i64, to: Option<i64>, state: &str| json!({"start": at(from), "end": to.map(at), "state": state});
    let row = |id: &str, label: &str, parent: Option<&str>, segments: Vec<Value>| json!({"id": id, "label": label, "parent": parent, "segments": segments});
    let mut worker = Vec::new();
    for (from, to) in [(0, 18), (21, 37), (40, 52)] {
        worker.push(segment(from, Some(to), "running"));
        worker.push(segment(to, Some(to + 3), if to == 37 { "dead" } else { "restarting" }));
    }
    worker.push(segment(55, Some(59), "running"));
    worker.push(segment(59, None, "restarting"));
    let mut rows = vec![
        row(SHOP, "shop (compose)", None, vec![]),
        row("a1f3", "shop-api-1", Some(SHOP), vec![segment(0, None, "running")]),
        row("a2c7", "shop-api-2", Some(SHOP), vec![segment(0, None, "running")]),
        row(
            "a3d9",
            "shop-api-3",
            Some(SHOP),
            vec![segment(0, Some(56), "running"), segment(56, Some(58), "restarting"), segment(58, None, "running")],
        ),
        row("c9d0", "shop-worker-1", Some(SHOP), worker),
        row("d4e8", "postgres", None, vec![segment(0, None, "running")]),
        row("f0a1", "migrate-0412", None, vec![segment(0, Some(4), "running"), segment(4, None, "exited")]),
    ];
    // `FAKE_CONTAINERS_MANY`: the batch containers, each started a minute after the one before.
    rows.extend((0..many()).map(|at| {
        let from = i64::try_from(at % 60).unwrap_or(0);
        row(&format!("m{at}"), &format!("batch-{at:04}"), None, vec![segment(from, None, "running")])
    }));
    json!({"rows": rows})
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
            // As a tree, the shop's containers under their Compose project.
            let parent = if name.starts_with("shop-") { json!(SHOP) } else { Value::Null };
            // The CPU of the last minute, a value each five seconds (0.26).
            let trend: Vec<f64> = if running {
                (0..12).rev().map(|back| cpu_at(at, now - back * READ_STEP_MS)).collect()
            } else {
                Vec::new()
            };
            // `FAKE_CONTAINERS_RICH` (0.38): the name with an icon in its own color.
            let name = if std::env::var_os("FAKE_CONTAINERS_RICH").is_some() {
                json!({"text": name, "icon": "◆", "iconColor": if running { "blue" } else { "magenta" }})
            } else {
                json!(name)
            };
            json!({"id": id, "tone": tone, "parent": parent, "cells": {
                "name": name, "image": image, "state": state, "cpu": cpu, "trend": trend,
                "memory": memory * MIB, "up": now - up * 1000
            }})
        })
        .collect();
    let mut rows = rows;
    // `FAKE_CONTAINERS_MANY`: as many running batch containers more, for a long table.
    let batch = |at: usize| format!("batch-{at:04}");
    if filter != "Stopped" {
        let up = |at: usize| now - i64::try_from(at).unwrap_or(0) * 1000;
        rows.extend(
            (0..many()).map(batch).enumerate().filter(|(_, name)| query.is_empty() || name.contains(&query)).map(
                |(at, name)| {
                    let cpu = 0.01 * f64::from(u8::try_from(at % 10).unwrap_or(0));
                    json!({"id": format!("m{at}"), "cells": {
                        "name": name, "image": "batch:1", "state": {"text": "running", "color": "green"},
                        "cpu": cpu, "memory": 64 * MIB, "up": up(at)
                    }})
                },
            ),
        );
    }
    // A search gives the rows found and the rows above them, as a tree's plugin does.
    let shop_found = rows.iter().any(|row| row["parent"] == SHOP);
    if asked("--tree", "FAKE_CONTAINERS_TREE").is_some() && (query.is_empty() || shop_found) {
        rows.insert(0, json!({"id": SHOP, "cells": {"name": "shop (compose)", "state": "project"}}));
    }
    // How many each filter keeps (0.32), with the first page: the plugin counts, as it filters.
    let kept: Vec<&str> =
        CONTAINERS.iter().filter(|(id, ..)| !removed.iter().any(|gone| gone == id)).map(|row| row.3).collect();
    let running = kept.iter().filter(|state| **state == "running").count();
    let (all, running) = (kept.len() + many(), running + many());
    json!({"rows": rows, "counts": {"All": all, "Running": running, "Stopped": all - running}})
}

/// How many batch containers more `FAKE_CONTAINERS_MANY` asks for: none unless it says.
fn many() -> usize {
    std::env::var("FAKE_CONTAINERS_MANY").ok().and_then(|count| count.parse().ok()).unwrap_or(0)
}

/// What `flag` (on the command line: `--tree`, or `--stats row`) or else `env` asks; a flag with no
/// word after it asks `yes`.
fn asked(flag: &str, env: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    match args.iter().position(|arg| arg == flag) {
        Some(at) => {
            Some(args.get(at + 1).filter(|word| !word.starts_with("--")).cloned().unwrap_or_else(|| "yes".into()))
        }
        None => std::env::var(env).ok(),
    }
}

/// The Compose project's row, over the shop's containers, as a tree.
const SHOP: &str = "project-shop";

/// `stats/get`: of all the containers (how many run, how many do not, their CPU and memory), or of
/// one (its CPU, memory and how long it is up).
fn stats(params: &Value) -> Value {
    let read = READS.load(Ordering::Relaxed);
    let item = params.get("item").and_then(Value::as_str);
    if let Some(id) = item {
        let Some((at, (_, _, _, state, _, memory, up))) =
            CONTAINERS.iter().enumerate().find(|(_, (known, ..))| *known == id)
        else {
            return json!({"stats": [{"label": "Project", "value": "shop"}]});
        };
        let step = u32::try_from((read + u64::try_from(at).unwrap_or(0)) % 7).unwrap_or(0);
        let cpu = if *state == "running" { 0.06f64.mul_add(f64::from(step), 0.04) } else { 0. };
        return json!({"stats": [
            {"label": "CPU", "value": cpu, "kind": "share", "tone": if cpu > 0.3 { "red" } else { "green" },
             "rule": if panels() { json!("load") } else { Value::Null }, "trend": panels()},
            {"label": "Memory", "value": memory * 1024 * 1024, "kind": "bytes"},
            {"label": "Up", "value": now_ms() - up * 1000, "kind": "time"}
        ]});
    }
    let running = CONTAINERS.iter().filter(|(_, _, _, state, ..)| *state == "running").count();
    let memory: u64 = CONTAINERS.iter().map(|(.., memory, _)| memory * 1024 * 1024).sum();
    let mut stats = json!({"stats": [
        {"label": "Running", "value": running, "kind": "number", "tone": "green"},
        {"label": "Stopped", "value": CONTAINERS.len() - running, "kind": "number"},
        {"label": "Memory", "value": memory, "kind": "bytes"},
        {"label": "Read", "value": read, "kind": "number"}
    ]});
    // The running ones' CPU now, colored by its steps, with its trend (0.26).
    if panels()
        && let Some(all) = stats["stats"].as_array_mut()
    {
        let now = now_ms();
        let cpu =
            (0..running).map(|at| cpu_at(at, now)).sum::<f64>() / float(i64::try_from(running.max(1)).unwrap_or(1));
        all.insert(0, json!({"label": "CPU", "value": cpu, "kind": "share", "rule": "load", "trend": true}));
    }
    stats
}

fn details(params: &Value) -> Result<Value, (i64, String)> {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    if id == SHOP {
        return Ok(json!({"title": "shop (compose)", "fields": [{"label": "Project", "value": "shop"}]}));
    }
    let Some((_, name, image, state, ..)) = CONTAINERS.iter().find(|(known, ..)| *known == id) else {
        return Err((wire::INVALID_PARAMS, format!("no container {id}")));
    };
    // `FAKE_CONTAINERS_RICH` (0.38): the first api container's details in Markdown, the second's
    // in JSON, the third's a file (`FAKE_CONTAINERS_FILE`, a picture or a PDF), its text the same.
    if std::env::var_os("FAKE_CONTAINERS_RICH").is_some() {
        let rich = match id {
            "a1f3" => Some(json!({"format": "markdown", "text": format!(
                "## {name}\n\nRuns **{image}**, `8080/tcp`.\n\n- healthy\n- restarts: 0\n\n```json\n{{\"port\": 8080, \"tls\": false}}\n```"
            )})),
            "a2c7" => Some(json!({"format": "json", "text": format!(
                "{{\"name\":\"{name}\",\"image\":\"{image}\",\"ports\":[8080,8443],\"healthy\":true,\"exit\":null,\"cpu\":0.25}}"
            )})),
            "a3d9" => Some(json!({"file": std::env::var("FAKE_CONTAINERS_FILE").unwrap_or_default(),
                "text": "Health: healthy (the file could not be shown)"})),
            _ => None,
        };
        if let Some(mut rich) = rich {
            rich["title"] = json!(name);
            rich["fields"] = json!([{"label": "Image", "value": image}, {"label": "State", "value": state}]);
            return Ok(rich);
        }
    }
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
        // With the volume: the last twenty minutes' lines first, more of them now and then.
        if n == 0 && panels() {
            drop(held);
            let now = now_ms();
            let lines: Vec<LogLine> = (0..400_i64)
                .map(|k| {
                    let back = (400 - k) * 3000;
                    let mut line = log_line(u64::try_from(k).unwrap_or(0), "shop-api-1");
                    line.time = now - back;
                    if (back / 60_000) % 7 == 3 && k % 3 == 0 {
                        (line.level, line.text) = (Some(Level::Error), "db: connection refused (postgres:5432)".into());
                    }
                    line
                })
                .collect();
            if let Ok(line) = Notice::LogLines(LogLines { stream: id, lines }).line() {
                send(out, &line);
            }
            continue;
        }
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

/// The CPU chart has been read: its new points are said each [`POINT_EVERY`] from then on.
static CPU_WATCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How often the CPU chart gets a new point, and how far apart its points are read.
const POINT_EVERY: Duration = Duration::from_secs(2);
const READ_STEP_MS: i64 = 5_000;

/// A number for the pretend values' sums.
#[expect(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "pretend values: small, or moments within f64's exact range"
)]
fn float(number: i64) -> f64 {
    number as f64
}

/// A container's pretend CPU at `time` (milliseconds): a slow wave and a fast one, alike on every run.
fn cpu_at(container: usize, time: i64) -> f64 {
    let t = float(time) / 60_000.;
    let k = float(i64::try_from(container).unwrap_or(0));
    (0.25 + 0.12 * (t / 7. + k).sin() + 0.06 * (t * 1.7 + k * 2.).sin() + if container == 3 { 0.2 } else { 0. })
        .clamp(0.01, 0.98)
}

/// The containers a chart is of: the one asked for (an action's `open`), else the running ones.
fn charted(params: &Value) -> Vec<(usize, &'static str, &'static str)> {
    let item = params.get("item").and_then(Value::as_str);
    CONTAINERS
        .iter()
        .enumerate()
        .filter(|(_, (id, _, _, state, ..))| item.map_or(*state == "running", |item| item == *id))
        .map(|(at, (id, name, ..))| (at, *id, *name))
        .collect()
}

/// The series as `FAKE_CONTAINERS_SERIES` asks, to see a chart at its edges: `none` (no series),
/// `one` (each series its last point only), `empty` (each series with no points).
fn edge_series(mut list: Value) -> Value {
    let edge = std::env::var("FAKE_CONTAINERS_SERIES").unwrap_or_default();
    let Some(all) = list.get_mut("series").and_then(Value::as_array_mut) else { return list };
    match edge.as_str() {
        "none" => all.clear(),
        "one" | "empty" => {
            for series in all.iter_mut() {
                if let Some(points) = series.get_mut("points").and_then(Value::as_array_mut) {
                    let newest = points.pop();
                    points.clear();
                    points.extend(newest.filter(|_| edge == "one"));
                }
            }
        }
        _ => {}
    }
    list
}

/// A chart's series, between `from` and `to` (the last hour when not given).
fn series(params: &Value) -> Value {
    let view = params.get("view").and_then(Value::as_str).unwrap_or_default();
    let to = params.get("to").and_then(Value::as_i64).unwrap_or_else(now_ms);
    let from = params.get("from").and_then(Value::as_i64).unwrap_or(to - 3_600_000);
    let count = (to - from).max(0) / READ_STEP_MS;
    let times: Vec<i64> = (0..=count).map(|n| from + n * READ_STEP_MS).collect();
    match view {
        // The containers' own chart, under their table, is the same CPU.
        "cpu" | "containers" => {
            if view == "cpu" {
                CPU_WATCHED.store(true, Ordering::Relaxed);
            }
            let series: Vec<Value> = charted(params)
                .into_iter()
                .map(|(at, id, name)| json!({"id": id, "title": name, "points": times.iter().map(|time| json!([time, cpu_at(at, *time)])).collect::<Vec<_>>()}))
                .collect();
            json!({"series": series, "marks": [
                {"x": to - 10 * 60_000, "text": "deploy 2.4.1", "color": "blue"},
                {"x": to - 4 * 60_000, "text": "worker restarted", "color": "red"}
            ]})
        }
        "memory" => {
            let series: Vec<Value> = CONTAINERS
                .iter()
                .enumerate()
                .filter(|(_, (.., memory, _))| *memory > 0)
                .map(|(at, (id, name, .., memory, _))| {
                    let points: Vec<Value> = times
                        .iter()
                        .map(|time| {
                            json!([
                                time,
                                float(i64::try_from(*memory).unwrap_or(0))
                                    * 1_048_576.
                                    * 0.05f64.mul_add(
                                        (float(*time) / 300_000. + float(i64::try_from(at).unwrap_or(0))).sin(),
                                        1.
                                    )
                            ])
                        })
                        .collect();
                    json!({"id": id, "title": name, "points": points})
                })
                .collect();
            json!({"series": series})
        }
        "requests" => json!({
            "categories": ["GET /cart", "GET /items", "POST /orders", "GET /healthz", "PUT /cart"],
            "series": [
                {"id": "2xx", "title": "2xx", "color": "green", "points": [[0, 4210], [1, 6890], [2, 1130], [3, 9000], [4, 980]]},
                {"id": "4xx", "title": "4xx", "color": "yellow", "points": [[0, 120], [1, 340], [2, 60], [3, 0], [4, 45]]},
                {"id": "5xx", "title": "5xx", "color": "red", "points": [[0, 8], [1, 31], [2, 22], [3, 0], [4, 3]]}
            ]
        }),
        "latency" => {
            let (mut usual, mut slow) = (Vec::new(), Vec::new());
            for n in 0..160_u32 {
                let size = 20. + f64::from((n * 37) % 900);
                let ms = 8. + size * 0.06 + f64::from((n * 13) % 40) + if n % 23 == 0 { 120. } else { 0. };
                if ms > 120. { slow.push(json!([size, ms])) } else { usual.push(json!([size, ms])) }
            }
            json!({"series": [
                {"id": "usual", "title": "requests", "points": usual},
                {"id": "slow", "title": "slower than 120 ms", "color": "red", "points": slow}
            ]})
        }
        _ => json!({"series": []}),
    }
}

/// Says the CPU chart's new points, once it has been read, each [`POINT_EVERY`].
fn chart_points(out: &Mutex<std::io::Stdout>) {
    loop {
        std::thread::sleep(POINT_EVERY);
        if !CPU_WATCHED.load(Ordering::Relaxed) {
            continue;
        }
        let now = now_ms();
        let series: Vec<Value> = charted(&Value::Null)
            .into_iter()
            .map(|(at, id, _)| json!({"id": id, "points": [[now, cpu_at(at, now)]]}))
            .collect();
        if let Ok(line) = wire::notification("chart/points", &json!({"view": "cpu", "series": series})) {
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
        Some("logs") => Ok(json!({"open": {"view": "log", "item": item}})),
        Some("cpu") => Ok(json!({"open": {"view": "cpu", "item": item}})),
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

/// With `FAKE_CONTAINERS_LATE`, whether this read of History is refused: the first only, the view
/// said changed when it has been read.
fn refused_while_reading(out: &Arc<Mutex<std::io::Stdout>>) -> bool {
    if std::env::var_os("FAKE_CONTAINERS_LATE").is_none() || REFUSED_ONCE.swap(true, Ordering::Relaxed) {
        return false;
    }
    let out = Arc::clone(out);
    std::thread::spawn(move || {
        std::thread::sleep(READ_LATE);
        if let Ok(line) = wire::notification("view/changed", &json!({"view": "history"})) {
            send(&out, &line);
        }
    });
    true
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
        "stats/get" if asked("--stats", "FAKE_CONTAINERS_STATS").as_deref() == Some("broken") => {
            Err((wire::INVALID_PARAMS, "the numbers are not to be had".to_owned()))
        }
        "stats/get" => Ok(stats(params)),
        "row/get" => details(params),
        "series/list" => Ok(edge_series(series(params))),
        "spans/list" => Ok(spans()),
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
    {
        let out = Arc::clone(&out);
        std::thread::spawn(move || chart_points(&out));
    }
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(Incoming::Request { id, method, params }) = wire::decode(&line) else { continue };
        let answered = if method == "spans/list" && refused_while_reading(&out) {
            Err((wire::INVALID_PARAMS, "reading the containers' history…".to_owned()))
        } else {
            answer(&method, &params, &open, &removed)
        };
        let reply = match answered {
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

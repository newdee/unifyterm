//! `ut plugin serve` and `ut plugin schema` as keepane's server runs them: the program itself, its
//! standard input and output, settings and data of the test's own.

use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// Sends `requests` to one `ut plugin serve` with the settings `settings`, each once the one before
/// it is answered (requests are answered on threads of their own, so ones sent together may be
/// answered in any order), then ends its input; the answers, in the order asked.
fn serve(settings: &str, requests: &[Value]) -> Vec<Value> {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("config.toml");
    std::fs::write(&file, settings).expect("a settings file");
    let mut child = Command::new(env!("CARGO_BIN_EXE_ut"))
        .args(["plugin", "serve"])
        .env("UNIFYTERM_DATA_DIR", folder.path().join("data"))
        .env("UNIFYTERM_CONFIG", &file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start ut plugin serve");
    let mut input = child.stdin.take().expect("its input");
    // Read on a thread of its own, so that an answer that never comes fails the test, not hangs it.
    let output = child.stdout.take().expect("its output");
    let (send, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufRead::lines(std::io::BufReader::new(output)).map_while(Result::ok) {
            let _ = send.send(line);
        }
    });
    let mut answers: Vec<Value> = Vec::new();
    for request in requests {
        writeln!(input, "{request}").expect("send");
        loop {
            let Ok(line) = lines.recv_timeout(WAIT) else {
                let _ = child.kill();
                panic!("no answer to {request}; before it: {answers:#?}");
            };
            let message: Value = serde_json::from_str(&line).expect("JSON");
            if message.get("id") == request.get("id") {
                answers.push(message);
                break;
            }
        }
    }
    // Ended only now: its end stops the plugins.
    drop(input);
    let ended = child.wait_with_output().expect("it ends with its input");
    assert!(ended.status.success(), "{}", String::from_utf8_lossy(&ended.stderr));
    answers
}

/// The longest an answer may take.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

fn request(id: u64, method: &str, params: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

/// Answers written from the bridge's threads reach the output: `ut` itself holds no lock on it.
#[test]
fn every_request_is_answered_by_the_program() {
    let answers = serve(
        "[plugins.gone]\ncommand = ['no-such-program-for-the-test']\n",
        &[
            request(1, "hello", &json!({"bridge": 1, "client": {"name": "test", "version": "0"}})),
            request(2, "plugins/list", &json!({})),
            request(3, "plugin/start", &json!({"plugin": "gone"})),
            request(4, "plugin/call", &json!({"plugin": "gone", "method": "tool/call", "params": {}})),
            request(5, "plugin/start", &json!({"plugin": "other"})),
        ],
    );
    let ids: Vec<u64> = answers.iter().filter_map(|answer| answer["id"].as_u64()).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5], "{answers:#?}");
    assert_eq!(answers[0]["result"]["ut"], json!(env!("CARGO_PKG_VERSION")));
    assert_eq!(answers[1]["result"]["plugins"], json!([{"name": "gone", "state": "stopped"}]));
    assert_eq!(answers[2]["result"]["state"], json!("failed"), "{}", answers[2]);
    assert_eq!(answers[3]["error"]["code"], json!(-32003), "not offered to the web page");
    assert_eq!(answers[4]["error"]["code"], json!(-32002), "no such plugin");
}

#[test]
fn the_schema_printed_is_the_one_kept_in_the_repository() {
    let output = Command::new(env!("CARGO_BIN_EXE_ut")).args(["plugin", "schema"]).output().expect("ut plugin schema");
    assert!(output.status.success());
    let kept = include_str!("../../../docs/plugin-schema.json").replace("\r\n", "\n");
    assert!(String::from_utf8_lossy(&output.stdout) == kept, "ut plugin schema is docs/plugin-schema.json");
}

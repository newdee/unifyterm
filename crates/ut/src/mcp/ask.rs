//! Asking the person, for a plugin's tool (`person/confirm`), through the agent's own program:
//! MCP's elicitation, a form with no fields. Only when that program said in its hello that it can
//! (`capabilities.elicitation`, with forms); else the answer is "cannot". Accept is yes; decline and
//! cancel are no, and so is no answer within [`ASK_WAIT`]; an error is "cannot".

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
pub(crate) use unifyterm_plugin::confirm::ASK_WAIT;
use unifyterm_plugin::confirm::Answer;

/// Asks the person through the agent's program.
pub(crate) struct Asker {
    /// Whether the agent's program can ask: said in its hello.
    can: Arc<AtomicBool>,
    /// What it answers to what `ut mcp` asks it, as standard input brings them.
    answers: Mutex<Receiver<Value>>,
    next: AtomicU64,
}

impl Asker {
    /// An asker that hears the answers on `answers`, and may ask once `can` says so.
    pub(crate) fn new(can: Arc<AtomicBool>, answers: Receiver<Value>) -> Self {
        Self { can, answers: Mutex::new(answers), next: AtomicU64::new(0) }
    }

    /// The person's answer to `message`, asked by writing with `write`, waited for `wait`.
    pub(crate) fn ask(&self, message: &str, write: &dyn Fn(&Value) -> bool, wait: Duration) -> Answer {
        if !self.can.load(Ordering::Relaxed) {
            return Answer::Cannot;
        }
        let id = format!("ut-ask-{}", self.next.fetch_add(1, Ordering::Relaxed));
        if !write(&request(&id, message)) {
            return Answer::Cannot;
        }
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        match answer_to(&answers, &id, wait) {
            Some(response) => answer_of(&response),
            // No answer in time: no.
            None => Answer::No,
        }
    }
}

/// Whether the agent's program can ask with a form, by the capabilities of its hello: `elicitation`
/// given, as `{}` (forms) or with `form` among its ways.
pub(crate) fn can_ask_with(capabilities: &Value) -> bool {
    match capabilities.get("elicitation") {
        Some(Value::Object(ways)) => ways.is_empty() || ways.contains_key("form"),
        _ => false,
    }
}

/// The ask: a form with no fields, the message all of it.
fn request(id: &str, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "elicitation/create",
        "params": { "message": message, "requestedSchema": { "type": "object", "properties": {} } },
    })
}

/// Whether a message on standard input is an answer to what `ut mcp` asked, not an ask of its own.
pub(crate) fn is_answer(message: &Value) -> bool {
    message.get("method").is_none()
        && message.get("id").is_some()
        && (message.get("result").is_some() || message.get("error").is_some())
}

/// The answer with `id`, within `wait`; others (late ones) passed over.
fn answer_to(answers: &Receiver<Value>, id: &str, wait: Duration) -> Option<Value> {
    let until = Instant::now() + wait;
    loop {
        match answers.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(answer) if answer["id"].as_str() == Some(id) => return Some(answer),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
        }
    }
}

/// The person's answer in the program's: accept is yes, decline and cancel no, an error "cannot".
fn answer_of(response: &Value) -> Answer {
    match response["result"]["action"].as_str() {
        Some("accept") => Answer::Yes,
        Some("decline" | "cancel") => Answer::No,
        _ => Answer::Cannot,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn the_agent_s_program_can_ask_only_when_its_hello_says_it_can_with_a_form() {
        assert!(can_ask_with(&json!({"elicitation": {}})), "2025-06-18: forms");
        assert!(can_ask_with(&json!({"elicitation": {"form": {}, "url": {}}})));
        assert!(!can_ask_with(&json!({"elicitation": {"url": {}}})), "links only");
        assert!(!can_ask_with(&json!({"roots": {}})));
        assert!(!can_ask_with(&json!({"elicitation": true})));
        assert!(!can_ask_with(&Value::Null));
    }

    #[test]
    fn the_person_s_answer_is_yes_no_or_cannot() {
        let (give, answers) = mpsc::channel();
        let can = Arc::new(AtomicBool::new(false));
        let asker = Asker::new(Arc::clone(&can), answers);
        let written = Mutex::new(Vec::<Value>::new());
        let write = |message: &Value| {
            written.lock().expect("written").push(message.clone());
            true
        };
        let short = Duration::from_millis(200);
        assert_eq!(asker.ask("Delete?", &write, short), Answer::Cannot, "its hello did not say it can");
        assert!(written.lock().expect("written").is_empty(), "nothing asked");
        can.store(true, Ordering::Relaxed);
        for (action, answer) in [("accept", Answer::Yes), ("decline", Answer::No), ("cancel", Answer::No)] {
            let id = format!("ut-ask-{}", asker.next.load(Ordering::Relaxed));
            give.send(json!({"jsonrpc": "2.0", "id": "ut-ask-old", "result": {"action": "accept"}}))
                .expect("a late one");
            give.send(json!({"jsonrpc": "2.0", "id": id, "result": {"action": action, "content": {}}})).expect("sent");
            assert_eq!(asker.ask("Delete?", &write, short), answer, "{action}");
        }
        let id = format!("ut-ask-{}", asker.next.load(Ordering::Relaxed));
        give.send(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "no"}})).expect("sent");
        assert_eq!(asker.ask("Delete?", &write, short), Answer::Cannot, "an error");
        assert_eq!(asker.ask("Delete?", &write, short), Answer::No, "no answer in time");
        assert_eq!(asker.ask("Delete?", &|_: &Value| false, short), Answer::Cannot, "could not be asked");
        let first = written.lock().expect("written")[0].clone();
        assert_eq!(first["method"], "elicitation/create");
        assert_eq!(first["params"]["message"], "Delete?");
        assert_eq!(first["params"]["requestedSchema"], json!({"type": "object", "properties": {}}));
        assert!(is_answer(&json!({"jsonrpc": "2.0", "id": "x", "result": {}})));
        assert!(!is_answer(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call"})), "an ask");
        assert!(!is_answer(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})));
    }
}

//! A plugin asks the person whether to go on, from one of its tools (`person/confirm`, 0.30): a
//! tool that deletes asks before each call. Only the program the agent talks to can ask (`ut mcp`,
//! through the agent's own program: MCP's elicitation), and only while an agent's call of one of
//! the plugin's tools is in progress, once a call. Elsewhere (the window, a second ask, an ask out of
//! a call, an agent's program that cannot ask) the answer is "cannot", and the plugin does not do it.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How long the person is given to answer; no answer by then: no.
pub const ASK_WAIT: Duration = Duration::from_secs(120);
/// The most characters of the plugin's message shown.
pub const MESSAGE_MOST: usize = 500;

/// What the plugin asks with.
#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct Asked {
    pub message: String,
}

/// The person's answer.
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "ConfirmAnswer")]
pub enum Answer {
    Yes,
    No,
    /// The person could not be asked: the plugin does not do it.
    Cannot,
}

/// What the plugin is given back.
#[derive(Deserialize, Serialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
pub struct Answered {
    pub answer: Answer,
}

/// Asks the person `message` (said as shown), within [`ASK_WAIT`].
pub type Ask = Arc<dyn Fn(&str) -> Answer + Send + Sync>;

/// Whether a plugin may ask the person now, and how. Clones share whether it may.
#[derive(Clone, Default)]
pub struct Confirm {
    /// How the person is asked; none: they cannot be, here.
    ask: Option<Ask>,
    /// Who asks (`Title (name)`), while a call is in progress and its one ask is not used.
    open: Arc<Mutex<Option<String>>>,
}

impl std::fmt::Debug for Confirm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Confirm").field("can_ask", &self.ask.is_some()).field("open", &self.open).finish()
    }
}

impl Confirm {
    /// The person asked with `ask`.
    #[must_use]
    pub fn by(ask: Ask) -> Self {
        Self { ask: Some(ask), open: Arc::default() }
    }

    /// Asking the same way, for another plugin: whether it may ask now is its own.
    #[must_use]
    pub fn fresh(&self) -> Self {
        Self { ask: self.ask.clone(), open: Arc::default() }
    }

    /// A call of one of the plugin's tools begins: it may ask once, said as asked by `who`.
    pub fn open_for(&self, who: String) {
        *self.open() = Some(who);
    }

    /// The call is over: it may not ask.
    pub fn close(&self) {
        *self.open() = None;
    }

    fn open(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The person's answer to `asked`: asked when a call is in progress and has not asked yet.
    #[must_use]
    pub fn ask(&self, asked: &Asked) -> Answer {
        let Some(ask) = &self.ask else { return Answer::Cannot };
        let Some(who) = self.open().take() else { return Answer::Cannot };
        let message: String = asked.message.chars().take(MESSAGE_MOST).collect();
        ask(&format!("{who} asks: {message}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_asks_once_a_call_only_where_the_person_can_be_asked() {
        let shown = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&shown);
        let confirm = Confirm::by(Arc::new(move |message: &str| {
            seen.lock().expect("shown").push(message.to_owned());
            Answer::Yes
        }));
        let asked = Asked { message: "Delete the table?".into() };
        assert_eq!(confirm.ask(&asked), Answer::Cannot, "out of a call");
        let shared = confirm.clone();
        shared.open_for("MCP (mcp)".into());
        assert_eq!(confirm.ask(&asked), Answer::Yes, "a clone shares the call");
        assert_eq!(confirm.ask(&asked), Answer::Cannot, "once a call");
        confirm.open_for("MCP (mcp)".into());
        confirm.close();
        assert_eq!(confirm.ask(&asked), Answer::Cannot, "the call is over");
        confirm.open_for("MCP (mcp)".into());
        assert_eq!(confirm.ask(&Asked { message: "x".repeat(MESSAGE_MOST + 50) }), Answer::Yes);
        let other = confirm.fresh();
        confirm.open_for("MCP (mcp)".into());
        assert_eq!(other.ask(&asked), Answer::Cannot, "another plugin, out of its own call");
        other.open_for("GitHub (github)".into());
        assert_eq!(other.ask(&asked), Answer::Yes, "asked the same way in its own");
        let shown = shown.lock().expect("shown").clone();
        assert_eq!(shown[0], "MCP (mcp) asks: Delete the table?", "who asks, first");
        assert_eq!(shown[1].chars().count(), "MCP (mcp) asks: ".len() + MESSAGE_MOST, "the message cut");
        assert_eq!(shown[2], "GitHub (github) asks: Delete the table?");
        let nowhere = Confirm::default();
        nowhere.open_for("MCP (mcp)".into());
        assert_eq!(nowhere.ask(&asked), Answer::Cannot, "no way to ask here: the window");
    }

    #[test]
    fn the_answer_is_written_as_the_protocol_says() {
        for (answer, word) in [(Answer::Yes, "yes"), (Answer::No, "no"), (Answer::Cannot, "cannot")] {
            assert_eq!(
                serde_json::to_value(Answered { answer }).expect("written"),
                serde_json::json!({"answer": word})
            );
        }
    }
}

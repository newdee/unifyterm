//! What a plugin says it offers (its answer to `initialize`), and the rules UnifyTerm holds it
//! to before using any of it. A plugin that breaks a rule of the whole (its protocol, its name,
//! two views of one id) is not used; a single action or view that breaks one is left out, and
//! the plugin is told why in UnifyTerm's log and `ut plugin check`.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// The longest a plugin's name may be: it names a settings table and a part of the secrets.
const NAME_MOST: usize = 32;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub protocol: u32,
    /// Small letters, digits and `-`: `[plugins.NAME]`, the secrets' part, the tools' prefix.
    pub name: String,
    /// As shown: "Feishu".
    pub title: String,
    pub version: String,
    #[serde(default)]
    pub views: Vec<View>,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub tools: Vec<Tool>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    pub kind: ViewKind,
    pub title: String,
    /// The filters, in order ("All", "Unread", "@me"); the first is shown first.
    #[serde(default)]
    pub filters: Vec<String>,
}

/// How UnifyTerm draws a view. A kind this version does not know is read, and the view left out.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    /// A list and the conversation of the row chosen, as the mail.
    Inbox,
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub id: String,
    pub title: String,
    /// The one key that runs it, in the part `on` names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub on: Scope,
    /// The views it is for; none: every view of the plugin.
    #[serde(default)]
    pub views: Vec<String>,
    /// It sends something (a message, an answer): then it must ask first.
    #[serde(default)]
    pub sends: bool,
    /// The question asked before it runs; `y` runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Input>,
}

/// What an action acts on.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    View,
    Item,
    Thread,
    Message,
}

/// What UnifyTerm asks for before the action runs.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Input {
    /// The part to write in: the people it goes to, the words.
    Compose,
}

/// A tool for agents, given through `ut mcp` as `<plugin>_<name>`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub title: String,
    /// It only reads.
    #[serde(default)]
    pub read_only: bool,
    /// It writes a draft, which the person sends (or not).
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub input_schema: serde_json::Value,
}

impl Manifest {
    /// The manifest as UnifyTerm uses it, and a sentence for each thing left out of it; an error
    /// when the plugin as a whole cannot be used.
    pub fn check(mut self) -> Result<(Self, Vec<String>)> {
        if self.protocol != crate::PROTOCOL {
            bail!("{} speaks the plugin protocol {}, and this UnifyTerm {}", self.name, self.protocol, crate::PROTOCOL);
        }
        if !is_name(&self.name) {
            bail!("the name {:?} is not small letters, digits and -, at most {NAME_MOST}", self.name);
        }
        let mut said = Vec::new();
        for (at, view) in self.views.iter().enumerate() {
            if self.views[..at].iter().any(|before| before.id == view.id) {
                bail!("two views are named {:?}", view.id);
            }
        }
        self.views.retain(|view| {
            let known = view.kind != ViewKind::Unknown;
            if !known {
                said.push(format!("view {:?}: its kind is not one this UnifyTerm draws", view.id));
            }
            known
        });
        let views: Vec<String> = self.views.iter().map(|view| view.id.clone()).collect();
        let mut kept: Vec<Action> = Vec::new();
        for action in std::mem::take(&mut self.actions) {
            match refusal(&action, &kept, &views) {
                Some(why) => said.push(format!("action {:?}: {why}", action.id)),
                None => kept.push(action),
            }
        }
        self.actions = kept;
        let mut tools: Vec<Tool> = Vec::new();
        for tool in std::mem::take(&mut self.tools) {
            if !is_tool_name(&tool.name) {
                said.push(format!("tool {:?}: its name is not small letters, digits and _", tool.name));
            } else if tools.iter().any(|before| before.name == tool.name) {
                said.push(format!("tool {:?}: a second of that name", tool.name));
            } else {
                tools.push(tool);
            }
        }
        self.tools = tools;
        Ok((self, said))
    }

    /// The tools agents are given: those that only read or only draft. Sending is the person's.
    pub fn agents_tools(&self) -> impl Iterator<Item = &Tool> {
        self.tools.iter().filter(|tool| tool.read_only || tool.draft)
    }
}

/// Why an action is left out, if it is: the rules each action keeps to.
fn refusal(action: &Action, kept: &[Action], views: &[String]) -> Option<String> {
    if action.id.trim().is_empty() {
        return Some("it has no id".into());
    }
    if kept.iter().any(|before| before.id == action.id) {
        return Some("a second action of that id".into());
    }
    // Nothing is sent without the person saying yes to it.
    if action.sends && action.confirm.as_deref().is_none_or(|ask| ask.trim().is_empty()) {
        return Some("it sends, and asks nothing first (give it confirm)".into());
    }
    if let Some(key) = &action.key
        && key.chars().count() != 1
    {
        return Some(format!("its key {key:?} is not one key"));
    }
    if let Some(missing) = action.views.iter().find(|view| !views.contains(view)) {
        return Some(format!("it is for the view {missing:?}, which the plugin does not have"));
    }
    None
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MOST
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

fn is_tool_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feishu() -> serde_json::Value {
        serde_json::json!({
            "protocol": 1, "name": "feishu", "title": "Feishu", "version": "0.1.0",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats", "filters": ["All", "Unread"]}],
            "actions": [
                {"id": "reply", "title": "Reply", "key": "r", "on": "thread", "sends": true,
                 "confirm": "Send this reply?", "input": "compose"},
                {"id": "read", "title": "Mark read", "key": "U", "on": "item"}
            ],
            "tools": [
                {"name": "chats", "title": "Recent chats", "readOnly": true},
                {"name": "draft_reply", "title": "Draft a reply", "draft": true},
                {"name": "send", "title": "Send"}
            ]
        })
    }

    fn checked(json: serde_json::Value) -> Result<(Manifest, Vec<String>)> {
        serde_json::from_value::<Manifest>(json).expect("a manifest").check()
    }

    #[test]
    fn a_plugin_that_keeps_the_rules_is_used_as_it_is() {
        let (manifest, said) = checked(feishu()).expect("used");
        assert!(said.is_empty(), "{said:?}");
        assert_eq!((manifest.views.len(), manifest.actions.len(), manifest.tools.len()), (1, 2, 3));
        assert_eq!(manifest.actions[0].input, Some(Input::Compose));
        let given: Vec<&str> = manifest.agents_tools().map(|tool| tool.name.as_str()).collect();
        assert_eq!(given, ["chats", "draft_reply"], "agents read and draft; sending is the person's");
    }

    #[test]
    fn a_plugin_is_not_used_when_the_whole_breaks_a_rule() {
        let mut other = feishu();
        other["protocol"] = 2.into();
        assert!(format!("{:#}", checked(other).expect_err("refused")).contains("protocol 2"));
        for name in ["", "Feishu", "fei shu", "-x", "feishu/../x", &"a".repeat(33)] {
            let mut bad = feishu();
            bad["name"] = name.into();
            assert!(checked(bad).is_err(), "the name {name:?} is refused");
        }
        let mut twice = feishu();
        twice["views"] = serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "A"}, {"id": "chats", "kind": "inbox", "title": "B"}
        ]);
        assert!(format!("{:#}", checked(twice).expect_err("refused")).contains("two views"));
    }

    #[test]
    fn a_part_that_breaks_a_rule_is_left_out_and_said() {
        let mut json = feishu();
        json["views"]
            .as_array_mut()
            .expect("views")
            .push(serde_json::json!({"id": "week", "kind": "agenda", "title": "Week"}));
        let actions = json["actions"].as_array_mut().expect("actions");
        actions.push(serde_json::json!({"id": "send-now", "title": "Send", "on": "thread", "sends": true}));
        actions.push(
            serde_json::json!({"id": "blank", "title": "Ask blank", "on": "thread", "sends": true, "confirm": " "}),
        );
        actions.push(serde_json::json!({"id": "read", "title": "Again", "on": "item"}));
        actions.push(serde_json::json!({"id": "chord", "title": "Two keys", "key": "dd", "on": "item"}));
        actions.push(serde_json::json!({"id": "elsewhere", "title": "X", "on": "item", "views": ["mail"]}));
        json["tools"].as_array_mut().expect("tools").push(serde_json::json!({"name": "Bad-Name", "title": "X"}));
        let (manifest, said) = checked(json).expect("used, less what breaks a rule");
        assert_eq!(manifest.views.len(), 1, "a kind it does not draw is left out");
        let ids: Vec<&str> = manifest.actions.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(ids, ["reply", "read"], "{said:?}");
        assert_eq!(said.len(), 7, "each left out is said: {said:?}");
        assert!(said.iter().any(|line| line.contains("send-now") && line.contains("asks nothing first")));
        assert!(said.iter().any(|line| line.contains("blank") && line.contains("asks nothing first")));
        assert!(said.iter().any(|line| line.contains("week")));
    }
}

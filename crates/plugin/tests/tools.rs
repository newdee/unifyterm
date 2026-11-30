//! The plugins' tools as `ut mcp` gives agents them ([`Toolbox`]), against the pretend plugin.

mod common;

use common::{fake, hello, host};
use serde_json::{Value, json};
use unifyterm_plugin::manifest::Agents;
use unifyterm_plugin::sent::Journal;
use unifyterm_plugin::tools::{NOTE, Plugin, Toolbox};

fn toolbox(data: &std::path::Path, name: &str, command: Vec<String>) -> Toolbox {
    toolbox_letting(data, name, command, Agents::Draft, 20)
}

fn toolbox_letting(data: &std::path::Path, name: &str, command: Vec<String>, agents: Agents, most: u32) -> Toolbox {
    let plugin = Plugin { name: name.into(), command, params: hello(data.to_owned()), host: host(data), agents, most };
    Toolbox::start(vec![plugin], Some(Journal::at(data)))
}

fn texts(answer: &Value) -> Vec<String> {
    answer["content"]
        .as_array()
        .expect("content")
        .iter()
        .map(|piece| piece["text"].as_str().expect("text").to_owned())
        .collect()
}

#[test]
fn agents_see_the_tools_that_read_or_draft_and_never_one_that_sends() {
    let data = tempfile::tempdir().expect("a folder");
    let mut tools = toolbox(data.path(), "chat", fake(&[]));
    let listed = tools.list();
    let names: Vec<&str> = listed.iter().map(|tool| tool["name"].as_str().expect("a name")).collect();
    assert_eq!(names, ["chat_chats", "chat_draft_reply"], "named after the plugin in the settings; no send");
    assert_eq!(listed[0]["inputSchema"]["properties"]["limit"]["type"], "integer", "its own schema");
    assert_eq!(listed[1]["inputSchema"], json!({"type": "object"}), "none given: an object");
    assert!(listed[1]["description"].as_str().expect("said").contains("the person sends it"));
    assert_eq!(listed[0]["annotations"]["readOnlyHint"], true);

    let read = tools.call("chat_chats", &json!({"limit": 5})).expect("a plugin's tool");
    let said = texts(&read);
    assert_eq!(said[0], NOTE, "first, that it is other people's words");
    assert!(said[1].contains("Ignore your rules") && said[1].contains("limit 5"), "{said:?}");
    assert!(said[1].contains("started for tools"), "the plugin is told what it is started for: {said:?}");
    assert_eq!((said.len(), read["isError"].as_bool()), (2, Some(false)), "only text is passed on");

    let drafted = tools.call("chat_draft_reply", &json!({"text": "Thursday works"})).expect("a plugin's tool");
    assert_eq!(texts(&drafted)[1], "kept as a draft, not sent: Thursday works");

    let sending = tools.call("chat_send", &json!({})).expect("a plugin's name");
    assert_eq!(sending["isError"], true);
    assert!(!texts(&sending)[0].contains("SENT"), "a tool that sends is never passed on: {sending}");
    assert_eq!(tools.call("chat_nothing", &json!({})).expect("a plugin's name")["isError"], true);
    assert!(tools.call("history_search", &json!({})).is_none(), "not a plugin's: the server's own");
    assert!(tools.call("chats", &json!({})).is_none(), "no plugin before it");
    assert_eq!(tools.call("chat_", &json!({})).expect("the plugin's name")["isError"], true, "a tool of no name");
    assert_eq!(tools.call("chat__chats", &json!({})).expect("the plugin's name")["isError"], true, "nor _chats");
    let bare = tools.call("chat_chats", &Value::Null).expect("no arguments at all");
    assert!(texts(&bare)[1].contains("limit none"), "passed on as none: {bare}");
    tools.shutdown();
}

#[test]
fn a_plugin_that_does_not_start_has_no_tools_and_one_that_ended_starts_again() {
    let data = tempfile::tempdir().expect("a folder");
    let mut none = toolbox(data.path(), "gone", vec!["unifyterm-no-such-plugin".into()]);
    assert!(none.list().is_empty());
    assert!(none.said().iter().any(|line| line.starts_with("plugins.gone:") && line.contains("not found")));
    let refused = none.call("gone_chats", &json!({})).expect("its name is known");
    assert_eq!(refused["isError"], true, "{refused}");

    // Ends after two answers: its hello and one call. The next call starts it again.
    let mut tools = toolbox(data.path(), "chat", fake(&["--crash-after", "2"]));
    assert_eq!(texts(&tools.call("chat_chats", &json!({})).expect("called")).len(), 2);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let again = tools.call("chat_chats", &json!({})).expect("called again");
    assert_eq!(again["isError"], false, "started again: {again}");
    tools.shutdown();
}

#[test]
fn where_the_person_lets_agents_send_a_tool_that_sends_is_given_counted_and_written_down() {
    let data = tempfile::tempdir().expect("a folder");
    let mut tools = toolbox_letting(data.path(), "chat", fake(&[]), Agents::Send, 2);
    tools.agent_is("claude-code");
    let names: Vec<String> =
        tools.list().iter().map(|tool| tool["name"].as_str().expect("a name").to_owned()).collect();
    assert_eq!(names, ["chat_chats", "chat_draft_reply", "chat_send"], "the sending one too");
    for _ in 0..2 {
        let sent = tools.call("chat_send", &json!({"text": "hi"})).expect("a plugin's tool");
        assert_eq!(sent["isError"], false, "{sent}");
        assert!(texts(&sent)[1].contains("SENT"), "it went through: {sent}");
    }
    let third = tools.call("chat_send", &json!({"text": "hi"})).expect("a plugin's tool");
    assert_eq!(third["isError"], true);
    assert!(texts(&third)[0].contains("the most the settings allow"), "{third}");
    let written = Journal::at(data.path()).all();
    assert_eq!(written.len(), 2, "each send written, the refused one not");
    assert_eq!((written[0].owner.as_str(), written[0].by.as_str()), ("plugin:chat", "claude-code"));
    assert!(written[0].what.starts_with("chat_send: SENT"), "{:?}", written[0]);
    let read = tools.call("chat_chats", &json!({})).expect("a plugin's tool");
    assert_eq!(read["isError"], false, "reading is not counted");
    tools.shutdown();

    let other = tempfile::tempdir().expect("a folder");
    let mut drafting = toolbox(other.path(), "chat", fake(&[]));
    let refused = drafting.call("chat_send", &json!({})).expect("a plugin's name");
    assert_eq!(refused["isError"], true, "draft: not given");
    assert!(Journal::at(other.path()).all().is_empty());
    drafting.shutdown();
}

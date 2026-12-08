//! The plugins' tools as `ut mcp` gives agents them ([`Toolbox`]), against the pretend plugin.

mod common;

use common::{fake, hello, host};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use unifyterm_plugin::confirm::{Answer, Confirm};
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
    assert_eq!(
        names,
        ["chat_chats", "chat_draft_reply", "chat_read", "chat_propose"],
        "named after the plugin in the settings; no send; then the made ones"
    );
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
    assert_eq!(none.list(), Vec::<serde_json::Value>::new());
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
    assert_eq!(
        names,
        ["chat_chats", "chat_draft_reply", "chat_send", "chat_delete", "chat_read", "chat_propose"],
        "the sending ones too"
    );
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
    assert_eq!(Journal::at(other.path()).all(), Vec::<unifyterm_plugin::sent::Sent>::new());
    drafting.shutdown();
}

/// A toolbox whose plugin may send, the person asked with `answer` (what was asked kept in `asked`).
fn asking_toolbox(
    data: &std::path::Path,
    answer: Option<(Answer, std::time::Duration)>,
    asked: &Arc<Mutex<Vec<String>>>,
) -> Toolbox {
    let shown = Arc::clone(asked);
    let confirm = match answer {
        // The person takes `thinking` to answer.
        Some((answer, thinking)) => Confirm::by(Arc::new(move |message: &str| {
            shown.lock().expect("asked").push(message.to_owned());
            std::thread::sleep(thinking);
            answer
        })),
        None => Confirm::default(),
    };
    let plugin = Plugin {
        name: "chat".into(),
        command: fake(&[]),
        params: hello(data.to_owned()),
        host: host(data).asking(confirm),
        agents: Agents::Send,
        most: 5,
    };
    Toolbox::start(vec![plugin], Some(Journal::at(data)))
}

#[test]
fn a_tool_asks_the_person_once_in_its_call_and_takes_the_time_it_says() {
    let data = tempfile::tempdir().expect("a folder");
    let asked = Arc::new(Mutex::new(Vec::new()));
    // The person takes 20 s, the deleting 12 s: past the 10 s every call had before, within the
    // 30 the tool says; 32 in all, the person's time not the plugin's.
    let mut tools = asking_toolbox(data.path(), Some((Answer::Yes, std::time::Duration::from_secs(20))), &asked);
    let deleted = tools.call("chat_delete", &json!({"ms": 12_000})).expect("a plugin's tool");
    assert_eq!(deleted["isError"], false, "{deleted}");
    assert_eq!(texts(&deleted)[1], "DELETED after 12000 ms");
    let shown = asked.lock().expect("asked").clone();
    assert_eq!(shown.len(), 1);
    assert!(shown[0].ends_with("(chat) asks: Delete the chat with Lin?"), "who asks, first: {shown:?}");
    let written = Journal::at(data.path()).all();
    assert_eq!(written.len(), 1, "counted and written down");
    assert!(written[0].what.starts_with("chat_delete: DELETED"), "{:?}", written[0]);
    assert!(!data.path().join(unifyterm_plugin::sent::SENDING).read_dir().is_ok_and(|mut left| left.next().is_some()));
    tools.shutdown();

    for (answer, said) in [(Some((Answer::No, std::time::Duration::ZERO)), "\"no\""), (None, "\"cannot\"")] {
        let other = tempfile::tempdir().expect("a folder");
        let mut tools = asking_toolbox(other.path(), answer, &asked);
        let refused = tools.call("chat_delete", &json!({})).expect("a plugin's tool");
        assert_eq!(refused["isError"], true, "{refused}");
        assert!(text_of(&refused).contains(&format!("the person said {said}")), "{refused}");
        assert!(Journal::at(other.path()).all().is_empty(), "not sent: not written");
        tools.shutdown();
    }
}

#[test]
fn a_call_past_the_tool_s_wait_may_have_been_done() {
    let data = tempfile::tempdir().expect("a folder");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut tools = asking_toolbox(data.path(), Some((Answer::Yes, std::time::Duration::ZERO)), &asked);
    let late = tools.call("chat_delete", &json!({"ms": 31_000})).expect("a plugin's tool");
    assert_eq!(late["isError"], true);
    assert_eq!(text_of(&late), "chat: no answer in 30 s; it may have been done: look before calling again");
    let written = Journal::at(data.path()).all();
    assert_eq!(written.len(), 1, "counted: it may have been done");
    assert_eq!(written[0].what, "chat_delete (no answer in time: it may have been sent)");
    tools.shutdown();
}

#[test]
fn a_send_the_plugin_says_may_have_gone_is_counted_and_said_so() {
    let data = tempfile::tempdir().expect("a folder");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut tools = asking_toolbox(data.path(), Some((Answer::Yes, std::time::Duration::ZERO)), &asked);
    let broken = tools.call("chat_delete", &json!({"broken": true})).expect("a plugin's tool");
    assert_eq!(broken["isError"], true);
    let said = text_of(&broken);
    assert_eq!(said, "chat: may have been sent: No answer from the service; it may have been deleted: look first");
    assert!(!said.contains("did not send"), "{said}");
    let written = Journal::at(data.path()).all();
    assert_eq!(written.len(), 1, "counted");
    assert_eq!(
        written[0].what,
        "chat_delete (No answer from the service; it may have been deleted: look first: it may have been sent)"
    );
    // A plain refusal (no maybeSent) is not counted, as before.
    let other = tempfile::tempdir().expect("a folder");
    let mut refusing = asking_toolbox(other.path(), Some((Answer::No, std::time::Duration::ZERO)), &asked);
    let refused = refusing.call("chat_delete", &json!({"broken": true})).expect("a plugin's tool");
    assert!(text_of(&refused).contains("did not send"), "{refused}");
    assert_eq!(Journal::at(other.path()).all(), Vec::<unifyterm_plugin::sent::Sent>::new());
    tools.shutdown();
    refusing.shutdown();
}

fn text_of(answer: &Value) -> String {
    texts(answer).join("\n")
}

#[test]
fn agents_read_the_views_that_let_them_and_propose_entries_without_secrets() {
    let data = tempfile::tempdir().expect("a folder");
    let mut tools = toolbox(data.path(), "chat", fake(&[]));
    tools.agent_is("helper");
    let listed = tools.list();
    let read = listed.iter().find(|tool| tool["name"] == "chat_read").expect("made");
    assert_eq!(read["inputSchema"]["properties"]["view"]["enum"], json!(["chats", "calendar", "feeds"]), "not @");
    assert_eq!(read["annotations"]["readOnlyHint"], true);
    let propose = listed.iter().find(|tool| tool["name"] == "chat_propose").expect("made");
    let said = propose["description"].as_str().expect("said");
    assert!(said.contains("url (Address, needed)") && !said.contains("token ("), "no secret offered: {said}");

    // An inbox's list, one line an item, the subtitle set in; then a conversation in full.
    let list = tools.call("chat_read", &json!({"view": "chats", "limit": 2})).expect("made");
    let text = text_of(&list);
    assert_eq!(list["isError"], false, "{text}");
    assert!(text.starts_with(unifyterm_plugin::made::NOTE), "{text}");
    assert!(
        text.contains(
            "- c1 · Lin · 2025-11-29 02:42 UTC · unread · tags: release\n  Can the release move to Thursday?"
        ),
        "{text}"
    );
    assert!(text.contains("(1 more not shown") && !text.contains("- c3"), "cut to the limit, and said: {text}");
    let thread = text_of(&tools.call("chat_read", &json!({"view": "chats", "item": "c1"})).expect("made"));
    assert!(
        thread.contains("- Lin · 2025-11-29 02:42 UTC · files: plan.txt\n  Can the build and the tests make it?"),
        "{thread}"
    );
    let week = text_of(&tools.call("chat_read", &json!({"view": "calendar", "filter": "Work"})).expect("made"));
    assert!(week.contains("Standup") && week.contains(" to "), "{week}");

    // What it may not: a view not offered, a filter it has not, an item of a calendar.
    for (asked, why) in [
        (json!({"view": "mentions"}), "no view \"mentions\""),
        (json!({"view": "chats", "filter": "Starred"}), "no filter \"Starred\""),
        (json!({"view": "calendar", "item": "x"}), "list only"),
        (json!({}), "say which view"),
        (json!({"view": "chats", "query": "refuse"}), "that search is not taken here"),
    ] {
        let answer = tools.call("chat_read", &asked).expect("made");
        assert_eq!(answer["isError"], true, "{asked}");
        assert!(text_of(&answer).contains(why), "{asked}: {}", text_of(&answer));
        assert!(!text_of(&answer).contains("the plugin refused"), "as the plugin wrote it: {}", text_of(&answer));
    }

    // A proposal: no secret, no field the view has not; one that is right waits in the list.
    let secret =
        tools.call("chat_propose", &json!({"view": "feeds", "fields": {"url": "https://a.example", "token": "t"}}));
    assert!(text_of(&secret.expect("made")).contains("token is a secret"));
    let odd = tools.call("chat_propose", &json!({"view": "feeds", "fields": {"colour": "red"}})).expect("made");
    assert!(text_of(&odd).contains("no field \"colour\""), "{}", text_of(&odd));
    let refused = tools.call("chat_propose", &json!({"view": "feeds", "fields": {"name": "x"}})).expect("made");
    assert_eq!(text_of(&refused), "a feed needs its address", "the plugin's reason as it wrote it");
    let proposed = tools
        .call("chat_propose", &json!({"view": "feeds", "fields": {"url": "https://b.example/feed", "name": "B"}}))
        .expect("made");
    assert_eq!(proposed["isError"], false, "{}", text_of(&proposed));
    let feeds = text_of(&tools.call("chat_read", &json!({"view": "feeds"})).expect("made"));
    assert!(feeds.contains("Token: (secret)") && !feeds.contains("url:old"), "a secret's name is never given: {feeds}");
    assert!(
        feeds.contains("- proposed p1 by helper · Address: https://b.example/feed · Name: B · waits for the person"),
        "{feeds}"
    );
    tools.shutdown();
}

#[test]
fn agents_read_a_tree_s_parents_and_its_numbers_of_the_view_or_of_the_row() {
    let data = tempfile::tempdir().expect("a folder");
    let containers = |args: &[&str]| common::example("fake_containers", args);
    let mut tools = toolbox(data.path(), "containers", containers(&["--tree", "--stats", "view"]));
    let read = text_of(&tools.call("containers_read", &json!({"view": "containers"})).expect("made"));
    assert!(read.starts_with(unifyterm_plugin::made::NOTE), "{read}");
    assert!(read.contains("containers (table):\nstats: Running: 4 · Stopped: 2 · Memory: "), "{read}");
    assert!(read.contains("- a1f3 · Name: shop-api-1"), "{read}");
    assert!(read.contains(" · parent: project-shop\n"), "{read}");
    // An item's details: the view's numbers are not of it, so none.
    let one = text_of(&tools.call("containers_read", &json!({"view": "containers", "item": "d4e8"})).expect("made"));
    assert!(!one.contains("stats:"), "{one}");
    let mut tools = toolbox(data.path(), "containers", containers(&["--stats", "row"]));
    let one = text_of(&tools.call("containers_read", &json!({"view": "containers", "item": "d4e8"})).expect("made"));
    assert!(one.contains("stats: CPU: ") && one.contains("% · Memory: 406847488 bytes · Up: "), "{one}");
    assert!(one.contains("postgres"), "{one}");
    // Numbers not given: said in their place, and the rows read all the same.
    let mut tools = toolbox(data.path(), "containers", containers(&["--stats", "broken"]));
    let read = text_of(&tools.call("containers_read", &json!({"view": "containers"})).expect("made"));
    assert!(read.contains("containers (table):\nstats: not given: the numbers are not to be had\n- "), "{read}");
    assert!(read.contains("- a1f3 · Name: shop-api-1"), "{read}");
}

#[test]
fn agents_read_a_timeline_s_rows_and_states_and_a_trend_as_its_last_number() {
    let data = tempfile::tempdir().expect("a folder");
    let mut tools = toolbox(data.path(), "containers", common::example("fake_containers", &["--panels"]));
    let read = text_of(&tools.call("containers_read", &json!({"view": "history"})).expect("made"));
    assert!(read.starts_with(unifyterm_plugin::made::NOTE), "{read}");
    assert!(read.contains("history (timeline):\n"), "{read}");
    assert!(read.contains("- project-shop · shop (compose) · (as the rows under it)"), "{read}");
    assert!(read.contains("- a3d9 · shop-api-3 · parent: project-shop · "), "{read}");
    assert!(read.contains("restarting "), "{read}");
    assert!(read.contains("- f0a1 · migrate-0412 · ") && read.contains("exited since "), "{read}");
    let table = text_of(&tools.call("containers_read", &json!({"view": "containers"})).expect("made"));
    let api = table.lines().find(|line| line.contains("shop-api-1")).expect("its row");
    let last = api.split(" · ").find_map(|cell| cell.strip_prefix("CPU, last minute: ")).expect("its trend");
    assert!(last.parse::<f64>().is_ok_and(|cpu| (0.0..=1.0).contains(&cpu)), "the last number, not a list: {api}");
    let exited = table.lines().find(|line| line.contains("migrate-0412")).expect("its row");
    assert!(exited.contains(" · CPU, last minute:  · "), "no trend: empty, as any empty cell: {exited}");
    tools.shutdown();
}

//! UnifyTerm's side against the pretend plugin (`examples/fake_plugin.rs`, built with the tests):
//! what it answers, and each way it can go wrong.

use std::path::PathBuf;
use std::time::Duration;

use unifyterm_plugin::client::{Client, END_WAIT};
use unifyterm_plugin::types::{
    ActionRunParams, Compose, FileGetParams, HostInfo, InitializeParams, ItemsListParams, ThreadGetParams,
};
use unifyterm_plugin::wire::{GetFile, GetThread, ListItems, Notice, RunAction};

/// The pretend plugin, next to this test's own program (`target/<profile>/examples`).
fn fake(args: &[&str]) -> Vec<String> {
    let deps = std::env::current_exe().expect("the test's program");
    let examples = deps.parent().and_then(std::path::Path::parent).expect("target/<profile>").join("examples");
    let program = examples.join(format!("fake_plugin{}", std::env::consts::EXE_SUFFIX));
    assert!(program.is_file(), "{} is built with the tests", program.display());
    std::iter::once(program.display().to_string()).chain(args.iter().map(|&arg| arg.to_owned())).collect()
}

fn hello(data_dir: PathBuf) -> InitializeParams {
    InitializeParams {
        protocol: unifyterm_plugin::PROTOCOL,
        host: HostInfo { name: "UnifyTerm".into(), version: "test".into(), os: std::env::consts::OS.into() },
        data_dir,
        settings: serde_json::json!({}),
        proxy: None,
        locale: "en".into(),
    }
}

#[test]
fn a_plugin_is_greeted_asked_and_ended() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, left_out) = Client::start(&fake(&[]), &hello(data.path().to_owned())).expect("started");
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!((client.manifest.name.as_str(), client.manifest.icon.as_str()), ("fake", "F"));
    let page = client
        .call::<ListItems>(&ItemsListParams { view: "chats".into(), ..ItemsListParams::default() })
        .expect("a page");
    assert_eq!(page.items.len(), 3);
    let thread =
        client.call::<GetThread>(&ThreadGetParams { view: "chats".into(), id: "c1".into() }).expect("a thread");
    assert_eq!(thread.messages.len(), 2);
    let reply = ActionRunParams {
        action: "reply".into(),
        view: "chats".into(),
        item: Some("c1".into()),
        compose: Some(Compose { to: vec!["Lin".into()], body: "Thursday works".into(), ..Compose::default() }),
        ..ActionRunParams::default()
    };
    assert!(client.call::<RunAction>(&reply).expect("done").note.is_some_and(|note| note.starts_with("sent")));
    let file = FileGetParams { view: "chats".into(), item: "c1".into(), message: "m2".into(), index: 0 };
    let got = client.call::<GetFile>(&file).expect("a file");
    let path = got.within(data.path()).expect("in the plugin's folder");
    assert_eq!(std::fs::read_to_string(path).expect("read"), "the plan\n");
    let refused = client.call::<RunAction>(&ActionRunParams {
        action: "nothing".into(),
        view: "chats".into(),
        ..ActionRunParams::default()
    });
    assert!(format!("{:#}", refused.expect_err("refused")).contains("refused action/run"));
    client.shutdown();
}

#[test]
fn a_plugin_of_another_protocol_is_not_used_and_one_that_breaks_a_rule_is_used_less_it() {
    let data = tempfile::tempdir().expect("a folder");
    let error = Client::start(&fake(&["--protocol", "2"]), &hello(data.path().to_owned())).expect_err("refused");
    assert!(format!("{error:#}").contains("protocol 2"), "{error:#}");
    let (client, left_out) = Client::start(&fake(&["--sloppy"]), &hello(data.path().to_owned())).expect("used");
    assert!(
        left_out.iter().any(|line| line.contains("send-now") && line.contains("asks nothing first")),
        "{left_out:?}"
    );
    assert!(client.manifest.actions.iter().all(|action| action.id != "send-now"));
    client.shutdown();
    let missing = vec!["unifyterm-no-such-plugin".to_owned()];
    assert!(
        format!("{:#}", Client::start(&missing, &hello(data.path().to_owned())).expect_err("no program"))
            .contains("start")
    );
}

#[test]
fn lines_that_are_no_message_and_what_it_says_on_standard_error_are_kept_and_passed_over() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) =
        Client::start(&fake(&["--garbage", "--stderr"]), &hello(data.path().to_owned())).expect("started");
    let page = client.call::<ListItems>(&ItemsListParams { view: "chats".into(), ..ItemsListParams::default() });
    assert_eq!(page.expect("answered all the same").items.len(), 3);
    std::thread::sleep(Duration::from_millis(200));
    let said = client.said();
    assert!(said.iter().any(|line| line.contains("not a JSON message")), "{said:?}");
    assert!(said.iter().any(|line| line.contains("fake_plugin: started")), "{said:?}");
    client.shutdown();
}

#[test]
fn a_line_longer_than_a_message_may_be_is_not_read_and_the_next_one_is() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) = Client::start(&fake(&["--long"]), &hello(data.path().to_owned())).expect("started");
    let page = client.call::<ListItems>(&ItemsListParams { view: "chats".into(), ..ItemsListParams::default() });
    assert_eq!(page.expect("the answer after it is read").items.len(), 3);
    let said = client.said();
    // One line said for each (it writes one before the hello and one before the list): the rest
    // of a long line is passed over, not read as lines of its own.
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said.iter().all(|line| line.contains("not read")), "{said:?}");
    assert!(client.notices(Duration::ZERO).is_empty(), "the long line is no notice");
    client.shutdown();
}

#[test]
fn a_plugin_that_reads_nothing_makes_a_long_call_time_out_not_hang() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) = Client::start(&fake(&["--deaf"]), &hello(data.path().to_owned())).expect("started");
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Far more than a pipe holds: written by a thread of its own, the call still waits only so long.
        let body = "x".repeat(4 * 1024 * 1024);
        let reply = ActionRunParams {
            action: "reply".into(),
            view: "chats".into(),
            compose: Some(Compose { body, ..Compose::default() }),
            ..ActionRunParams::default()
        };
        let outcome = client.call_waiting::<RunAction>(&reply, Duration::from_millis(300));
        drop(client);
        let _ = done.send(outcome.map(|_| ()).map_err(|error| format!("{error:#}")));
    });
    let outcome = finished.recv_timeout(Duration::from_secs(8)).expect("the call came back, and the plugin was ended");
    assert!(outcome.expect_err("no answer").contains("did not answer"));
}

#[test]
fn a_plugin_that_ends_when_its_input_closes_is_not_kept_waiting() {
    let data = tempfile::tempdir().expect("a folder");
    let (client, _) = Client::start(&fake(&["--till-eof"]), &hello(data.path().to_owned())).expect("started");
    let started = std::time::Instant::now();
    client.shutdown();
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}: its input closed, it ended", started.elapsed());
}

#[test]
fn a_plugin_that_does_not_end_when_asked_is_ended_within_the_one_wait() {
    let data = tempfile::tempdir().expect("a folder");
    let (client, _) = Client::start(&fake(&["--deaf"]), &hello(data.path().to_owned())).expect("started");
    let started = std::time::Instant::now();
    client.shutdown();
    let took = started.elapsed();
    assert!(took >= END_WAIT && took < END_WAIT + Duration::from_millis(800), "{took:?}: given {END_WAIT:?} in all");
}

#[test]
fn a_plugin_that_is_not_used_is_ended_at_once_not_after_a_wait() {
    let data = tempfile::tempdir().expect("a folder");
    let started = std::time::Instant::now();
    assert!(Client::start(&fake(&["--protocol", "2"]), &hello(data.path().to_owned())).is_err());
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}: asked to end, it ended", started.elapsed());
}

#[test]
fn a_plugin_that_does_not_answer_in_time_or_ends_is_an_error_not_a_hang() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut slow, _) =
        Client::start(&fake(&["--slow", "1500"]), &hello(data.path().to_owned())).expect("started, slowly");
    let late = slow.call_waiting::<ListItems>(
        &ItemsListParams { view: "chats".into(), ..ItemsListParams::default() },
        Duration::from_millis(200),
    );
    assert!(format!("{:#}", late.expect_err("too late")).contains("did not answer"));
    drop(slow);
    // Initialize and one answer; it ends before the third.
    let (mut short, _) =
        Client::start(&fake(&["--crash-after", "2"]), &hello(data.path().to_owned())).expect("started");
    let params = ItemsListParams { view: "chats".into(), ..ItemsListParams::default() };
    assert!(short.call::<ListItems>(&params).is_ok(), "the second answer comes");
    assert!(format!("{:#}", short.call::<ListItems>(&params).expect_err("ended")).contains("ended"));
    assert!(short.ended());
}

#[test]
fn what_a_plugin_says_unasked_is_kept_until_asked_for() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) =
        Client::start(&fake(&["--notify-every", "100"]), &hello(data.path().to_owned())).expect("started");
    let mut notices = Vec::new();
    for _ in 0..20 {
        notices.extend(client.notices(Duration::from_millis(200)));
        if notices.iter().any(|notice| matches!(notice, Notice::Badge(_))) {
            break;
        }
    }
    assert!(
        notices.iter().any(|notice| matches!(notice, Notice::Notify(notify) if notify.title == "Lin")),
        "{notices:?}"
    );
    assert!(notices.iter().any(|notice| matches!(notice, Notice::Badge(badge) if badge.count >= 3)), "{notices:?}");
    client.shutdown();
}

//! UnifyTerm's side against the pretend plugin (`examples/fake_plugin.rs`, built with the tests):
//! what it answers, and each way it can go wrong.

use std::time::Duration;

use unifyterm_plugin::client::{Client, END_WAIT};
use unifyterm_plugin::types::{
    ActionRunParams, Compose, FileGetParams, ItemsListParams, LogCloseParams, LogOpenParams, RowGetParams,
    ThreadGetParams,
};
use unifyterm_plugin::wire::{
    CloseLog, GetFile, GetRow, GetThread, ListItems, ListRows, ListSeries, Notice, OpenLog, RunAction,
};

mod common;

use common::{example, fake, hello, host};

#[test]
fn a_plugin_is_greeted_asked_and_ended() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, left_out) =
        Client::start(&fake(&[]), &hello(data.path().to_owned()), host(data.path())).expect("started");
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!((client.manifest.name.as_str(), client.manifest.icon.as_str()), ("fake", "F"));
    let feeds = client.manifest.views.iter().find(|view| view.id == "feeds").expect("its feeds");
    let (fields, editable) = feeds.sources().expect("a sources view's fields");
    assert_eq!((fields.len(), editable), (3, ["name".to_owned(), "token".to_owned()].as_slice()));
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
    let error = Client::start(&fake(&["--protocol", "2"]), &hello(data.path().to_owned()), host(data.path()))
        .expect_err("refused");
    assert!(format!("{error:#}").contains("protocol 2"), "{error:#}");
    let (client, left_out) =
        Client::start(&fake(&["--sloppy"]), &hello(data.path().to_owned()), host(data.path())).expect("used");
    assert!(
        left_out.iter().any(|line| line.contains("send-now") && line.contains("asks nothing first")),
        "{left_out:?}"
    );
    assert!(client.manifest.actions.iter().all(|action| action.id != "send-now"));
    client.shutdown();
    let missing = vec!["unifyterm-no-such-plugin".to_owned()];
    assert!(
        format!(
            "{:#}",
            Client::start(&missing, &hello(data.path().to_owned()), host(data.path())).expect_err("no program")
        )
        .contains("start")
    );
}

#[test]
fn lines_that_are_no_message_and_what_it_says_on_standard_error_are_kept_and_passed_over() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) =
        Client::start(&fake(&["--garbage", "--stderr"]), &hello(data.path().to_owned()), host(data.path()))
            .expect("started");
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
    let (mut client, _) =
        Client::start(&fake(&["--long"]), &hello(data.path().to_owned()), host(data.path())).expect("started");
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
    let (mut client, _) =
        Client::start(&fake(&["--deaf"]), &hello(data.path().to_owned()), host(data.path())).expect("started");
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
    let (client, _) =
        Client::start(&fake(&["--till-eof"]), &hello(data.path().to_owned()), host(data.path())).expect("started");
    let started = std::time::Instant::now();
    client.shutdown();
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}: its input closed, it ended", started.elapsed());
}

#[test]
fn a_plugin_that_does_not_end_when_asked_is_ended_within_the_one_wait() {
    let data = tempfile::tempdir().expect("a folder");
    let (client, _) =
        Client::start(&fake(&["--deaf"]), &hello(data.path().to_owned()), host(data.path())).expect("started");
    let started = std::time::Instant::now();
    client.shutdown();
    let took = started.elapsed();
    // Ended after the one wait, not long after (a loaded machine takes a moment to end a process).
    assert!(took >= END_WAIT && took < END_WAIT + Duration::from_secs(2), "{took:?}: given {END_WAIT:?} in all");
}

#[test]
fn a_plugin_that_is_not_used_is_ended_at_once_not_after_a_wait() {
    let data = tempfile::tempdir().expect("a folder");
    let started = std::time::Instant::now();
    assert!(Client::start(&fake(&["--protocol", "2"]), &hello(data.path().to_owned()), host(data.path())).is_err());
    // Less than the end's one wait: it was asked to end, and ended; it was not waited for.
    assert!(started.elapsed() < END_WAIT, "{:?}: asked to end, it ended", started.elapsed());
}

#[test]
fn a_plugin_that_does_not_answer_in_time_or_ends_is_an_error_not_a_hang() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut slow, _) = Client::start(&fake(&["--slow", "1500"]), &hello(data.path().to_owned()), host(data.path()))
        .expect("started, slowly");
    let late = slow.call_waiting::<ListItems>(
        &ItemsListParams { view: "chats".into(), ..ItemsListParams::default() },
        Duration::from_millis(200),
    );
    let late = late.expect_err("too late");
    assert!(late.downcast_ref::<unifyterm_plugin::client::NoAnswer>().is_some(), "told as no answer: {late:#}");
    assert!(format!("{late:#}").contains("did not answer"));
    drop(slow);
    // Initialize and one answer; it ends before the third.
    let (mut short, _) =
        Client::start(&fake(&["--crash-after", "2"]), &hello(data.path().to_owned()), host(data.path()))
            .expect("started");
    let params = ItemsListParams { view: "chats".into(), ..ItemsListParams::default() };
    assert!(short.call::<ListItems>(&params).is_ok(), "the second answer comes");
    assert!(format!("{:#}", short.call::<ListItems>(&params).expect_err("ended")).contains("ended"));
    assert!(short.ended());
}

#[test]
fn what_a_plugin_says_unasked_is_kept_until_asked_for() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) =
        Client::start(&fake(&["--notify-every", "100"]), &hello(data.path().to_owned()), host(data.path()))
            .expect("started");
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

#[test]
fn what_a_plugin_offers_changes_while_it_runs_and_not_under_another_name() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) =
        Client::start(&fake(&["--manifest-change", "100"]), &hello(data.path().to_owned()), host(data.path()))
            .expect("started");
    assert_eq!(client.manifest.views[0].filters, ["All", "Unread"], "as it said at first");
    let mut notices = Vec::new();
    for _ in 0..20 {
        notices.extend(client.notices(Duration::from_millis(200)));
        if !notices.is_empty() {
            break;
        }
    }
    let changed: Vec<_> = notices.iter().filter(|notice| matches!(notice, Notice::ManifestChanged(_))).collect();
    assert_eq!(changed.len(), 1, "the one under another name is not passed on: {notices:?}");
    let Notice::ManifestChanged(manifest) = changed[0] else { unreachable!() };
    assert_eq!(manifest.views[0].id, "pinned", "a view more, first");
    assert_eq!(manifest.views[1].filters, ["All", "Unread", "Starred"], "passed on as checked");
    assert_eq!(client.manifest.views[1].filters, ["All", "Unread", "Starred"], "what it offers from now on");
    assert!(client.manifest.actions.iter().any(|action| action.id == "star"));
    let said = client.said();
    assert!(said.iter().any(|line| line.contains("a plugin's name stays while it runs")), "{said:?}");
    assert_eq!(client.manifest.name, "fake");
    client.shutdown();
}

#[test]
fn notices_not_wanted_are_not_kept_but_a_changed_manifest_is_taken() {
    let data = tempfile::tempdir().expect("a folder");
    let (mut client, _) = Client::start(
        &fake(&["--notify-every", "50", "--manifest-change", "400"]),
        &hello(data.path().to_owned()),
        host(data.path()),
    )
    .expect("started");
    // Some come while they are still wanted, and are let go once they are not.
    std::thread::sleep(Duration::from_millis(150));
    let _ = client.said();
    client.notices_unwanted();
    let mut kept = Vec::new();
    for _ in 0..10 {
        kept.extend(client.notices(Duration::from_millis(100)));
        if client.manifest.views.iter().any(|view| view.id == "pinned") {
            break;
        }
    }
    assert!(client.manifest.views.iter().any(|view| view.id == "pinned"), "the changed manifest is taken");
    assert!(
        kept.iter().all(|notice| matches!(notice, Notice::ManifestChanged(_))),
        "no badge, no notify kept: {kept:?}"
    );
    client.shutdown();
}

/// The pretend container plugin, greeted.
fn containers(data: &std::path::Path) -> Client {
    let (client, left_out) =
        Client::start(&example("fake_containers", &[]), &hello(data.to_owned()), host(data)).expect("started");
    assert!(left_out.is_empty(), "{left_out:?}");
    client
}

#[test]
fn a_table_s_rows_are_listed_filtered_and_one_s_details_given() {
    use unifyterm_plugin::manifest::ViewKind;
    let data = tempfile::tempdir().expect("a folder");
    let mut client = containers(data.path());
    let kinds: Vec<_> = client.manifest.views.iter().map(|view| view.kind).collect();
    assert_eq!(
        kinds,
        [
            ViewKind::Table,
            ViewKind::Log,
            ViewKind::Log,
            ViewKind::Chart,
            ViewKind::Chart,
            ViewKind::Chart,
            ViewKind::Chart
        ]
    );
    let listed: Vec<bool> = client.manifest.views.iter().map(unifyterm_plugin::manifest::View::listed).collect();
    assert_eq!(listed, [true, true, false, true, true, true, true], "one container's log, from its row only");
    assert_eq!(client.manifest.views[0].columns.len(), 6);
    let page = |client: &mut Client, filter: Option<&str>| {
        let params =
            ItemsListParams { view: "containers".into(), filter: filter.map(str::to_owned), ..Default::default() };
        client.call::<ListRows>(&params).expect("rows")
    };
    let all = page(&mut client, None);
    assert_eq!(all.rows.len(), 6);
    assert_eq!(all.rows[3].tone, Some(unifyterm_plugin::types::RowTone::Color(unifyterm_plugin::types::Color::Red)));
    assert_eq!(page(&mut client, Some("Stopped")).rows.len(), 2, "the one restarting and the one exited");
    let details =
        client.call::<GetRow>(&RowGetParams { view: "containers".into(), id: "c9d0".into() }).expect("details");
    assert_eq!(details.title, "shop-worker-1");
    assert!(details.text.contains("REDIS_URL"), "{}", details.text);
    assert!(client.call::<GetRow>(&RowGetParams { view: "containers".into(), id: "none".into() }).is_err());
}

#[test]
fn a_log_s_lines_come_for_its_stream_till_it_is_closed_and_an_exited_container_s_ends() {
    let data = tempfile::tempdir().expect("a folder");
    let mut client = containers(data.path());
    let opened = client
        .call::<OpenLog>(&LogOpenParams { view: "logs".into(), item: Some("a1f3".into()), ..Default::default() })
        .expect("opened");
    assert_eq!((opened.title.as_str(), opened.sources.len()), ("shop-api-1", 0));
    let mut lines = Vec::new();
    for _ in 0..20 {
        for notice in client.notices(Duration::from_millis(200)) {
            if let Notice::LogLines(got) = notice {
                assert_eq!(got.stream, opened.stream, "lines of the stream opened");
                lines.extend(got.lines);
            }
        }
        if lines.len() >= 2 {
            break;
        }
    }
    assert!(lines.len() >= 2, "lines came: {lines:?}");
    assert!(lines.iter().all(|line| line.source.as_deref() == Some("shop-api-1") && line.time > 0));
    client.call::<CloseLog>(&LogCloseParams { stream: opened.stream }).expect("closed");
    let _ = client.notices(Duration::from_millis(500));
    let after = client.notices(Duration::from_millis(900));
    assert!(!after.iter().any(|notice| matches!(notice, Notice::LogLines(_))), "closed: no more lines: {after:?}");
    let merged = client.call::<OpenLog>(&LogOpenParams { view: "logs".into(), ..Default::default() }).expect("opened");
    assert_eq!(merged.sources.len(), 3, "no item: the api containers merged");
    let exited = client
        .call::<OpenLog>(&LogOpenParams { view: "logs".into(), item: Some("f0a1".into()), ..Default::default() })
        .expect("opened");
    let mut ended = None;
    for _ in 0..30 {
        for notice in client.notices(Duration::from_millis(200)) {
            if let Notice::LogEnded(end) = notice {
                ended = Some(end);
            }
        }
        if ended.is_some() {
            break;
        }
    }
    let ended = ended.expect("the exited container's stream ended");
    assert_eq!(ended.stream, exited.stream);
    assert!(ended.why.contains("exited"), "{}", ended.why);
}

#[test]
fn a_table_s_actions_open_its_log_act_on_the_rows_marked_and_ask_for_a_tab() {
    let data = tempfile::tempdir().expect("a folder");
    let mut client = containers(data.path());
    let run = |action: &str, items: Option<Vec<String>>| ActionRunParams {
        action: action.into(),
        view: "containers".into(),
        item: Some("a1f3".into()),
        items,
        ..ActionRunParams::default()
    };
    let logs = client.call::<RunAction>(&run("logs", None)).expect("logs");
    assert_eq!(
        logs.open.map(|open| (open.view, open.item)),
        Some(("log".into(), Some("a1f3".into()))),
        "the log of its row"
    );
    let restarted =
        client.call::<RunAction>(&run("restart", Some(vec!["a1f3".into(), "a2c7".into()]))).expect("restarted");
    assert!(restarted.note.is_some_and(|note| note.contains("a1f3, a2c7")), "every row marked");
    let shell = client.call::<RunAction>(&run("shell", None)).expect("a shell");
    let tab = shell.tab.expect("a tab asked for");
    assert_eq!(tab.title, "shop-api-1");
    assert_eq!(&tab.command[1..], ["--shell", "shop-api-1"]);
    let marked = client.manifest.actions.iter().filter(|action| action.many).count();
    assert_eq!(marked, 2, "restart and remove act on many");
    assert!(client.manifest.actions.iter().all(|action| !action.many || action.confirm.is_some()), "and ask first");
}

#[test]
fn a_chart_s_series_come_for_its_range_and_its_item_and_new_points_follow_once_it_is_read() {
    use unifyterm_plugin::types::SeriesListParams;
    let data = tempfile::tempdir().expect("a folder");
    let mut client = containers(data.path());
    let now = 1_800_000_000_000_i64;
    let ask = |client: &mut Client, view: &str, item: Option<&str>, hours: i64| {
        let params = SeriesListParams {
            view: view.into(),
            item: item.map(str::to_owned),
            from: Some(now - hours * 3_600_000),
            to: Some(now),
            ..SeriesListParams::default()
        };
        client.call::<ListSeries>(&params).expect("series")
    };
    let six_hours = ask(&mut client, "cpu", None, 6);
    assert_eq!(six_hours.series.len(), 4, "the running containers: three api and postgres");
    assert!(six_hours.series[0].points.len() > 2000, "more than drawn: {}", six_hours.series[0].points.len());
    assert!(six_hours.series[0].points.iter().all(|point| (0. ..=1.).contains(&point[1])), "shares");
    assert_eq!(six_hours.marks.len(), 2);
    let one = ask(&mut client, "cpu", Some("c9d0"), 1);
    assert_eq!(
        one.series.iter().map(|series| series.title.as_str()).collect::<Vec<_>>(),
        ["shop-worker-1"],
        "its item's"
    );
    let mut came = Vec::new();
    for _ in 0..20 {
        for notice in client.notices(Duration::from_millis(250)) {
            if let Notice::ChartPoints(points) = notice {
                came.push(points);
            }
        }
        if !came.is_empty() {
            break;
        }
    }
    let points = came.first().expect("new points once the chart was read");
    assert_eq!(points.view, "cpu");
    assert!(points.series.iter().all(|series| series.points.len() == 1));
    let bars = ask(&mut client, "requests", None, 1);
    assert_eq!((bars.categories.len(), bars.series.len()), (5, 3));
    let scatter = ask(&mut client, "latency", None, 1);
    assert!(scatter.series[1].points.iter().all(|point| point[1] > 120.), "the slow ones apart");
}

#[test]
fn a_tree_s_rows_name_their_parent_and_the_numbers_come_of_the_view_or_of_a_row() {
    use unifyterm_plugin::manifest::Follows;
    use unifyterm_plugin::types::StatsGetParams;
    use unifyterm_plugin::wire::GetStats;
    let data = tempfile::tempdir().expect("a folder");
    let data = data.path();
    let (mut client, left_out) =
        Client::start(&example("fake_containers", &["--tree", "--stats", "row"]), &hello(data.to_owned()), host(data))
            .expect("started");
    assert!(left_out.is_empty(), "{left_out:?}");
    let view = &client.manifest.views[0];
    assert!(view.tree() && view.details, "a tree, with details");
    assert_eq!(view.stats(), Some(Follows::Row));
    let rows =
        client.call::<ListRows>(&ItemsListParams { view: "containers".into(), ..Default::default() }).expect("rows");
    assert_eq!(rows.rows[0].id, "project-shop");
    let under: Vec<&str> = rows
        .rows
        .iter()
        .filter(|row| row.parent.as_deref() == Some("project-shop"))
        .map(|row| row.id.as_str())
        .collect();
    assert_eq!(under, ["a1f3", "a2c7", "a3d9", "c9d0"], "the shop's four");
    let of_row = client
        .call::<GetStats>(&StatsGetParams {
            view: "containers".into(),
            item: Some("d4e8".into()),
            ..Default::default()
        })
        .expect("numbers");
    let labels: Vec<&str> = of_row.stats.iter().map(|stat| stat.label.as_str()).collect();
    assert_eq!(labels, ["CPU", "Memory", "Up"]);
    assert_eq!(of_row.stats[1].kind, unifyterm_plugin::manifest::ColumnKind::Bytes);
    let of_view =
        client.call::<GetStats>(&StatsGetParams { view: "containers".into(), ..Default::default() }).expect("numbers");
    assert_eq!(of_view.stats[0].label, "Running");
    assert_eq!(of_view.stats[0].value, serde_json::json!(4));
    client.shutdown();
}

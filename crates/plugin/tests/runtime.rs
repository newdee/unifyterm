//! A plugin kept running for the window ([`runtime::run`]) against the pretend plugin: started,
//! listened to, started again when it ends, stopped.

mod common;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use common::{fake, hello, host};
use unifyterm_plugin::entries::{Edit, Entered, Saved};
use unifyterm_plugin::host::Open;
use unifyterm_plugin::runtime::{self, Answer, Ask, Event, Request, Restart, Spec, Stop};
use unifyterm_plugin::types::{ActionRunParams, ItemsListParams, SourceFrom, SourceValue, SourcesListParams};
use unifyterm_plugin::wire::Notice;

/// Short waits, for the tests; the first longer than a run of a plugin that ends at once takes
/// (one wait for what it says, 200 ms), or every run would count as a good one.
const QUICK: Restart = Restart { first: Duration::from_millis(500), most: Duration::from_secs(2) };
/// A short wait for an answer, for the tests of one that does not come.
const ANSWER_WITHIN: Duration = Duration::from_millis(300);
/// The wait for an action: long enough for a slow machine (a CI runner) to start a plugin's
/// secrets and answer, short enough for a test.
const ACT_WITHIN: Duration = Duration::from_secs(5);

/// A plugin kept running on a thread; what it was told, as it comes.
struct Running {
    stop: Arc<Stop>,
    asks: std::sync::mpsc::Sender<Request>,
    events: Arc<Mutex<Vec<Event>>>,
    thread: std::thread::JoinHandle<()>,
    data: tempfile::TempDir,
}

fn running(command: Vec<String>) -> Running {
    running_with(command, QUICK)
}

fn running_with(command: Vec<String>, restart: Restart) -> Running {
    running_acting(command, restart, ACT_WITHIN)
}

fn running_acting(command: Vec<String>, restart: Restart, act_within: Duration) -> Running {
    let data = tempfile::tempdir().expect("a folder");
    let spec = Spec {
        command,
        params: hello(data.path().to_owned()),
        restart,
        answer_within: ANSWER_WITHIN,
        act_within,
        host: host(data.path()),
    };
    let (stop, events) = (Arc::new(Stop::default()), Arc::new(Mutex::new(Vec::new())));
    let (stopping, told) = (Arc::clone(&stop), Arc::clone(&events));
    let (asks, asked) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        runtime::run(&spec, &stopping, &asked, &mut |event| {
            told.lock().unwrap_or_else(PoisonError::into_inner).push(event);
        });
    });
    Running { stop, asks, events, thread, data }
}

impl Running {
    /// Asks `ask` and waits (at most 5 s) for the answer.
    fn ask(&self, ask: Ask) -> Result<Answer, String> {
        let (reply, answer) = std::sync::mpsc::channel();
        self.asks.send(Request { ask, reply }).expect("the plugin's thread");
        answer.recv_timeout(Duration::from_secs(5)).map_err(|_| "no answer at all".to_owned())?
    }

    /// Its secret `name`, as UnifyTerm keeps it.
    fn secret(&self, name: &str) -> Option<String> {
        let key = unifyterm_secrets::Key::from_text("a long enough key text").expect("a key");
        let keeper = unifyterm_secrets::Keeper::given(self.data.path().join(unifyterm_secrets::FILE), key);
        keeper.open().expect("its secrets").get("plugin:fake", name).expect("read")
    }

    /// Waits (at most 10 s) until what was told so far passes `seen`.
    fn until(&self, seen: impl Fn(&[Event]) -> bool) -> Vec<Event> {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let events = self.events.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if seen(&events) || Instant::now() > until {
                return events;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Stops it; how long that took, and all that was told.
    fn stop(self) -> (Duration, Vec<Event>) {
        let started = Instant::now();
        self.stop.stop();
        self.thread.join().expect("the plugin's thread");
        let took = started.elapsed();
        (took, self.events.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }
}

fn ups(events: &[Event]) -> usize {
    events.iter().filter(|event| matches!(event, Event::Up { .. })).count()
}

#[test]
fn a_plugin_is_started_listened_to_and_stopped() {
    let plugin = running(fake(&["--notify-every", "50", "--stderr"]));
    let seen = plugin.until(|events| events.iter().any(|event| matches!(event, Event::Notice(Notice::Badge(_)))));
    assert!(matches!(&seen[0], Event::Up { manifest, .. } if manifest.name == "fake"), "first it is up: {:?}", seen[0]);
    assert!(seen.iter().any(|event| matches!(event, Event::Notice(Notice::Notify(notify)) if notify.title == "Lin")));
    assert!(seen.iter().any(|event| matches!(event, Event::Log(line) if line.contains("fake_plugin: started"))));
    assert!(seen.iter().any(|event| matches!(event, Event::Log(line) if line == "fake_plugin: a line for the log")));
    assert!(
        !seen.iter().any(|event| matches!(event, Event::Notice(Notice::Log(_)))),
        "its host/log is a line for the log"
    );
    let (took, all) = plugin.stop();
    assert!(took < Duration::from_secs(3), "asked to end, it ended: {took:?}");
    assert_eq!(all.last(), Some(&Event::Down { why: "stopped".into(), again_in: None }), "and it is not started again");
    assert_eq!(ups(&all), 1);
}

#[test]
fn a_plugin_that_ends_is_started_again_each_time_after_twice_the_wait() {
    // It answers the hello and ends. The first wait is long enough that a run on a busy machine
    // (its start, its end found) is never taken for a good one, which would begin the waits again.
    let slow = Restart { first: Duration::from_secs(1), most: Duration::from_secs(4) };
    let plugin = running_with(fake(&["--crash-after", "1"]), slow);
    let seen = plugin.until(|events| ups(events) >= 3);
    let (_, all) = plugin.stop();
    assert!(ups(&seen) >= 3, "started again: {seen:?}");
    let waits: Vec<Duration> = all
        .iter()
        .filter_map(|event| if let Event::Down { again_in: Some(wait), .. } = event { Some(*wait) } else { None })
        .collect();
    assert_eq!(waits[..2], [Duration::from_secs(1), Duration::from_secs(2)], "{all:?}");
    assert!(all.iter().any(|event| matches!(event, Event::Down { why, .. } if why == "it ended")));
}

#[test]
fn a_plugin_that_does_not_start_is_tried_again_and_a_stop_ends_the_wait() {
    let plugin = running(vec!["unifyterm-no-such-plugin".to_owned()]);
    let seen = plugin.until(|events| events.len() >= 3);
    assert!(ups(&seen) == 0 && seen.len() >= 3, "tried again and again: {seen:?}");
    assert!(matches!(&seen[0], Event::Down { why, again_in: Some(_) } if why.contains("not found")), "{:?}", seen[0]);
    let (took, all) = plugin.stop();
    assert!(took < Duration::from_millis(400), "in the middle of a wait (500 ms or more), stopped at once: {took:?}");
    assert_eq!(all.last(), Some(&Event::Down { why: "stopped".into(), again_in: None }));
}

#[test]
fn a_plugin_of_another_protocol_is_said_why_it_is_down() {
    let plugin = running(fake(&["--protocol", "2"]));
    let seen = plugin.until(|events| !events.is_empty());
    let _ = plugin.stop();
    assert!(matches!(&seen[0], Event::Down { why, .. } if why.contains("protocol 2")), "{seen:?}");
}

#[test]
fn no_program_is_said_and_tried_again_and_one_stopped_before_it_starts_is_never_started() {
    let plugin = running(Vec::new());
    let seen = plugin.until(|events| !events.is_empty());
    let _ = plugin.stop();
    assert!(matches!(&seen[0], Event::Down { why, again_in: Some(_) } if why.contains("no program")), "{seen:?}");
    let data = tempfile::tempdir().expect("a folder");
    let spec = Spec {
        command: fake(&[]),
        params: hello(data.path().to_owned()),
        restart: QUICK,
        answer_within: ANSWER_WITHIN,
        act_within: ACT_WITHIN,
        host: host(data.path()),
    };
    let stop = Stop::default();
    stop.stop();
    let mut told = Vec::new();
    let started = Instant::now();
    let (_asks, asked) = std::sync::mpsc::channel();
    runtime::run(&spec, &stop, &asked, &mut |event| told.push(event));
    assert!(told.is_empty() && started.elapsed() < Duration::from_millis(100), "{told:?}: not started at all");
}

fn list() -> Ask {
    Ask::List(ItemsListParams { view: "chats".into(), ..ItemsListParams::default() })
}

#[test]
fn what_the_window_asks_a_running_plugin_is_answered() {
    let plugin = running(fake(&[]));
    plugin.until(|events| ups(events) == 1);
    match plugin.ask(list()) {
        Ok(Answer::List(page)) => assert_eq!(page.items.len(), 3),
        other => panic!("{other:?}"),
    }
    let _ = plugin.stop();
}

#[test]
fn what_is_asked_while_none_runs_is_answered_at_once_with_why() {
    let plugin = running(vec!["unifyterm-no-such-plugin".to_owned()]);
    plugin.until(|events| !events.is_empty());
    let started = Instant::now();
    let answer = plugin.ask(list());
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    assert!(
        answer.as_ref().is_err_and(|why| why.starts_with("not running") && why.contains("not found")),
        "{answer:?}"
    );
    let _ = plugin.stop();
}

#[test]
fn a_plugin_that_does_not_answer_is_ended_and_started_again() {
    // It answers the hello, then reads nothing more.
    let plugin = running(fake(&["--deaf"]));
    plugin.until(|events| ups(events) == 1);
    let answer = plugin.ask(list());
    assert!(answer.as_ref().is_err_and(|why| why.contains("did not answer")), "{answer:?}");
    let seen = plugin.until(|events| ups(events) >= 2);
    let (_, all) = plugin.stop();
    assert!(ups(&seen) >= 2, "started again: {all:?}");
    assert!(
        all.iter()
            .any(|event| matches!(event, Event::Down { why, again_in: Some(_) } if why.contains("did not answer")))
    );
}

fn run(action: &str) -> Ask {
    Ask::Action(ActionRunParams { action: action.into(), view: "chats".into(), ..ActionRunParams::default() })
}

fn note(answer: Result<Answer, String>) -> String {
    match answer {
        Ok(Answer::Action(done)) => done.note.unwrap_or_default(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_plugin_keeps_its_token_and_opens_the_browser_while_it_runs_an_action() {
    let plugin = running(fake(&[]));
    plugin.until(|events| ups(events) == 1);
    assert_eq!(note(plugin.ask(run("whoami"))), "not signed in");
    assert_eq!(
        plugin.ask(run("missing")).err().as_deref(),
        Some("no action Some(\"missing\")"),
        "a refusal as the plugin wrote it"
    );
    assert_eq!(note(plugin.ask(run("login"))), "token kept: done; sign-in page: done", "asked while it was waited for");
    let seen = plugin.until(|events| events.iter().any(|event| matches!(event, Event::Open(_))));
    let opened: Vec<&Event> = seen.iter().filter(|event| matches!(event, Event::Open(_))).collect();
    assert_eq!(opened, [&Event::Open(Open::Url("https://example.com/fake-sign-in".into()))], "{seen:?}");
    assert_eq!(note(plugin.ask(run("whoami"))), "signed in with fake-token-1");
    assert_eq!(note(plugin.ask(run("logout"))), "signed out: done");
    assert_eq!(note(plugin.ask(run("whoami"))), "not signed in");
    let _ = plugin.stop();
}

#[test]
fn a_plugin_has_a_file_it_names_opened_by_the_host_while_it_runs_an_action() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("notes.txt");
    std::fs::write(&file, "x").expect("a file");
    let path = file.to_string_lossy().into_owned();
    let plugin = running(fake(&["--open-path", &path]));
    plugin.until(|events| ups(events) == 1);
    assert_eq!(note(plugin.ask(run("login"))), "token kept: done; sign-in page: done");
    let seen = plugin.until(|events| events.iter().any(|event| matches!(event, Event::Open(_))));
    let opened: Vec<&Event> = seen.iter().filter(|event| matches!(event, Event::Open(_))).collect();
    assert_eq!(opened, [&Event::Open(Open::Path(file))], "{seen:?}");
    let _ = plugin.stop();
    let gone = folder.path().join("gone.txt").to_string_lossy().into_owned();
    let plugin = running(fake(&["--open-path", &gone]));
    plugin.until(|events| ups(events) == 1);
    let said = note(plugin.ask(run("login")));
    assert!(said.ends_with(&format!("sign-in page: refused: there is nothing at {gone} (-32000)")), "{said}");
    let _ = plugin.stop();
}

#[test]
fn an_action_is_given_longer_and_one_given_up_on_says_it_may_be_done() {
    // Each answer takes 600 ms: more than a list may take here (300 ms), less than an action.
    let plugin = running(fake(&["--slow", "600"]));
    plugin.until(|events| ups(events) == 1);
    assert_eq!(note(plugin.ask(run("whoami"))), "not signed in", "an action has longer");
    let _ = plugin.stop();
    // An action given a second, and a plugin that takes three.
    let slower = running_acting(fake(&["--slow", "3000"]), QUICK, Duration::from_secs(1));
    slower.until(|events| ups(events) == 1);
    let given_up = slower.ask(run("whoami")).expect_err("no answer in time");
    assert!(given_up.contains("may have been done"), "{given_up}");
    let _ = slower.stop();
}

fn feeds(plugin: &Running) -> Vec<unifyterm_plugin::types::Source> {
    match plugin.ask(Ask::Sources(SourcesListParams { view: "feeds".into() })) {
        Ok(Answer::Sources(list)) => list.sources,
        other => panic!("{other:?}"),
    }
}

fn token_of(source: &unifyterm_plugin::types::Source) -> String {
    match source.fields.get("token") {
        Some(SourceValue::Secret { secret }) => secret.clone(),
        other => panic!("{other:?}"),
    }
}

fn edit(id: Option<&str>, fields: &[(&str, Entered)]) -> Ask {
    Ask::SourceSave(Edit {
        view: "feeds".into(),
        id: id.map(str::to_owned),
        fields: fields.iter().map(|(name, entered)| ((*name).to_owned(), entered.clone())).collect(),
        proposal: None,
    })
}

#[test]
fn an_entry_s_secret_is_kept_before_it_is_added_and_goes_when_it_is_refused_or_removed() {
    let plugin = running(fake(&[]));
    plugin.until(|events| ups(events) == 1);
    let before = feeds(&plugin);
    assert_eq!(before.iter().map(|source| source.from).collect::<Vec<_>>(), [SourceFrom::Settings, SourceFrom::Here]);
    let secret = |value: &str| Entered::Secret { value: value.into(), name: None };

    // Refused: the reason, and the secret kept for it is gone.
    let refused =
        plugin.ask(edit(None, &[("url", Entered::Text("http://plain.example".into())), ("token", secret("t0"))]));
    assert_eq!(
        refused.as_ref().err().map(String::as_str),
        Some("\"http://plain.example\" is not a feed this reads (https only)"),
        "the plugin's reason as it said it"
    );
    assert_eq!(feeds(&plugin).len(), 2);
    let told = plugin
        .ask(edit(None, &[("url", Entered::Text("https://refuse-tell.example".into())), ("token", secret("tt"))]));
    let made = told.expect_err("refused").replace("refused; its token was under ", "");
    assert!(made.starts_with("source:feeds:"), "{made}");
    assert_eq!(plugin.secret(&made), None, "the secret kept for a refused entry is gone");

    // Added: the plugin is given the secret's name, under which UnifyTerm keeps it.
    let added =
        plugin.ask(edit(None, &[("url", Entered::Text("https://new.example/feed".into())), ("token", secret("t1"))]));
    let id = match added {
        Ok(Answer::SourceSaved(Saved::Added(added))) => added.id,
        other => panic!("{other:?}"),
    };
    let now = feeds(&plugin);
    let new = now.iter().find(|source| source.id == id).expect("listed");
    let name = token_of(new);
    assert!(name.starts_with("source:feeds:") && name.ends_with(":token"), "{name}");
    assert_eq!(plugin.secret(&name).as_deref(), Some("t1"));

    // Changed: a new value under the same name; refused, the value before comes back.
    let changed =
        plugin.ask(edit(Some(&id), &[("token", Entered::Secret { value: "t2".into(), name: Some(name.clone()) })]));
    assert!(matches!(changed, Ok(Answer::SourceSaved(Saved::Changed(_)))), "{changed:?}");
    assert_eq!(token_of(feeds(&plugin).iter().find(|source| source.id == id).expect("listed")), name, "the same name");
    assert_eq!(plugin.secret(&name).as_deref(), Some("t2"));
    let refused = plugin.ask(edit(
        Some(&id),
        &[
            ("name", Entered::Text("refuse".into())),
            ("token", Entered::Secret { value: "t3".into(), name: Some(name.clone()) }),
        ],
    ));
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(plugin.secret(&name).as_deref(), Some("t2"), "put back as it was");

    // Removed: the secrets its fields named go, a name of the plugin's own (url:old) too.
    for (id, secret) in [(id.as_str(), name), ("h1", "url:old".to_owned())] {
        let removed =
            plugin.ask(Ask::SourceRemove { view: "feeds".into(), id: id.into(), secrets: vec![secret.clone()] });
        assert!(matches!(removed, Ok(Answer::SourceRemoved(_))), "{removed:?}");
        assert_eq!(plugin.secret(&secret), None, "{secret} went");
    }
    assert_eq!(feeds(&plugin).iter().map(|source| source.id.as_str()).collect::<Vec<_>>(), ["s1"]);
    let _ = plugin.stop();
}

#[test]
fn an_agent_s_proposal_shows_in_the_window_s_run_and_is_taken_or_declined_there() {
    let plugin = running(fake(&[]));
    plugin.until(|events| ups(events) == 1);
    // The agent's plugin is another process, with the same folder.
    let agent = unifyterm_plugin::tools::Plugin {
        name: "fake".into(),
        command: fake(&[]),
        params: hello(plugin.data.path().to_owned()),
        host: host(plugin.data.path()),
        agents: unifyterm_plugin::manifest::Agents::Draft,
        most: 20,
    };
    let mut tools = unifyterm_plugin::tools::Toolbox::start(vec![agent], None);
    tools.agent_is("helper");
    for url in ["https://p1.example/feed", "https://p2.example/feed"] {
        let proposed = tools.call("fake_propose", &serde_json::json!({"view": "feeds", "fields": {"url": url}}));
        assert_eq!(proposed.expect("made")["isError"], false);
    }
    tools.shutdown();
    let proposals = |plugin: &Running| match plugin.ask(Ask::Sources(SourcesListParams { view: "feeds".into() })) {
        Ok(Answer::Sources(list)) => list.proposals.into_iter().map(|one| (one.id, one.by)).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(proposals(&plugin), [("p1".to_owned(), "helper".to_owned()), ("p2".to_owned(), "helper".to_owned())]);

    // Taken: added with the proposal named, which goes.
    let mut take = edit(None, &[("url", Entered::Text("https://p1.example/feed".into()))]);
    if let Ask::SourceSave(edit) = &mut take {
        edit.proposal = Some("p1".into());
    }
    assert!(matches!(plugin.ask(take), Ok(Answer::SourceSaved(Saved::Added(_)))));
    assert_eq!(proposals(&plugin), [("p2".to_owned(), "helper".to_owned())]);
    assert!(
        feeds(&plugin)
            .iter()
            .any(|source| source.fields.get("url") == Some(&SourceValue::Text("https://p1.example/feed".into())))
    );
    // Declined: it goes, and one declined twice is the plugin's error.
    let decline =
        || Ask::SourceDecline(unifyterm_plugin::types::SourceDeclineParams { view: "feeds".into(), id: "p2".into() });
    assert!(matches!(plugin.ask(decline()), Ok(Answer::SourceDeclined(_))));
    assert_eq!(proposals(&plugin), Vec::<(String, String)>::new());
    assert!(plugin.ask(decline()).is_err());
    let _ = plugin.stop();
}

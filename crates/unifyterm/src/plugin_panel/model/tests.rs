use super::*;

fn stroke(key: &str) -> Stroke {
    Stroke::of(&gpui::Keystroke::parse_with_os(key, crate::tests::OS).expect("a key"))
}

/// A character typed, as the page takes it: as text.
fn press(panel: &mut Panel, character: &str, snapshot: &Snapshot) -> Ask {
    panel.key(&Stroke::typed(character), Some(character), snapshot)
}

fn typing(panel: &mut Panel, text: &str, snapshot: &Snapshot) {
    for letter in text.chars() {
        press(panel, &letter.to_string(), snapshot);
    }
}

fn view(id: &str, opened: Opened) -> ViewRow {
    ViewRow { id: id.to_owned(), title: id.to_owned(), keys: Vec::new(), opened, unread: 0 }
}

fn installed(name: &str, views: &[&str], latest: Option<&str>) -> Installed {
    Installed {
        name: name.to_owned(),
        icon: name[..1].to_uppercase(),
        accent: None,
        title: name.to_owned(),
        version: Some("0.1.0".to_owned()),
        origin: Origin::Source(unifyterm_plugin::source::DEFAULT.to_owned()),
        latest: latest.map(str::to_owned),
        agents: Agents::Draft,
        agents_most: 20,
        background: true,
        pinned: false,
        views: views.iter().map(|id| view(id, Opened::Directly)).collect(),
        health: Health::Up,
        status: None,
        unread: 0,
        left_out: Vec::new(),
        log: Vec::new(),
        tools: Vec::new(),
        sends: Sends::default(),
        settings: Vec::new(),
    }
}

fn mail() -> Installed {
    Installed { origin: Origin::BuiltIn, version: None, ..installed("mail", &["mail"], None) }
}

fn offer(name: &str, version: &str, installed: Option<&str>) -> Offer {
    let offered: Offered =
        serde_json::from_value(serde_json::json!({"name": name, "title": name, "version": version})).expect("an offer");
    Offer { source: unifyterm_plugin::source::DEFAULT.to_owned(), offered, installed: installed.map(str::to_owned) }
}

fn snapshot() -> Snapshot {
    Snapshot {
        installed: vec![
            mail(),
            installed("feishu", &["chats", "agenda"], None),
            installed("github", &["inbox"], Some("0.2.0")),
        ],
        sources: vec![unifyterm_plugin::source::DEFAULT.to_owned(), "https://example.com/p.json".to_owned()],
        catalog: Catalog::Read {
            offers: vec![offer("feishu", "0.2.1", Some("0.2.1")), offer("weather", "0.1.0", None)],
            unread: Vec::new(),
        },
        ..Snapshot::default()
    }
}

fn names(panel: &Panel, snapshot: &Snapshot) -> Vec<String> {
    panel.installed(snapshot).iter().map(|one| one.name.clone()).collect()
}

#[test]
fn letters_in_order_find_a_name() {
    assert!(matches("fs", "feishu chats"));
    assert!(matches("FS", "feishu"));
    assert!(matches("", "anything"));
    assert!(matches("gh in", "github inbox"));
    assert!(!matches("sf", "feishu"), "in order");
    assert!(!matches("x", "feishu"));
}

#[test]
fn what_wants_looking_at_comes_first_and_the_rest_keep_their_order() {
    let mut all = snapshot();
    let panel = Panel::default();
    assert_eq!(names(&panel, &all), ["github", "mail", "feishu"], "a later version out: first");
    assert_eq!(panel.wanting_care(&all), 1);
    all.installed[1].health = Health::Down("gone".into());
    assert_eq!(names(&panel, &all), ["feishu", "github", "mail"], "each group in the window's order");
    all.installed[1].health = Health::Up;
    all.installed[1].left_out = vec!["a view: no title".into()];
    assert!(all.wants_care(&all.installed[1]), "things left out");
    all.installed[1].left_out.clear();
    all.installed[1].views[0].keys = vec![KeyMark { key: "f9".into(), mark: Mark::Taken("plugins.b".into()) }];
    assert!(all.wants_care(&all.installed[1]), "a key someone else has");
    all.installed[1].views[0].keys.clear();
    all.failed.insert("feishu".into(), "no network".into());
    assert!(all.wants_care(&all.installed[1]), "its last install failed");
    all.failed.clear();
    all.installed[2].latest = None;
    assert_eq!(names(&panel, &all), ["mail", "feishu", "github"], "nothing to look at: the window's order");
    assert_eq!(panel.wanting_care(&all), 0);
}

#[test]
fn normal_moves_and_insert_types_the_search() {
    let all = snapshot();
    let mut panel = Panel::default();
    press(&mut panel, "j", &all);
    press(&mut panel, "j", &all);
    press(&mut panel, "j", &all);
    assert_eq!(panel.cursor, 2, "j stops at the last");
    press(&mut panel, "g", &all);
    assert_eq!(panel.cursor, 0);
    press(&mut panel, "G", &all);
    assert_eq!(panel.cursor, 2, "G is not g");
    press(&mut panel, "k", &all);
    panel.key(&stroke("up"), None, &all);
    panel.key(&stroke("up"), None, &all);
    assert_eq!(panel.cursor, 0, "k and up stop at the first");
    // Letters in NORMAL do things; in INSERT they are typed.
    press(&mut panel, "/", &all);
    assert_eq!(panel.mode, Mode::Insert);
    typing(&mut panel, "fs", &all);
    assert_eq!((panel.query.as_str(), names(&panel, &all)), ("fs", vec!["feishu".to_owned()]));
    press(&mut panel, "q", &all);
    assert_eq!(panel.query, "fsq", "q is typed while the search is");
    panel.key(&stroke("backspace"), None, &all);
    panel.key(&stroke("escape"), None, &all);
    assert_eq!((panel.mode, panel.query.as_str()), (Mode::Normal, "fs"), "Esc keeps the search");
    assert_eq!(
        panel.key(&stroke("enter"), None, &all),
        Ask::Open(Target::Plugin { name: "feishu".into(), view: Some("chats".into()) }),
        "Enter opens the row found"
    );
    panel.key(&stroke("escape"), None, &all);
    assert!(panel.query.is_empty(), "Esc in NORMAL clears the search");
    press(&mut panel, "i", &all);
    panel.key(&stroke("enter"), None, &all);
    assert_eq!(panel.mode, Mode::Normal, "Enter in INSERT goes back too");
    assert_eq!(press(&mut panel, "q", &all), Ask::Leave, "q goes back to the terminal");
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing, "Esc never leaves");
    let empty = Snapshot::default();
    let mut nothing = Panel::default();
    press(&mut nothing, "j", &empty);
    assert_eq!((nothing.cursor, nothing.key(&stroke("enter"), None, &empty)), (0, Ask::Nothing), "no rows: no harm");
}

#[test]
fn the_pages_go_round_and_the_sources_are_read_once() {
    let unread = Snapshot { catalog: Catalog::NotRead, ..snapshot() };
    let mut panel = Panel { query: "x".into(), cursor: 1, ..Panel::default() };
    assert_eq!(press(&mut panel, "]", &unread), Ask::ReadCatalog, "the available page reads the sources");
    assert_eq!((panel.page, panel.cursor, panel.query.as_str()), (Page::Available, 0, ""), "at the top, nothing typed");
    let read = snapshot();
    assert_eq!(press(&mut panel, "]", &read), Ask::Nothing, "read already");
    assert_eq!(panel.page, Page::Sources);
    press(&mut panel, "]", &read);
    assert_eq!(panel.page, Page::Installed, "round");
    press(&mut panel, "[", &read);
    assert_eq!(panel.page, Page::Sources);
    panel.key(&stroke("tab"), None, &read);
    assert_eq!(panel.page, Page::Installed, "Tab too");
    panel.key(&stroke("shift-tab"), None, &read);
    assert_eq!(panel.page, Page::Sources);
}

#[test]
fn the_installed_page_does_what_its_letters_say_and_asks_first() {
    let all = snapshot();
    let mut panel = Panel { cursor: 2, ..Panel::default() };
    assert_eq!(panel.chosen(&all).map(|one| one.name.as_str()), Some("feishu"));
    assert_eq!(press(&mut panel, "t", &all), Ask::Pin("feishu".into()));
    assert_eq!(press(&mut panel, "b", &all), Ask::Background("feishu".into()));
    assert_eq!(press(&mut panel, "r", &all), Ask::Restart("feishu".into()));
    assert_eq!(press(&mut panel, "u", &all), Ask::Nothing, "no later version");
    assert!(panel.said.as_deref().is_some_and(|said| said.contains("no later version")));
    assert_eq!(
        press(&mut panel, "2", &all),
        Ask::Open(Target::Plugin { name: "feishu".into(), view: Some("agenda".into()) }),
        "a digit opens that view"
    );
    assert_eq!(press(&mut panel, "3", &all), Ask::Nothing);
    assert_eq!(panel.said.as_deref(), Some("feishu has no view 3"));
    press(&mut panel, "x", &all);
    assert_eq!(panel.sheet, Some(Sheet::Remove { name: "feishu".into() }));
    assert_eq!(press(&mut panel, "t", &all), Ask::Nothing, "while asked, other keys do nothing");
    assert_eq!(press(&mut panel, "n", &all), Ask::Nothing);
    assert!(panel.sheet.is_none() && panel.said.as_deref() == Some("Nothing changed"));
    press(&mut panel, "x", &all);
    assert_eq!(press(&mut panel, "y", &all), Ask::Remove("feishu".into()));
    assert_eq!(panel.key(&stroke("ctrl-t"), None, &all), Ask::Nothing, "with Ctrl it is not the letter");
    // The first row: github, with a later version.
    panel.cursor = 0;
    press(&mut panel, "u", &all);
    assert!(matches!(&panel.sheet, Some(Sheet::Update { name, from, asked })
        if name == "github" && from == "0.1.0" && asked.version == "0.2.0"));
    assert_eq!(
        press(&mut panel, "y", &all),
        Ask::Update { name: "github".into(), version: "0.2.0".into() },
        "the version said yes to goes with it"
    );
}

#[test]
fn the_mail_opens_and_says_it_is_part_of_unifyterm_for_the_rest() {
    let all = snapshot();
    let mut panel = Panel { cursor: 1, ..Panel::default() };
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Open(Target::Mail));
    assert_eq!(press(&mut panel, "1", &all), Ask::Open(Target::Mail));
    for letter in ["u", "r", "x", "b", "t", "e", "a"] {
        panel.said = None;
        assert_eq!(press(&mut panel, letter, &all), Ask::Nothing, "{letter}");
        assert_eq!(panel.said.as_deref(), Some(MAIL_IS_BUILT_IN), "{letter}");
        assert!(panel.sheet.is_none() && panel.choosing.is_none());
    }
}

#[test]
fn a_plugin_not_greeted_yet_opens_at_its_first_view_and_one_from_a_row_is_not_numbered() {
    let mut all = snapshot();
    all.installed[1].views.clear();
    let mut panel = Panel { cursor: 2, ..Panel::default() };
    assert_eq!(
        panel.key(&stroke("enter"), None, &all),
        Ask::Open(Target::Plugin { name: "feishu".into(), view: None }),
        "no views known: started at its first"
    );
    assert_eq!(press(&mut panel, "1", &all), Ask::Open(Target::Plugin { name: "feishu".into(), view: None }));
    press(&mut panel, "e", &all);
    assert!(panel.choosing.is_none() && panel.said.as_deref().is_some_and(|said| said.contains("no view")));
    all.installed[1].views = vec![view("run", Opened::FromARow), view("chats", Opened::Directly)];
    assert_eq!(
        panel.key(&stroke("enter"), None, &all),
        Ask::Open(Target::Plugin { name: "feishu".into(), view: Some("chats".into()) }),
        "a view opened from a row is passed over"
    );
    assert_eq!(press(&mut panel, "2", &all), Ask::Nothing, "only one numbered");
}

#[test]
fn update_all_asks_once_for_every_later_version_not_being_worked_on() {
    let mut all = snapshot();
    all.installed[1].latest = Some("0.3.0".into());
    let mut panel = Panel::default();
    press(&mut panel, "U", &all);
    let Some(Sheet::UpdateAll { updates }) = panel.sheet.clone() else { panic!("asked: {:?}", panel.sheet) };
    let each: Vec<(&str, &str, &str)> =
        updates.iter().map(|update| (update.name.as_str(), update.from.as_str(), update.to.as_str())).collect();
    assert_eq!(each, [("feishu", "0.1.0", "0.3.0"), ("github", "0.1.0", "0.2.0")]);
    assert_eq!(
        press(&mut panel, "y", &all),
        Ask::UpdateAll(vec![("feishu".into(), "0.3.0".into()), ("github".into(), "0.2.0".into())])
    );
    all.working.insert(Work::Plugin("github".into()), "Downloading github 0.2.0…".into());
    press(&mut panel, "U", &all);
    assert!(
        matches!(&panel.sheet, Some(Sheet::UpdateAll { updates }) if updates.len() == 1),
        "one being downloaded: left"
    );
    panel.key(&stroke("escape"), None, &all);
    all.installed[1].latest = None;
    all.working.clear();
    all.installed[2].latest = None;
    assert_eq!(press(&mut panel, "U", &all), Ask::Nothing);
    assert_eq!(
        (panel.sheet.is_none(), panel.said.as_deref()),
        (true, Some("No plugin has a later version in its source"))
    );
}

#[test]
fn agents_are_let_send_only_after_asking_and_go_back_to_drafts_at_once() {
    let mut all = snapshot();
    let mut panel = Panel { cursor: 2, ..Panel::default() };
    assert_eq!(press(&mut panel, "a", &all), Ask::Nothing, "asked first");
    assert_eq!(panel.sheet, Some(Sheet::AllowSending { name: "feishu".into(), title: "feishu".into(), most: 20 }));
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing);
    press(&mut panel, "a", &all);
    assert_eq!(press(&mut panel, "y", &all), Ask::SetAgents { name: "feishu".into(), agents: Agents::Send });
    all.installed[1].agents = Agents::Send;
    assert_eq!(
        press(&mut panel, "a", &all),
        Ask::SetAgents { name: "feishu".into(), agents: Agents::Draft },
        "taking it back asks nothing"
    );
}

#[test]
fn starting_again_is_refused_while_it_is_worked_on_or_runs_elsewhere() {
    let mut all = snapshot();
    let mut panel = Panel { cursor: 2, ..Panel::default() };
    all.installed[1].health = Health::Elsewhere;
    assert_eq!(press(&mut panel, "r", &all), Ask::Nothing);
    assert!(panel.said.as_deref().is_some_and(|said| said.contains("another UnifyTerm window")));
    all.installed[1].health = Health::NotStarted;
    assert_eq!(press(&mut panel, "r", &all), Ask::Restart("feishu".into()), "not started: started");
    all.working.insert(Work::Plugin("feishu".into()), "Starting feishu again…".into());
    assert_eq!(press(&mut panel, "r", &all), Ask::Nothing);
    assert_eq!(panel.said.as_deref(), Some("Not now: Starting feishu again…"));
}

#[test]
fn a_view_s_key_is_chosen_after_its_view_and_backspace_takes_it_away() {
    let all = snapshot();
    let mut panel = Panel { cursor: 2, ..Panel::default() };
    press(&mut panel, "e", &all);
    assert_eq!(panel.choosing, Some(Choosing::View { name: "feishu".into() }), "two views: which one first");
    press(&mut panel, "2", &all);
    assert_eq!(panel.choosing, Some(Choosing::Key { name: "feishu".into(), view: "agenda".into() }));
    assert_eq!(press(&mut panel, "q", &all), Ask::Nothing, "a letter alone is no key, and does not leave");
    assert_eq!(
        panel.key(&stroke("ctrl-alt-r"), None, &all),
        Ask::SetKeys { name: "feishu".into(), view: "agenda".into(), keys: Some(vec!["ctrl-alt-r".into()]) }
    );
    assert!(panel.choosing.is_none());
    panel.cursor = 0;
    press(&mut panel, "e", &all);
    assert_eq!(
        panel.choosing,
        Some(Choosing::Key { name: "github".into(), view: "inbox".into() }),
        "one view: its key at once"
    );
    assert_eq!(
        panel.key(&stroke("f9"), None, &all),
        Ask::SetKeys { name: "github".into(), view: "inbox".into(), keys: Some(vec!["f9".into()]) },
        "a function key alone is a key"
    );
    press(&mut panel, "e", &all);
    assert_eq!(
        panel.key(&stroke("backspace"), None, &all),
        Ask::SetKeys { name: "github".into(), view: "inbox".into(), keys: Some(Vec::new()) }
    );
    press(&mut panel, "e", &all);
    panel.key(&stroke("escape"), None, &all);
    assert!(panel.choosing.is_none() && panel.said.as_deref() == Some("No key changed"));
}

#[test]
fn the_available_page_puts_what_is_not_installed_first_and_asks_before_installing() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Available, ..Panel::default() };
    let shown: Vec<&str> = panel.offers(&all).iter().map(|offer| offer.offered.name.as_str()).collect();
    assert_eq!(shown, ["weather", "feishu"]);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing, "asked first");
    let Some(Sheet::Install { asked, .. }) = panel.sheet.clone() else { panic!("asked: {:?}", panel.sheet) };
    let labels: Vec<&str> = asked.facts.iter().map(|fact| fact.label).collect();
    assert_eq!(labels, ["Built", "From", "After yes"], "what the source says; no build for this system: heeded");
    assert!(asked.facts[0].heeded() && !asked.facts[1].heeded());
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing, "not taken: nothing was downloaded");
    panel.key(&stroke("enter"), None, &all);
    assert_eq!(press(&mut panel, "y", &all), Ask::Install(offer("weather", "0.1.0", None)));
    press(&mut panel, "j", &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing, "installed: said, not installed again");
    assert_eq!(panel.said.as_deref(), Some("feishu 0.2.1 is installed"));
    assert_eq!(press(&mut panel, "R", &all), Ask::ReadCatalog);
    press(&mut panel, "/", &all);
    typing(&mut panel, "wea", &all);
    assert_eq!(panel.offers(&all).len(), 1, "found by letters");
}

#[test]
fn the_sources_page_adds_and_takes_away_sources_but_not_the_default() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Sources, ..Panel::default() };
    assert_eq!(press(&mut panel, "x", &all), Ask::Nothing);
    assert_eq!(panel.said.as_deref(), Some("The default source stays"));
    press(&mut panel, "j", &all);
    press(&mut panel, "x", &all);
    assert_eq!(press(&mut panel, "y", &all), Ask::RemoveSource("https://example.com/p.json".into()));
    assert_eq!(press(&mut panel, "R", &all), Ask::ReadCatalog);
    press(&mut panel, "a", &all);
    typing(&mut panel, "me/p", &all);
    panel.key(&stroke("backspace"), None, &all);
    assert_eq!(panel.sheet, Some(Sheet::AddSource { text: "me/".into() }));
    press(&mut panel, "p", &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::AddSource("me/p".into()));
    press(&mut panel, "a", &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing, "nothing typed: nothing added");
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing);
    assert!(panel.sheet.is_none());
}

fn asked(name: &str, version: &str) -> Asked {
    Asked {
        name: name.into(),
        title: name.into(),
        version: version.into(),
        about: String::new(),
        icon: "W".into(),
        accent: None,
        facts: vec![Fact::heed("Version", "the source says 0.1.0, the program says 0.1.1".into())],
    }
}

#[test]
fn a_plugin_being_downloaded_or_held_is_not_asked_for_again_and_others_are() {
    let mut all = snapshot();
    all.working.insert(Work::Plugin("weather".into()), "Downloading weather 0.1.0…".into());
    all.working.insert(Work::Plugin("github".into()), "Downloading github 0.2.0…".into());
    let mut panel = Panel { page: Page::Available, ..Panel::default() };
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing);
    assert_eq!((panel.sheet.is_none(), panel.said.as_deref()), (true, Some("Not now: Downloading weather 0.1.0…")));
    let mut installed = Panel::default();
    for letter in ["u", "x", "r"] {
        assert_eq!(press(&mut installed, letter, &all), Ask::Nothing, "{letter} while downloading");
        assert_eq!(
            (installed.sheet.is_none(), installed.said.as_deref()),
            (true, Some("Not now: Downloading github 0.2.0…"))
        );
    }
    assert_eq!(press(&mut installed, "t", &all), Ask::Pin("github".into()), "what it does not undo");
    all.working.clear();
    all.held.push(Held { name: "github".into(), from: Some("0.1.0".into()), asked: asked("github", "0.2.0") });
    assert_eq!(all.plugin_busy("github").as_deref(), Some("github waits for your answer"));
    assert_eq!(all.plugin_busy("feishu"), None);
}

#[test]
fn installs_held_are_asked_one_at_a_time_after_the_page_s_own_question_and_kept_when_it_goes() {
    let mut all = snapshot();
    all.held = vec![
        Held { name: "weather".into(), from: None, asked: asked("weather", "0.1.0") },
        Held { name: "github".into(), from: Some("0.1.0".into()), asked: asked("github", "0.2.0") },
    ];
    let mut panel = Panel::default();
    assert!(matches!(panel.question(&all), Some(Sheet::Held(held)) if held.name == "weather"), "the first held first");
    assert_eq!(press(&mut panel, "t", &all), Ask::Nothing, "while asked, other keys do nothing");
    assert_eq!(press(&mut panel, "y", &all), Ask::TakeHeld("weather".into()));
    all.held.remove(0);
    assert!(matches!(panel.question(&all), Some(Sheet::Held(held)) if held.name == "github"));
    panel.sheet = Some(Sheet::Remove { name: "feishu".into() });
    assert_eq!(panel.question(&all), Some(Sheet::Remove { name: "feishu".into() }), "its own question first");
    panel.key(&stroke("escape"), None, &all);
    panel.opened();
    assert!(matches!(panel.question(&all), Some(Sheet::Held(_))), "shown again: still asked");
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::ForgetHeld("github".into()));
    assert_eq!(panel.said.as_deref(), Some("github: stays at 0.1.0; what was downloaded goes"));
    all.held.clear();
    assert_eq!(panel.question(&all), None);
}

#[test]
fn shown_again_it_starts_from_the_top_and_the_card_of_keys_goes_with_any_key() {
    let all = snapshot();
    let mut panel = Panel {
        page: Page::Sources,
        mode: Mode::Insert,
        query: "x".into(),
        cursor: 1,
        said: Some("old".into()),
        ..Panel::default()
    };
    panel.opened();
    assert_eq!(
        (panel.page, panel.mode, panel.query.as_str(), panel.cursor, panel.said.is_none()),
        (Page::Installed, Mode::Normal, "", 0, true)
    );
    press(&mut panel, "?", &all);
    assert_eq!(panel.help, Help::Shown);
    assert_eq!(press(&mut panel, "q", &all), Ask::Nothing, "the key puts the card away, and does nothing else");
    assert_eq!(panel.help, Help::Hidden);
    // A row gone since the cursor was put there: the cursor is on the last.
    panel.cursor = 9;
    assert_eq!(panel.at(&all), 2);
    assert_eq!(panel.chosen(&all).map(|one| one.name.as_str()), Some("feishu"));
}

#[test]
fn lines_written_change_only_the_lines_of_the_plugins_named() {
    let mut all = snapshot();
    all.installed[1].log = vec!["old".into()];
    all.installed[2].log = vec!["kept".into()];
    let before = all.clone();
    all.use_logs(vec![("feishu".into(), vec!["old".into(), "new".into()]), ("gone".into(), vec!["x".into()])]);
    assert_eq!(all.installed[1].log, ["old", "new"]);
    assert_eq!(all.installed[2].log, ["kept"], "not named: as it was");
    all.installed[1].log = before.installed[1].log.clone();
    assert_eq!(all.installed, before.installed, "nothing else changed, and a plugin gone added nothing");
}

#[test]
fn a_key_is_written_as_the_settings_write_keys_and_marked_by_where_it_came_from() {
    assert_eq!(stroke("ctrl-alt-shift-f").chord, "ctrl-alt-shift-f");
    assert_eq!(stroke("cmd-k").chord, "cmd-k");
    assert!(stroke("shift-a").plain && !stroke("alt-a").plain);
    let shared = vec![
        ViewKey {
            plugin: "a".into(),
            view: "chats".into(),
            key: "ctrl-alt-f".into(),
            from: KeyFrom::Plugin,
            taken_by: None,
        },
        ViewKey {
            plugin: "a".into(),
            view: "chats".into(),
            key: "f9".into(),
            from: KeyFrom::Plugin,
            taken_by: Some("plugins.b".into()),
        },
        ViewKey {
            plugin: "a".into(),
            view: "agenda".into(),
            key: "f8".into(),
            from: KeyFrom::Settings,
            taken_by: None,
        },
    ];
    let marks: Vec<Mark> = KeyMark::of(&shared, "a", "chats").into_iter().map(|one| one.mark).collect();
    assert_eq!(marks, [Mark::Plugin, Mark::Taken("plugins.b".into())]);
    assert_eq!(KeyMark::of(&shared, "a", "agenda")[0].mark, Mark::Changed);
    assert_eq!(KeyMark::of(&shared, "b", "chats"), []);
}

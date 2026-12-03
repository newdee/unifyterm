use super::*;

fn stroke(key: &str) -> Stroke {
    Stroke::of(&gpui::Keystroke::parse(key).expect("a key"))
}

fn typing(panel: &mut Panel, text: &str, snapshot: &Snapshot) {
    for letter in text.chars() {
        let key = letter.to_string();
        panel.key(&stroke(&key), Some(&key), snapshot);
    }
}

fn place(name: &str, view: &str, unread: u32) -> Place {
    Place {
        target: Target::Plugin { name: name.to_owned(), view: Some(view.to_owned()) },
        icon: name[..1].to_uppercase(),
        accent: None,
        title: name.to_owned(),
        view_title: view.to_owned(),
        keys: Vec::new(),
        health: Health::Up,
        unread,
    }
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
        background: true,
        pinned: false,
        views: views.iter().map(|view| ((*view).to_owned(), (*view).to_owned(), Vec::new())).collect(),
        health: Health::Up,
    }
}

fn offer(name: &str, version: &str, installed: Option<&str>) -> Offer {
    let offered: Offered =
        serde_json::from_value(serde_json::json!({"name": name, "title": name, "version": version})).expect("an offer");
    Offer { source: unifyterm_plugin::source::DEFAULT.to_owned(), offered, installed: installed.map(str::to_owned) }
}

fn snapshot() -> Snapshot {
    Snapshot {
        places: vec![
            Place {
                target: Target::Mail,
                icon: "✉".into(),
                accent: None,
                title: "Mail".into(),
                view_title: String::new(),
                keys: vec![KeyMark { key: "ctrl-shift-m".into(), mark: Mark::Window }],
                health: Health::Up,
                unread: 0,
            },
            place("feishu", "chats", 5),
            place("feishu", "agenda", 0),
            place("github", "inbox", 2),
        ],
        installed: vec![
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
fn the_open_page_puts_unread_first_then_what_was_opened_last_and_finds_by_letters() {
    let all = snapshot();
    let mut panel = Panel::default();
    let order = |panel: &Panel| -> Vec<String> {
        panel.places(&all.places).iter().map(|place| format!("{}/{}", place.title, place.view_title)).collect()
    };
    assert_eq!(order(&panel), ["feishu/chats", "github/inbox", "Mail/", "feishu/agenda"]);
    panel.remember(Target::Plugin { name: "feishu".into(), view: Some("agenda".into()) });
    assert_eq!(order(&panel), ["feishu/chats", "github/inbox", "feishu/agenda", "Mail/"], "opened last: next");
    typing(&mut panel, "fs", &all);
    assert_eq!(order(&panel), ["feishu/chats", "feishu/agenda"]);
    assert_eq!(
        panel.key(&stroke("enter"), None, &all),
        Ask::Open(Target::Plugin { name: "feishu".into(), view: Some("chats".into()) })
    );
    panel.key(&stroke("backspace"), None, &all);
    panel.key(&stroke("backspace"), None, &all);
    assert!(panel.query.is_empty());
    assert_eq!(
        panel.key(&stroke("4"), Some("4"), &all),
        Ask::Open(Target::Mail),
        "1–9 with nothing typed: the fourth row"
    );
    typing(&mut panel, "m", &all);
    assert_eq!(panel.key(&stroke("1"), Some("1"), &all), Ask::Nothing, "with something typed, a digit is typed");
    assert_eq!(panel.query, "m1");
}

#[test]
fn up_and_down_go_round_and_tab_goes_through_the_pages() {
    let all = snapshot();
    let mut panel = Panel::default();
    panel.key(&stroke("up"), None, &all);
    assert_eq!(panel.cursor, 3, "above the first: the last");
    panel.key(&stroke("down"), None, &all);
    assert_eq!(panel.cursor, 0);
    let unread = Snapshot { catalog: Catalog::NotRead, ..all.clone() };
    assert_eq!(panel.key(&stroke("tab"), None, &unread), Ask::Nothing);
    assert_eq!(panel.page, Page::Installed);
    assert_eq!(panel.key(&stroke("tab"), None, &unread), Ask::ReadCatalog, "the install page reads the sources once");
    let back = stroke("shift-tab");
    panel.key(&back, None, &all);
    assert_eq!(panel.page, Page::Installed);
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Close);
    let empty = Snapshot::default();
    let mut nothing = Panel::default();
    nothing.key(&stroke("down"), None, &empty);
    assert_eq!((nothing.cursor, nothing.key(&stroke("enter"), None, &empty)), (0, Ask::Nothing), "no rows: no harm");
}

#[test]
fn the_installed_page_does_what_its_letters_say_and_asks_before_removing() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Installed, ..Panel::default() };
    assert_eq!(panel.key(&stroke("t"), Some("t"), &all), Ask::Pin("feishu".into()));
    assert_eq!(panel.key(&stroke("b"), Some("b"), &all), Ask::Background("feishu".into()));
    assert_eq!(panel.key(&stroke("c"), Some("c"), &all), Ask::Check("feishu".into()));
    assert_eq!(panel.key(&stroke("u"), Some("u"), &all), Ask::Nothing, "no later version");
    assert!(panel.said.as_deref().is_some_and(|said| said.contains("no later version")));
    panel.key(&stroke("down"), None, &all);
    assert_eq!(panel.key(&stroke("u"), Some("u"), &all), Ask::Nothing, "asked first");
    assert!(matches!(&panel.sheet, Some(Sheet::Update { name, from, asked })
        if name == "github" && from == "0.1.0" && asked.version == "0.2.0"));
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing);
    assert_eq!(panel.key(&stroke("x"), Some("x"), &all), Ask::Nothing);
    assert_eq!(panel.sheet, Some(Sheet::Remove { name: "github".into() }));
    assert_eq!(panel.key(&stroke("t"), Some("t"), &all), Ask::Nothing, "while asked, other keys do nothing");
    assert_eq!(panel.key(&stroke("n"), Some("n"), &all), Ask::Nothing);
    assert!(panel.sheet.is_none() && panel.said.as_deref() == Some("nothing changed"));
    panel.key(&stroke("x"), Some("x"), &all);
    assert_eq!(panel.key(&stroke("y"), Some("y"), &all), Ask::Remove("github".into()));
    let ctrl_t = stroke("ctrl-t");
    assert_eq!(panel.key(&ctrl_t, None, &all), Ask::Nothing, "with Ctrl it is not the letter");
    assert_eq!(
        panel.key(&stroke("enter"), None, &all),
        Ask::Open(Target::Plugin { name: "github".into(), view: None })
    );
}

#[test]
fn a_view_s_key_is_chosen_after_its_view_and_backspace_takes_it_away() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Installed, ..Panel::default() };
    panel.key(&stroke("k"), Some("k"), &all);
    assert_eq!(panel.choosing, Some(Choosing::View { name: "feishu".into() }), "two views: which one first");
    panel.key(&stroke("2"), Some("2"), &all);
    assert_eq!(panel.choosing, Some(Choosing::Key { name: "feishu".into(), view: "agenda".into() }));
    assert_eq!(panel.key(&stroke("q"), Some("q"), &all), Ask::Nothing, "a letter alone is no key");
    let chord = stroke("ctrl-alt-r");
    assert_eq!(
        panel.key(&chord, None, &all),
        Ask::SetKeys { name: "feishu".into(), view: "agenda".into(), keys: Some(vec!["ctrl-alt-r".into()]) }
    );
    assert!(panel.choosing.is_none());
    panel.key(&stroke("down"), None, &all);
    panel.key(&stroke("k"), Some("k"), &all);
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
    panel.key(&stroke("k"), Some("k"), &all);
    assert_eq!(
        panel.key(&stroke("backspace"), None, &all),
        Ask::SetKeys { name: "github".into(), view: "inbox".into(), keys: Some(Vec::new()) }
    );
    panel.key(&stroke("k"), Some("k"), &all);
    panel.key(&stroke("escape"), None, &all);
    assert!(panel.choosing.is_none() && panel.said.as_deref() == Some("no key changed"));
}

#[test]
fn the_install_page_lists_the_sources_then_what_is_not_installed_first() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Install, ..Panel::default() };
    let Catalog::Read { offers, .. } = &all.catalog else { unreachable!("read") };
    let names: Vec<&str> = offered(offers, "").iter().map(|offer| offer.offered.name.as_str()).collect();
    assert_eq!(names, ["weather", "feishu"]);
    assert_eq!(panel.install_rows(&all), 4, "two sources, two offers");
    assert_eq!(panel.key(&stroke("x"), Some("x"), &all), Ask::Nothing);
    assert_eq!(panel.said.as_deref(), Some("the default source stays"));
    panel.key(&stroke("down"), None, &all);
    panel.key(&stroke("x"), Some("x"), &all);
    assert_eq!(panel.key(&stroke("y"), Some("y"), &all), Ask::RemoveSource("https://example.com/p.json".into()));
    panel.key(&stroke("down"), None, &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing, "asked first");
    assert!(
        matches!(&panel.sheet, Some(Sheet::Install { offer: asked_for, .. }) if asked_for.offered.name == "weather")
    );
    panel.key(&stroke("escape"), None, &all);
    panel.key(&stroke("down"), None, &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing, "installed: said, not installed again");
    assert_eq!(panel.said.as_deref(), Some("feishu 0.2.1 is installed"));
    // Typed: looked for among the offers.
    typing(&mut panel, "wea", &all);
    assert_eq!((panel.query.as_str(), panel.cursor, panel.install_rows(&all)), ("wea", 2, 3));
    // A source's address.
    let alt_a = stroke("alt-a");
    panel.key(&alt_a, None, &all);
    for letter in "me/p".chars() {
        let key = letter.to_string();
        panel.key(&stroke(&key), Some(&key), &all);
    }
    panel.key(&stroke("backspace"), None, &all);
    assert_eq!(panel.sheet, Some(Sheet::AddSource { text: "me/".into() }));
    panel.key(&stroke("p"), Some("p"), &all);
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::AddSource("me/p".into()));
    panel.key(&alt_a, None, &all);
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
fn an_install_or_an_update_is_asked_before_anything_is_downloaded_and_begun_only_on_yes() {
    let all = snapshot();
    let mut panel = Panel { page: Page::Install, cursor: 2, ..Panel::default() };
    panel.key(&stroke("enter"), None, &all);
    let Some(Sheet::Install { asked, .. }) = panel.sheet.clone() else { panic!("asked: {:?}", panel.sheet) };
    let labels: Vec<&str> = asked.facts.iter().map(|fact| fact.label).collect();
    assert_eq!(labels, ["Built", "From", "After yes"], "what the source says; no build for this system: heeded");
    assert!(asked.facts[0].heeded() && !asked.facts[1].heeded());
    assert_eq!((asked.title.as_str(), asked.version.as_str(), asked.icon.as_str()), ("weather", "0.1.0", "W"));
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::Nothing, "not taken: nothing was downloaded");
    assert_eq!(panel.said.as_deref(), Some("nothing changed"));
    panel.key(&stroke("enter"), None, &all);
    assert_eq!(panel.key(&stroke("y"), Some("y"), &all), Ask::Install(offer("weather", "0.1.0", None)));
    assert!(panel.sheet.is_none());
    let mut installed = Panel { page: Page::Installed, cursor: 1, ..Panel::default() };
    installed.key(&stroke("u"), Some("u"), &all);
    assert_eq!(
        installed.key(&stroke("y"), Some("y"), &all),
        Ask::Update { name: "github".into(), version: "0.2.0".into() },
        "the version said yes to goes with it"
    );
    let mut fresh = Panel { page: Page::Install, query: "x".into(), said: Some("old".into()), ..Panel::default() };
    fresh.opened();
    assert_eq!(
        (fresh.page, fresh.query.as_str(), fresh.said.is_none()),
        (Page::Open, "", true),
        "opened again: from the start"
    );
}

#[test]
fn a_plugin_being_downloaded_or_held_is_not_asked_for_again_and_others_are() {
    let mut all = snapshot();
    all.working.insert(Work::Plugin("weather".into()), "Downloading weather 0.1.0…".into());
    all.working.insert(Work::Plugin("github".into()), "Downloading github 0.2.0…".into());
    all.working.insert(Work::Sources, "Reading the sources…".into());
    let mut panel = Panel { page: Page::Install, cursor: 2, ..Panel::default() };
    assert_eq!(panel.key(&stroke("enter"), None, &all), Ask::Nothing);
    assert_eq!((panel.sheet.is_none(), panel.said.as_deref()), (true, Some("Not now: Downloading weather 0.1.0…")));
    let mut installed = Panel { page: Page::Installed, cursor: 1, ..Panel::default() };
    for letter in ["u", "x", "c"] {
        assert_eq!(installed.key(&stroke(letter), Some(letter), &all), Ask::Nothing, "{letter} while downloading");
        assert_eq!(
            (installed.sheet.is_none(), installed.said.as_deref()),
            (true, Some("Not now: Downloading github 0.2.0…"))
        );
    }
    assert_eq!(installed.key(&stroke("t"), Some("t"), &all), Ask::Pin("github".into()), "what it does not undo");
    installed.cursor = 0;
    assert_eq!(installed.key(&stroke("c"), Some("c"), &all), Ask::Check("feishu".into()), "another plugin: as before");
    all.working.clear();
    all.held.push(Held { name: "github".into(), from: Some("0.1.0".into()), asked: asked("github", "0.2.0") });
    assert_eq!(all.plugin_busy("github").as_deref(), Some("github waits for your answer"));
    assert_eq!(all.plugin_busy("feishu"), None);
}

#[test]
fn installs_held_are_asked_one_at_a_time_after_the_panel_s_own_question_and_kept_when_it_closes() {
    let mut all = snapshot();
    all.held = vec![
        Held { name: "weather".into(), from: None, asked: asked("weather", "0.1.0") },
        Held { name: "github".into(), from: Some("0.1.0".into()), asked: asked("github", "0.2.0") },
    ];
    let mut panel = Panel { page: Page::Installed, ..Panel::default() };
    assert!(matches!(panel.question(&all), Some(Sheet::Held(held)) if held.name == "weather"), "the first held first");
    assert_eq!(panel.key(&stroke("t"), Some("t"), &all), Ask::Nothing, "while asked, other keys do nothing");
    assert_eq!(panel.key(&stroke("y"), Some("y"), &all), Ask::TakeHeld("weather".into()));
    // The window took it out: the next is asked.
    all.held.remove(0);
    assert!(matches!(panel.question(&all), Some(Sheet::Held(held)) if held.name == "github"));
    panel.sheet = Some(Sheet::Remove { name: "feishu".into() });
    assert_eq!(panel.question(&all), Some(Sheet::Remove { name: "feishu".into() }), "its own question first");
    panel.key(&stroke("escape"), None, &all);
    panel.opened();
    assert!(matches!(panel.question(&all), Some(Sheet::Held(_))), "opened again: still asked");
    assert_eq!(panel.key(&stroke("escape"), None, &all), Ask::ForgetHeld("github".into()));
    assert_eq!(panel.said.as_deref(), Some("github: stays at 0.1.0; what was downloaded goes"));
    all.held.clear();
    assert_eq!(panel.question(&all), None);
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
    assert!(KeyMark::of(&shared, "b", "chats").is_empty());
}

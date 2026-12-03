//! What the plugins' panel holds and does, apart from how it is drawn (`docs/plan-plugins.md`,
//! the plugins' panel): three pages, a search, a cursor, a question asked before anything is
//! changed, and a key being chosen. The window gives it what there is ([`Snapshot`]) each time; a
//! key pressed gives back what the window is to do ([`Ask`]).

use std::collections::BTreeMap;

use unifyterm_config::{Agents, KeyFrom, ViewKey};
use unifyterm_plugin::source::Offered;
use unifyterm_plugin::types::Color;

/// The panel's pages, in the order Tab goes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Page {
    #[default]
    Open,
    Installed,
    Install,
}

impl Page {
    fn next(self) -> Self {
        match self {
            Self::Open => Self::Installed,
            Self::Installed => Self::Install,
            Self::Install => Self::Open,
        }
    }

    fn before(self) -> Self {
        self.next().next()
    }
}

/// How a plugin is, as the panel says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Health {
    Up,
    /// Another UnifyTerm window runs it.
    Elsewhere,
    /// Not started: it starts when it is opened.
    NotStarted,
    Starting,
    /// Not running, and why.
    Down(String),
}

/// How a key is marked beside its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The plugin's own, given.
    Plugin,
    /// Written in the settings.
    Changed,
    /// Not given: who has it.
    Taken(String),
    /// The window's own (the mail's key).
    Window,
}

/// A key beside a view, and its mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyMark {
    pub(crate) key: String,
    pub(crate) mark: Mark,
}

impl KeyMark {
    /// The marks of `shared` for the view `view` of `plugin`.
    pub(crate) fn of(shared: &[ViewKey], plugin: &str, view: &str) -> Vec<Self> {
        shared
            .iter()
            .filter(|one| one.plugin == plugin && one.view == view)
            .map(|one| Self {
                key: one.key.clone(),
                mark: match (&one.taken_by, one.from) {
                    (Some(owner), _) => Mark::Taken(owner.clone()),
                    (None, KeyFrom::Settings) => Mark::Changed,
                    (None, KeyFrom::Plugin) => Mark::Plugin,
                },
            })
            .collect()
    }
}

/// What a row of the open page opens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    Mail,
    /// A plugin, at one of its views (none: the first, for one not greeted yet).
    Plugin {
        name: String,
        view: Option<String>,
    },
}

/// A row of the open page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) target: Target,
    pub(crate) icon: String,
    pub(crate) accent: Option<Color>,
    pub(crate) title: String,
    /// The view's title; empty for a plugin with one view.
    pub(crate) view_title: String,
    pub(crate) keys: Vec<KeyMark>,
    pub(crate) health: Health,
    pub(crate) unread: u32,
}

/// Where a plugin came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Installed from this source.
    Source(String),
    /// A program the person named.
    Program(String),
}

/// A row of the installed page: a plugin of the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) name: String,
    pub(crate) icon: String,
    pub(crate) accent: Option<Color>,
    pub(crate) title: String,
    /// Its version, once it has said hello.
    pub(crate) version: Option<String>,
    pub(crate) origin: Origin,
    /// A later version its source offers.
    pub(crate) latest: Option<String>,
    pub(crate) agents: Agents,
    pub(crate) background: bool,
    pub(crate) pinned: bool,
    /// Its views (once it has said hello): id, title, keys.
    pub(crate) views: Vec<(String, String, Vec<KeyMark>)>,
    pub(crate) health: Health,
}

/// A plugin a source offers, and the version installed of it, if one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) source: String,
    pub(crate) offered: Offered,
    pub(crate) installed: Option<String>,
}

/// What the sources offer, as far as they have been read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum Catalog {
    #[default]
    NotRead,
    Reading,
    Read {
        offers: Vec<Offer>,
        /// A source that could not be read, and why.
        unread: Vec<(String, String)>,
    },
}

/// What is being done in the background, each apart from the others: one at a time of each.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Work {
    /// The sources read, the person having asked.
    Sources,
    /// A source being added: read first.
    Source(String),
    /// A plugin being downloaded, greeted, checked or installed.
    Plugin(String),
}

/// An install or update downloaded whose program is not what was said yes to (it gives another
/// version, it gave things that were left out): held, not let in, until the person looks at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) name: String,
    /// The version installed before: an update. None: an install.
    pub(crate) from: Option<String>,
    pub(crate) asked: Asked,
}

/// What there is, as the window gives it to the panel.
#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot {
    pub(crate) places: Vec<Place>,
    pub(crate) installed: Vec<Installed>,
    pub(crate) sources: Vec<String>,
    pub(crate) catalog: Catalog,
    /// What is being done in the background, and what the panel says of it.
    pub(crate) working: BTreeMap<Work, String>,
    /// The installs and updates held, the first held first: each asked in turn.
    pub(crate) held: Vec<Held>,
    /// Each plugin whose last install or update failed, and why: said on its row (the panel's foot
    /// says one thing, and another job ending says over it), till it is tried again.
    pub(crate) failed: BTreeMap<String, String>,
}

/// What is said when the plugin is asked for again while it is `busy`.
pub(crate) fn not_now(busy: &str) -> String {
    format!("Not now: {busy}")
}

/// Why nothing more is done to the plugin `name` now: it is being worked on (`working`), or it is
/// held (`held`). The window and the panel both ask this.
pub(crate) fn plugin_busy<'a>(
    working: &BTreeMap<Work, String>,
    mut held: impl Iterator<Item = &'a Held>,
    name: &str,
) -> Option<String> {
    working
        .get(&Work::Plugin(name.to_owned()))
        .cloned()
        .or_else(|| held.any(|held| held.name == name).then(|| format!("{name} waits for your answer")))
}

impl Snapshot {
    /// Why nothing more is done to the plugin `name` now ([`plugin_busy`]).
    pub(crate) fn plugin_busy(&self, name: &str) -> Option<String> {
        plugin_busy(&self.working, self.held.iter(), name)
    }
}

/// What a plugin that said hello asks for: what the question before it is let in shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    pub(crate) name: String,
    pub(crate) title: String,
    /// The version its source offers (the one it is installed as).
    pub(crate) version: String,
    /// What its source says it is.
    pub(crate) about: String,
    pub(crate) icon: String,
    pub(crate) accent: Option<unifyterm_plugin::types::Color>,
    pub(crate) facts: Vec<Fact>,
}

/// A line of the question: what it is about (Views, Needs, From), and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fact {
    pub(crate) label: &'static str,
    pub(crate) value: String,
    pub(crate) tone: FactTone,
}

/// Whether a fact is to be heeded (the source and the program disagree, things were left out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FactTone {
    Plain,
    Heed,
}

impl Fact {
    pub(crate) fn plain(label: &'static str, value: String) -> Self {
        Self { label, value, tone: FactTone::Plain }
    }

    pub(crate) fn heed(label: &'static str, value: String) -> Self {
        Self { label, value, tone: FactTone::Heed }
    }

    /// Whether this fact is to be heeded.
    pub(crate) fn heeded(&self) -> bool {
        self.tone == FactTone::Heed
    }
}

/// What is said of what happens after yes, before anything is downloaded.
const AFTER_YES: &str = "downloaded and checked in the background, then let in; asked again only if the program is not what its source says";

/// What its source says of a plugin, and where it is said.
fn source_facts(offered: Option<&Offered>, source: &str) -> Vec<Fact> {
    let mut facts = Vec::new();
    if let Some(offered) = offered.filter(|offered| !offered.needs.is_empty()) {
        facts.push(Fact::plain("Needs", format!("{}, on the PATH", offered.needs.join(", "))));
    }
    facts.push(Fact::plain("From", source.to_owned()));
    if let Some(offered) = offered.filter(|offered| !offered.homepage.is_empty()) {
        facts.push(Fact::plain("Homepage", offered.homepage.clone()));
    }
    facts.push(Fact::plain("After yes", AFTER_YES.to_owned()));
    facts
}

impl Asked {
    /// What the question before an install shows: what the source says (nothing is downloaded
    /// before yes).
    pub(crate) fn of_offer(offer: &Offer) -> Self {
        let offered = &offer.offered;
        let mut facts = Vec::new();
        if !offered.builds.contains_key(&unifyterm_plugin::source::platform()) {
            facts.push(Fact::heed("Built", "not for this system: the download will fail".to_owned()));
        }
        facts.extend(source_facts(Some(offered), &offer.source));
        Self {
            name: offered.name.clone(),
            title: offered.title.clone(),
            version: offered.version.clone(),
            about: offered.description.clone(),
            icon: offered.title.chars().next().map(|first| first.to_uppercase().to_string()).unwrap_or_default(),
            accent: None,
            facts,
        }
    }

    /// What the question before an update to `latest` shows: the plugin as installed, and what
    /// its source says of it, when the sources were read.
    fn of_update(one: &Installed, latest: &str, catalog: &Catalog) -> Self {
        let source = match &one.origin {
            Origin::Source(source) | Origin::Program(source) => source.as_str(),
        };
        let offered = match catalog {
            Catalog::Read { offers, .. } => offers
                .iter()
                .find(|offer| offer.offered.name == one.name && offer.source == source)
                .map(|offer| &offer.offered),
            Catalog::NotRead | Catalog::Reading => None,
        };
        Self {
            name: one.name.clone(),
            title: one.title.clone(),
            version: latest.to_owned(),
            about: offered.map(|offered| offered.description.clone()).unwrap_or_default(),
            icon: one.icon.clone(),
            accent: one.accent,
            facts: source_facts(offered, source),
        }
    }
}

/// A question asked before something is changed, or a source's address being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sheet {
    Install {
        offer: Offer,
        asked: Asked,
    },
    Update {
        name: String,
        from: String,
        asked: Asked,
    },
    /// An install or update held (the window keeps them; the panel asks the first).
    Held(Held),
    Remove {
        name: String,
    },
    AddSource {
        text: String,
    },
    RemoveSource {
        source: String,
    },
}

/// A key being chosen for a view of a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choosing {
    /// Which view (the plugin has more than one).
    View { name: String },
    /// The key of this view.
    Key { name: String, view: String },
}

/// A key pressed, as the panel reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stroke {
    /// GPUI's name of the key: `a`, `enter`, `escape`, `tab`, `up`, `f9`.
    pub(crate) key: String,
    /// The key as the settings write keys, with what was held (`ctrl-alt-f`).
    pub(crate) chord: String,
    pub(crate) shift: bool,
    pub(crate) alt: bool,
    /// Neither Ctrl, nor Alt, nor Cmd held (Shift may be).
    pub(crate) plain: bool,
}

impl Stroke {
    pub(crate) fn of(keys: &gpui::Keystroke) -> Self {
        let held = &keys.modifiers;
        let mut parts: Vec<&str> = Vec::new();
        for (on, name) in [(held.control, "ctrl"), (held.alt, "alt"), (held.platform, "cmd"), (held.shift, "shift")] {
            if on {
                parts.push(name);
            }
        }
        parts.push(&keys.key);
        Self {
            key: keys.key.clone(),
            chord: parts.join("-"),
            shift: held.shift,
            alt: held.alt,
            plain: !(held.control || held.alt || held.platform),
        }
    }

    fn plain(&self) -> bool {
        self.plain
    }
}

/// What the window is to do for a key pressed in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Nothing,
    Close,
    Open(Target),
    Pin(String),
    Background(String),
    Check(String),
    /// Download the later version (the one said yes to), greet it and let it in.
    Update {
        name: String,
        version: String,
    },
    Remove(String),
    SetKeys {
        name: String,
        view: String,
        keys: Option<Vec<String>>,
    },
    /// Download it, greet it and let it in.
    Install(Offer),
    /// The install or update held for this plugin: let in after all.
    TakeHeld(String),
    /// The install or update held for this plugin: not let in; what was downloaded for it goes.
    ForgetHeld(String),
    AddSource(String),
    RemoveSource(String),
    /// Read the sources again.
    ReadCatalog,
}

/// The panel's own state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Panel {
    pub(crate) page: Page,
    pub(crate) query: String,
    pub(crate) cursor: usize,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) choosing: Option<Choosing>,
    /// The last thing said ("feishu said hello in 31 ms").
    pub(crate) said: Option<String>,
    /// What was opened, the last first: it comes first again.
    recent: Vec<Target>,
}

/// Whether the letters of `query` come in `text` in that order, case aside (`fs` in `feishu`).
pub(crate) fn matches(query: &str, text: &str) -> bool {
    let mut letters = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .all(|wanted| letters.by_ref().any(|letter| letter == wanted))
}

/// Which of `offers` a search shows, the ones not installed first.
pub(crate) fn offered<'a>(offers: &'a [Offer], query: &str) -> Vec<&'a Offer> {
    let mut shown: Vec<&Offer> = offers
        .iter()
        .filter(|offer| {
            let text = format!("{} {} {}", offer.offered.name, offer.offered.title, offer.offered.description);
            matches(query, &text)
        })
        .collect();
    shown.sort_by_key(|offer| offer.installed.is_some());
    shown
}

impl Panel {
    /// Opened (again): on the first page, nothing typed, nothing asked.
    pub(crate) fn opened(&mut self) {
        (self.page, self.cursor, self.sheet, self.choosing, self.said) = (Page::Open, 0, None, None, None);
        self.query.clear();
    }

    /// The open page's rows as shown: those the search keeps; those with unread first, then those
    /// opened last, then as the window gave them (the settings' order).
    pub(crate) fn places<'a>(&self, all: &'a [Place]) -> Vec<&'a Place> {
        let mut shown: Vec<&Place> = all
            .iter()
            .filter(|place| {
                matches(&self.query, &format!("{} {} {}", target_name(&place.target), place.title, place.view_title))
            })
            .collect();
        let recent =
            |place: &Place| self.recent.iter().position(|target| *target == place.target).unwrap_or(usize::MAX);
        shown.sort_by_key(|place| (place.unread == 0, recent(place)));
        shown
    }

    /// The rows of the install page: the sources, then the offers the search keeps.
    pub(crate) fn install_rows(&self, snapshot: &Snapshot) -> usize {
        let offers = match &snapshot.catalog {
            Catalog::Read { offers, .. } => offered(offers, &self.query).len(),
            Catalog::NotRead | Catalog::Reading => 0,
        };
        snapshot.sources.len() + offers
    }

    fn rows(&self, snapshot: &Snapshot) -> usize {
        match self.page {
            Page::Open => self.places(&snapshot.places).len(),
            Page::Installed => snapshot.installed.len(),
            Page::Install => self.install_rows(snapshot),
        }
    }

    /// `target` was opened: it comes first next time.
    pub(crate) fn remember(&mut self, target: Target) {
        self.recent.retain(|known| *known != target);
        self.recent.insert(0, target);
    }

    /// The question shown: the panel's own, else the first install or update held.
    pub(crate) fn question(&self, snapshot: &Snapshot) -> Option<Sheet> {
        self.sheet.clone().or_else(|| snapshot.held.first().cloned().map(Sheet::Held))
    }

    /// A key pressed in the panel.
    pub(crate) fn key(&mut self, stroke: &Stroke, typed: Option<&str>, snapshot: &Snapshot) -> Ask {
        if let Some(sheet) = self.question(snapshot) {
            return self.answer(sheet, stroke, typed);
        }
        if let Some(choosing) = self.choosing.clone() {
            return self.choose(choosing, stroke, snapshot);
        }
        let rows = self.rows(snapshot);
        match stroke.key.as_str() {
            "escape" => return Ask::Close,
            "tab" => {
                self.page = if stroke.shift { self.page.before() } else { self.page.next() };
                (self.cursor, self.said) = (0, None);
                self.query.clear();
                return if self.page == Page::Install && snapshot.catalog == Catalog::NotRead {
                    Ask::ReadCatalog
                } else {
                    Ask::Nothing
                };
            }
            "down" => {
                self.cursor = if rows == 0 { 0 } else { (self.cursor + 1) % rows };
                return Ask::Nothing;
            }
            "up" => {
                self.cursor = if rows == 0 { 0 } else { (self.cursor + rows - 1) % rows };
                return Ask::Nothing;
            }
            _ => {}
        }
        match self.page {
            Page::Open => self.on_open_page(stroke, typed, snapshot),
            Page::Installed => self.on_installed_page(stroke, snapshot),
            Page::Install => self.on_install_page(stroke, typed, snapshot),
        }
    }

    fn on_open_page(&mut self, stroke: &Stroke, typed: Option<&str>, snapshot: &Snapshot) -> Ask {
        let places = self.places(&snapshot.places);
        match stroke.key.as_str() {
            "enter" => places.get(self.cursor).map_or(Ask::Nothing, |place| Ask::Open(place.target.clone())),
            "backspace" => {
                self.query.pop();
                self.cursor = 0;
                Ask::Nothing
            }
            digit if self.query.is_empty() && stroke.plain() && digit.len() == 1 && ("1"..="9").contains(&digit) => {
                let at = digit.parse::<usize>().map_or(0, |number| number - 1);
                places.get(at).map_or(Ask::Nothing, |place| Ask::Open(place.target.clone()))
            }
            _ => {
                self.type_text(stroke, typed);
                Ask::Nothing
            }
        }
    }

    fn on_installed_page(&mut self, stroke: &Stroke, snapshot: &Snapshot) -> Ask {
        let Some(one) = snapshot.installed.get(self.cursor) else { return Ask::Nothing };
        if !stroke.plain() {
            return Ask::Nothing;
        }
        let name = one.name.clone();
        let busy = snapshot.plugin_busy(&name);
        match stroke.key.as_str() {
            "enter" => Ask::Open(Target::Plugin { name, view: None }),
            "t" => Ask::Pin(name),
            "b" => Ask::Background(name),
            // Not while it is downloaded or held: what is let in after would undo it.
            "c" | "u" | "x" if busy.is_some() => {
                self.said = busy.as_deref().map(not_now);
                Ask::Nothing
            }
            "c" => Ask::Check(name),
            "u" => {
                match &one.latest {
                    Some(latest) => {
                        let from = one.version.clone().unwrap_or_else(|| "?".to_owned());
                        let asked = Asked::of_update(one, latest, &snapshot.catalog);
                        self.sheet = Some(Sheet::Update { name, from, asked });
                    }
                    None => self.said = Some(format!("{}: no later version in its source", one.title)),
                }
                Ask::Nothing
            }
            "x" => {
                self.sheet = Some(Sheet::Remove { name });
                Ask::Nothing
            }
            "k" => {
                self.choosing = match one.views.as_slice() {
                    [] => {
                        self.said = Some(format!("{}: no view to give a key yet (it has not said hello)", one.title));
                        None
                    }
                    [(view, _, _)] => Some(Choosing::Key { name, view: view.clone() }),
                    _ => Some(Choosing::View { name }),
                };
                Ask::Nothing
            }
            _ => Ask::Nothing,
        }
    }

    fn on_install_page(&mut self, stroke: &Stroke, typed: Option<&str>, snapshot: &Snapshot) -> Ask {
        if stroke.alt && stroke.key == "a" {
            self.sheet = Some(Sheet::AddSource { text: String::new() });
            return Ask::Nothing;
        }
        let sources = snapshot.sources.len();
        match stroke.key.as_str() {
            "x" if stroke.plain() && self.cursor < sources && self.query.is_empty() => {
                let source = snapshot.sources[self.cursor].clone();
                if source == unifyterm_plugin::source::DEFAULT {
                    self.said = Some("the default source stays".to_owned());
                } else {
                    self.sheet = Some(Sheet::RemoveSource { source });
                }
                Ask::Nothing
            }
            "enter" if self.cursor >= sources => {
                let Catalog::Read { offers, .. } = &snapshot.catalog else { return Ask::Nothing };
                let Some(offer) = offered(offers, &self.query).get(self.cursor - sources).copied().cloned() else {
                    return Ask::Nothing;
                };
                match &offer.installed {
                    Some(version) if unifyterm_plugin::source::later(&offer.offered.version, version) => {
                        self.said = Some(format!(
                            "{} {version} is installed; {} is out: the installed page's u takes it",
                            offer.offered.title, offer.offered.version
                        ));
                        Ask::Nothing
                    }
                    Some(version) => {
                        self.said = Some(format!("{} {version} is installed", offer.offered.title));
                        Ask::Nothing
                    }
                    None => {
                        match snapshot.plugin_busy(&offer.offered.name) {
                            Some(busy) => self.said = Some(not_now(&busy)),
                            None => self.sheet = Some(Sheet::Install { asked: Asked::of_offer(&offer), offer }),
                        }
                        Ask::Nothing
                    }
                }
            }
            "enter" => Ask::Nothing,
            "backspace" => {
                self.query.pop();
                self.cursor = 0;
                Ask::Nothing
            }
            _ => {
                if stroke.plain() && typed.is_some() {
                    self.type_text(stroke, typed);
                    // What is typed is looked for among the offers: the cursor goes to the first.
                    self.cursor = sources;
                }
                Ask::Nothing
            }
        }
    }

    fn type_text(&mut self, stroke: &Stroke, typed: Option<&str>) {
        if let Some(text) = typed.filter(|_| stroke.plain()) {
            self.query.push_str(text);
            self.cursor = 0;
        }
    }

    fn answer(&mut self, sheet: Sheet, stroke: &Stroke, typed: Option<&str>) -> Ask {
        if let Sheet::AddSource { mut text } = sheet {
            return match stroke.key.as_str() {
                "escape" => {
                    self.sheet = None;
                    Ask::Nothing
                }
                "enter" if !text.trim().is_empty() => {
                    self.sheet = None;
                    Ask::AddSource(text.trim().to_owned())
                }
                "backspace" => {
                    text.pop();
                    self.sheet = Some(Sheet::AddSource { text });
                    Ask::Nothing
                }
                _ => {
                    if let Some(more) = typed.filter(|_| stroke.plain()) {
                        text.push_str(more);
                    }
                    self.sheet = Some(Sheet::AddSource { text });
                    Ask::Nothing
                }
            };
        }
        let yes = stroke.plain() && stroke.key == "y";
        let no = stroke.key == "escape" || (stroke.plain() && stroke.key == "n");
        if !(yes || no) {
            return Ask::Nothing;
        }
        self.sheet = None;
        if no {
            let Sheet::Held(held) = sheet else {
                self.said = Some("nothing changed".to_owned());
                return Ask::Nothing;
            };
            self.said = Some(match &held.from {
                Some(from) => format!("{}: stays at {from}; what was downloaded goes", held.asked.title),
                None => format!("{}: not installed; what was downloaded goes", held.asked.title),
            });
            return Ask::ForgetHeld(held.name);
        }
        match sheet {
            Sheet::Install { offer, .. } => Ask::Install(offer),
            Sheet::Update { name, asked, .. } => Ask::Update { name, version: asked.version },
            Sheet::Held(held) => Ask::TakeHeld(held.name),
            Sheet::Remove { name } => Ask::Remove(name),
            Sheet::RemoveSource { source } => Ask::RemoveSource(source),
            Sheet::AddSource { .. } => Ask::Nothing,
        }
    }

    fn choose(&mut self, choosing: Choosing, stroke: &Stroke, snapshot: &Snapshot) -> Ask {
        if stroke.key == "escape" {
            self.choosing = None;
            self.said = Some("no key changed".to_owned());
            return Ask::Nothing;
        }
        match choosing {
            Choosing::View { name } => {
                let views = snapshot.installed.iter().find(|one| one.name == name).map(|one| one.views.clone());
                let at = stroke
                    .key
                    .parse::<usize>()
                    .ok()
                    .filter(|_| stroke.plain())
                    .and_then(|number| number.checked_sub(1));
                if let Some((view, _, _)) = at.and_then(|at| views.unwrap_or_default().get(at).cloned()) {
                    self.choosing = Some(Choosing::Key { name, view });
                }
                Ask::Nothing
            }
            Choosing::Key { name, view } => {
                if stroke.plain() && stroke.key == "backspace" {
                    self.choosing = None;
                    return Ask::SetKeys { name, view, keys: Some(Vec::new()) };
                }
                // Only a key with Ctrl, Alt or Cmd, or a function key: a letter alone is typing.
                let function = stroke.key.strip_prefix('f').is_some_and(|number| number.parse::<u8>().is_ok());
                if stroke.plain() && !function {
                    return Ask::Nothing;
                }
                self.choosing = None;
                Ask::SetKeys { name, view, keys: Some(vec![stroke.chord.clone()]) }
            }
        }
    }
}

fn target_name(target: &Target) -> &str {
    match target {
        Target::Mail => "mail",
        Target::Plugin { name, .. } => name,
    }
}

#[cfg(test)]
mod tests;

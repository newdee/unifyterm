//! What the plugins' page holds and does, apart from how it is drawn (`docs/plan-plugins.md`,
//! the plugins' page): three pages (the plugins installed, those the sources offer, the sources),
//! a search typed in INSERT, a cursor, a question asked before anything is changed, and a key
//! being chosen. The window gives it what there is ([`Snapshot`]) each time; a key pressed gives
//! back what the window is to do ([`Ask`]).

use std::collections::BTreeMap;

use unifyterm_config::{Agents, KeyFrom, ViewKey};
use unifyterm_plugin::sent::Sent;
use unifyterm_plugin::source::Offered;
use unifyterm_plugin::types::Color;

pub(crate) use crate::inbox::keys::Mode;

/// The page's pages, in the order `]` goes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Page {
    #[default]
    Installed,
    Available,
    Sources,
}

impl Page {
    pub(crate) const ALL: [Self; 3] = [Self::Installed, Self::Available, Self::Sources];

    fn next(self) -> Self {
        match self {
            Self::Installed => Self::Available,
            Self::Available => Self::Sources,
            Self::Sources => Self::Installed,
        }
    }

    fn before(self) -> Self {
        self.next().next()
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Installed => "Installed",
            Self::Available => "Available",
            Self::Sources => "Sources",
        }
    }

    /// Whether the page shows what the sources offer: they are read when it is first shown.
    fn reads_the_sources(self) -> bool {
        self != Self::Installed
    }
}

/// How a plugin is, as the page says it.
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

/// What opening a row opens.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Target {
    Mail,
    /// A plugin, at one of its views (none: the first, for one not greeted yet).
    Plugin {
        name: String,
        view: Option<String>,
    },
}

/// Where a plugin came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Part of UnifyTerm: the mail.
    BuiltIn,
    /// Installed from this source.
    Source(String),
    /// A program the person named.
    Program(String),
}

/// How a view is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opened {
    /// From the page, or its key.
    Directly,
    /// Only from a row of another view (a run's timeline): not opened from the page.
    FromARow,
}

/// A view of an installed plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ViewRow {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) keys: Vec<KeyMark>,
    pub(crate) opened: Opened,
    pub(crate) unread: u32,
}

/// A tool a plugin gives agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolRow {
    pub(crate) title: String,
    pub(crate) sends: bool,
}

/// What agents sent through a plugin: how many in the last hour, and the last few.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Sends {
    pub(crate) in_the_hour: usize,
    /// The newest first.
    pub(crate) last: Vec<Sent>,
}

/// A row of the installed page: the mail, or a plugin of the settings.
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
    /// The most agents may send through it in an hour.
    pub(crate) agents_most: u32,
    pub(crate) background: bool,
    pub(crate) pinned: bool,
    /// Its views (once it has said hello).
    pub(crate) views: Vec<ViewRow>,
    pub(crate) health: Health,
    /// What it last said of itself.
    pub(crate) status: Option<String>,
    pub(crate) unread: u32,
    /// What its hello gave that was left out, and why.
    pub(crate) left_out: Vec<String>,
    /// What it said last on its error output, the oldest first.
    pub(crate) log: Vec<String>,
    pub(crate) tools: Vec<ToolRow>,
    pub(crate) sends: Sends,
    /// Its own settings (`[plugins.NAME.settings]`), a line each as the file writes them.
    pub(crate) settings: Vec<String>,
}

impl Installed {
    /// What opening it at `view` opens.
    pub(crate) fn target(&self, view: Option<String>) -> Target {
        match self.origin {
            Origin::BuiltIn => Target::Mail,
            Origin::Source(_) | Origin::Program(_) => Target::Plugin { name: self.name.clone(), view },
        }
    }

    /// The views opened from the page, in order: 1–9 open these.
    pub(crate) fn listed(&self) -> Vec<&ViewRow> {
        self.views.iter().filter(|view| view.opened == Opened::Directly).collect()
    }

    /// Whether a key of one of its views is someone else's.
    pub(crate) fn key_taken(&self) -> bool {
        self.views.iter().flat_map(|view| &view.keys).any(|key| matches!(key.mark, Mark::Taken(_)))
    }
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
    /// A plugin being downloaded, greeted, installed or started again.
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

/// What there is, as the window gives it to the page.
#[derive(Debug, Clone, Default)]
pub(crate) struct Snapshot {
    /// The mail first, when a mailbox is set; then the plugins, in the settings' order.
    pub(crate) installed: Vec<Installed>,
    pub(crate) sources: Vec<String>,
    pub(crate) catalog: Catalog,
    /// What is being done in the background, and what the page says of it.
    pub(crate) working: BTreeMap<Work, String>,
    /// The installs and updates held, the first held first: each asked in turn.
    pub(crate) held: Vec<Held>,
    /// Each plugin whose last install or update failed, and why: said on its row (the foot says
    /// one thing, and another job ending says over it), till it is tried again.
    pub(crate) failed: BTreeMap<String, String>,
}

/// What is said when the plugin is asked for again while it is `busy`.
pub(crate) fn not_now(busy: &str) -> String {
    format!("Not now: {busy}")
}

/// What is said when something is asked of the mail that only a plugin has.
pub(crate) const MAIL_IS_BUILT_IN: &str = "The mail is part of UnifyTerm: its settings are [mail] and keys.mail";

/// Why nothing more is done to the plugin `name` now: it is being worked on (`working`), or it is
/// held (`held`). The window and the page both ask this.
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

    /// The plugins' last lines now, by name: a plugin not named keeps its own; one named that is
    /// not here (removed since) is passed over.
    pub(crate) fn use_logs(&mut self, logs: Vec<(String, Vec<String>)>) {
        for (name, log) in logs {
            if let Some(one) = self.installed.iter_mut().find(|one| one.name == name) {
                one.log = log;
            }
        }
    }

    /// Whether `one` wants looking at: a later version is out, it does not run, things it gave
    /// were left out, a key of its is someone else's, or its last install or update failed.
    pub(crate) fn wants_care(&self, one: &Installed) -> bool {
        one.latest.is_some()
            || matches!(one.health, Health::Down(_))
            || !one.left_out.is_empty()
            || one.key_taken()
            || self.failed.contains_key(&one.name)
    }

    /// The plugins installed from a source that offers a later version: name, title, from, to.
    fn updates(&self) -> Vec<Update> {
        self.installed
            .iter()
            .filter(|one| self.plugin_busy(&one.name).is_none())
            .filter_map(|one| {
                Some(Update {
                    name: one.name.clone(),
                    title: one.title.clone(),
                    from: one.version.clone().unwrap_or_else(|| "?".to_owned()),
                    to: one.latest.clone()?,
                })
            })
            .collect()
    }
}

/// A plugin to update, in the question before all are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Update {
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) from: String,
    pub(crate) to: String,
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
            icon: initial(&offered.title),
            accent: None,
            facts,
        }
    }

    /// What the question before an update to `latest` shows: the plugin as installed, and what
    /// its source says of it, when the sources were read.
    fn of_update(one: &Installed, latest: &str, catalog: &Catalog) -> Self {
        let source = match &one.origin {
            Origin::Source(source) | Origin::Program(source) => source.as_str(),
            Origin::BuiltIn => "",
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

/// The first letter of `title`, as a mark.
pub(crate) fn initial(title: &str) -> String {
    title.chars().next().map(|first| first.to_uppercase().to_string()).unwrap_or_default()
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
    /// Every plugin with a later version, updated at once.
    UpdateAll {
        updates: Vec<Update>,
    },
    /// An install or update held (the window keeps them; the page asks the first).
    Held(Held),
    Remove {
        name: String,
    },
    /// Agents let send through the plugin, up to `most` an hour.
    AllowSending {
        name: String,
        title: String,
        most: u32,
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

/// Whether the card of every key shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Help {
    #[default]
    Hidden,
    Shown,
}

/// A key pressed, as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stroke {
    /// GPUI's name of the key: `a`, `enter`, `escape`, `tab`, `up`, `f9`.
    pub(crate) key: String,
    /// The key as the settings write keys, with what was held (`ctrl-alt-f`).
    pub(crate) chord: String,
    pub(crate) shift: bool,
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
            plain: !(held.control || held.alt || held.platform),
        }
    }

    /// A character typed, as a key of its own (the page takes text as text, not as keys).
    pub(crate) fn typed(character: &str) -> Self {
        Self { key: character.to_lowercase(), chord: character.to_lowercase(), shift: false, plain: true }
    }
}

/// What the window is to do for a key pressed in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    Nothing,
    /// The terminal again, in place of the page.
    Leave,
    Open(Target),
    Pin(String),
    Background(String),
    /// Ended and started again; one not started, started.
    Restart(String),
    /// Download the later version (the one said yes to), greet it and let it in.
    Update {
        name: String,
        version: String,
    },
    /// Each of these (name, the version said yes to), as [`Ask::Update`].
    UpdateAll(Vec<(String, String)>),
    Remove(String),
    SetKeys {
        name: String,
        view: String,
        keys: Option<Vec<String>>,
    },
    SetAgents {
        name: String,
        agents: Agents,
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

/// The page's own state.
#[derive(Debug, Clone, Default)]
pub(crate) struct Panel {
    pub(crate) page: Page,
    pub(crate) mode: Mode,
    pub(crate) query: String,
    pub(crate) cursor: usize,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) choosing: Option<Choosing>,
    pub(crate) help: Help,
    /// The last thing said ("feishu: started again").
    pub(crate) said: Option<String>,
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
    /// Shown (again): on the installed page, nothing typed, nothing asked.
    pub(crate) fn opened(&mut self) {
        *self = Self::default();
    }

    /// The installed page's rows as shown: those the search keeps; those that want care first
    /// (each group in the window's order: the mail, then the settings').
    pub(crate) fn installed<'a>(&self, snapshot: &'a Snapshot) -> Vec<&'a Installed> {
        let mut shown: Vec<&Installed> = snapshot
            .installed
            .iter()
            .filter(|one| {
                let views: Vec<&str> = one.views.iter().map(|view| view.title.as_str()).collect();
                matches(&self.query, &format!("{} {} {}", one.name, one.title, views.join(" ")))
            })
            .collect();
        shown.sort_by_key(|one| !snapshot.wants_care(one));
        shown
    }

    /// How many of the installed page's first rows want care.
    pub(crate) fn wanting_care(&self, snapshot: &Snapshot) -> usize {
        self.installed(snapshot).iter().take_while(|one| snapshot.wants_care(one)).count()
    }

    /// The available page's rows: the offers the search keeps, the ones not installed first.
    pub(crate) fn offers<'a>(&self, snapshot: &'a Snapshot) -> Vec<&'a Offer> {
        match &snapshot.catalog {
            Catalog::Read { offers, .. } => offered(offers, &self.query),
            Catalog::NotRead | Catalog::Reading => Vec::new(),
        }
    }

    /// The sources page's rows: the sources the search keeps.
    pub(crate) fn sources<'a>(&self, snapshot: &'a Snapshot) -> Vec<&'a String> {
        snapshot.sources.iter().filter(|source| matches(&self.query, source)).collect()
    }

    fn rows(&self, snapshot: &Snapshot) -> usize {
        match self.page {
            Page::Installed => self.installed(snapshot).len(),
            Page::Available => self.offers(snapshot).len(),
            Page::Sources => self.sources(snapshot).len(),
        }
    }

    /// The row the cursor is on, kept within the rows there are now (some may have gone).
    pub(crate) fn at(&self, snapshot: &Snapshot) -> usize {
        self.cursor.min(self.rows(snapshot).saturating_sub(1))
    }

    /// The installed plugin the cursor is on.
    pub(crate) fn chosen<'a>(&self, snapshot: &'a Snapshot) -> Option<&'a Installed> {
        (self.page == Page::Installed).then(|| self.installed(snapshot).get(self.at(snapshot)).copied()).flatten()
    }

    /// The question shown: the page's own, else the first install or update held.
    pub(crate) fn question(&self, snapshot: &Snapshot) -> Option<Sheet> {
        self.sheet.clone().or_else(|| snapshot.held.first().cloned().map(Sheet::Held))
    }

    /// Goes to `page`: at its top, nothing typed. Gives what the window is to do: read the sources
    /// when the page shows what they offer and they were never read.
    pub(crate) fn go_to(&mut self, page: Page, snapshot: &Snapshot) -> Ask {
        (self.page, self.cursor, self.said, self.mode) = (page, 0, None, Mode::Normal);
        self.query.clear();
        if page.reads_the_sources() && snapshot.catalog == Catalog::NotRead { Ask::ReadCatalog } else { Ask::Nothing }
    }

    /// A key pressed in the page; `typed` is the character, when it was text.
    pub(crate) fn key(&mut self, stroke: &Stroke, typed: Option<&str>, snapshot: &Snapshot) -> Ask {
        if self.help == Help::Shown {
            self.help = Help::Hidden;
            return Ask::Nothing;
        }
        if let Some(sheet) = self.question(snapshot) {
            return self.answer(sheet, stroke, typed);
        }
        if let Some(choosing) = self.choosing.clone() {
            return self.choose(choosing, stroke, snapshot);
        }
        let rows = self.rows(snapshot);
        self.cursor = self.at(snapshot);
        // The arrows, Tab and the page's own moves work in both modes.
        let last = rows.saturating_sub(1);
        match stroke.key.as_str() {
            "down" => {
                self.cursor = (self.cursor + 1).min(last);
                return Ask::Nothing;
            }
            "up" => {
                self.cursor = self.cursor.saturating_sub(1);
                return Ask::Nothing;
            }
            "tab" => return self.go_to(if stroke.shift { self.page.before() } else { self.page.next() }, snapshot),
            _ => {}
        }
        match self.mode {
            Mode::Insert => self.typing(stroke, typed),
            Mode::Normal | Mode::Visual => self.normal(stroke, typed, snapshot),
        }
    }

    /// INSERT: the search is typed; Enter or Esc keeps it and goes back to NORMAL.
    fn typing(&mut self, stroke: &Stroke, typed: Option<&str>) -> Ask {
        match stroke.key.as_str() {
            "escape" | "enter" => self.mode = Mode::Normal,
            "backspace" => {
                self.query.pop();
                self.cursor = 0;
            }
            _ => {
                if let Some(text) = typed.filter(|_| stroke.plain) {
                    self.query.push_str(text);
                    self.cursor = 0;
                }
            }
        }
        Ask::Nothing
    }

    /// NORMAL: each key does what it says, on the row the cursor is on.
    fn normal(&mut self, stroke: &Stroke, typed: Option<&str>, snapshot: &Snapshot) -> Ask {
        if !stroke.plain {
            return Ask::Nothing;
        }
        let last = self.rows(snapshot).saturating_sub(1);
        // A letter as typed: `G` is not `g`.
        let letter = typed.unwrap_or(stroke.key.as_str());
        match letter {
            "j" => self.cursor = (self.cursor + 1).min(last),
            "k" => self.cursor = self.cursor.saturating_sub(1),
            "g" => self.cursor = 0,
            "G" => self.cursor = last,
            "[" => return self.go_to(self.page.before(), snapshot),
            "]" => return self.go_to(self.page.next(), snapshot),
            "/" | "i" => {
                (self.mode, self.said) = (Mode::Insert, None);
            }
            "escape" => {
                self.query.clear();
                self.said = None;
            }
            "q" => return Ask::Leave,
            "?" => self.help = Help::Shown,
            _ => {
                return match self.page {
                    Page::Installed => self.on_installed(letter, snapshot),
                    Page::Available => self.on_available(letter, snapshot),
                    Page::Sources => self.on_sources(letter, snapshot),
                };
            }
        }
        Ask::Nothing
    }

    fn on_installed(&mut self, letter: &str, snapshot: &Snapshot) -> Ask {
        let Some(one) = self.chosen(snapshot) else { return Ask::Nothing };
        let name = one.name.clone();
        let listed = one.listed();
        match letter {
            "enter" => return Ask::Open(one.target(listed.first().map(|view| view.id.clone()))),
            digit if digit.len() == 1 && ("1"..="9").contains(&digit) => {
                let at = digit.parse::<usize>().map_or(0, |number| number - 1);
                return match listed.get(at) {
                    Some(view) => Ask::Open(one.target(Some(view.id.clone()))),
                    None if at == 0 => Ask::Open(one.target(None)),
                    None => {
                        self.said = Some(format!("{} has no view {digit}", one.title));
                        Ask::Nothing
                    }
                };
            }
            "U" => return self.update_all(snapshot),
            _ => {}
        }
        let mine = matches!(letter, "u" | "r" | "x" | "b" | "t" | "e" | "a");
        if mine && one.origin == Origin::BuiltIn {
            self.said = Some(MAIL_IS_BUILT_IN.to_owned());
            return Ask::Nothing;
        }
        let busy = snapshot.plugin_busy(&name);
        match letter {
            "t" => Ask::Pin(name),
            "b" => Ask::Background(name),
            // Not while it is downloaded or held: what is let in after would undo it.
            "u" | "x" | "r" if busy.is_some() => {
                self.said = busy.as_deref().map(not_now);
                Ask::Nothing
            }
            "r" if one.health == Health::Elsewhere => {
                self.said = Some(format!("{} runs in another UnifyTerm window: start it again there", one.title));
                Ask::Nothing
            }
            "r" => Ask::Restart(name),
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
            "a" => match one.agents {
                Agents::Send => Ask::SetAgents { name, agents: Agents::Draft },
                Agents::Draft => {
                    self.sheet = Some(Sheet::AllowSending { name, title: one.title.clone(), most: one.agents_most });
                    Ask::Nothing
                }
            },
            "e" => {
                self.choosing = match listed.as_slice() {
                    [] => {
                        self.said = Some(format!("{}: no view to give a key yet (it has not said hello)", one.title));
                        None
                    }
                    [view] => Some(Choosing::Key { name, view: view.id.clone() }),
                    _ => Some(Choosing::View { name }),
                };
                Ask::Nothing
            }
            _ => Ask::Nothing,
        }
    }

    /// `U`: every plugin with a later version, asked once.
    fn update_all(&mut self, snapshot: &Snapshot) -> Ask {
        let updates = snapshot.updates();
        if updates.is_empty() {
            self.said = Some("No plugin has a later version in its source".to_owned());
        } else {
            self.sheet = Some(Sheet::UpdateAll { updates });
        }
        Ask::Nothing
    }

    fn on_available(&mut self, letter: &str, snapshot: &Snapshot) -> Ask {
        match letter {
            "enter" => {
                let Some(offer) = self.offers(snapshot).get(self.at(snapshot)).copied().cloned() else {
                    return Ask::Nothing;
                };
                match &offer.installed {
                    Some(version) if unifyterm_plugin::source::later(&offer.offered.version, version) => {
                        self.said = Some(format!(
                            "{} {version} is installed; {} is out: u on the installed page takes it",
                            offer.offered.title, offer.offered.version
                        ));
                    }
                    Some(version) => self.said = Some(format!("{} {version} is installed", offer.offered.title)),
                    None => match snapshot.plugin_busy(&offer.offered.name) {
                        Some(busy) => self.said = Some(not_now(&busy)),
                        None => self.sheet = Some(Sheet::Install { asked: Asked::of_offer(&offer), offer }),
                    },
                }
                Ask::Nothing
            }
            "R" => Ask::ReadCatalog,
            _ => Ask::Nothing,
        }
    }

    fn on_sources(&mut self, letter: &str, snapshot: &Snapshot) -> Ask {
        match letter {
            "R" => Ask::ReadCatalog,
            "a" => {
                self.sheet = Some(Sheet::AddSource { text: String::new() });
                Ask::Nothing
            }
            "x" => {
                let Some(source) = self.sources(snapshot).get(self.at(snapshot)).map(|source| (*source).clone()) else {
                    return Ask::Nothing;
                };
                if source == unifyterm_plugin::source::DEFAULT {
                    self.said = Some("The default source stays".to_owned());
                } else {
                    self.sheet = Some(Sheet::RemoveSource { source });
                }
                Ask::Nothing
            }
            _ => Ask::Nothing,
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
                    if let Some(more) = typed.filter(|_| stroke.plain) {
                        text.push_str(more);
                    }
                    self.sheet = Some(Sheet::AddSource { text });
                    Ask::Nothing
                }
            };
        }
        let yes = stroke.plain && stroke.key == "y";
        let no = stroke.key == "escape" || (stroke.plain && stroke.key == "n");
        if !(yes || no) {
            return Ask::Nothing;
        }
        self.sheet = None;
        if no {
            let Sheet::Held(held) = sheet else {
                self.said = Some("Nothing changed".to_owned());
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
            Sheet::UpdateAll { updates } => {
                Ask::UpdateAll(updates.into_iter().map(|update| (update.name, update.to)).collect())
            }
            Sheet::Held(held) => Ask::TakeHeld(held.name),
            Sheet::Remove { name } => Ask::Remove(name),
            Sheet::AllowSending { name, .. } => Ask::SetAgents { name, agents: Agents::Send },
            Sheet::RemoveSource { source } => Ask::RemoveSource(source),
            Sheet::AddSource { .. } => Ask::Nothing,
        }
    }

    fn choose(&mut self, choosing: Choosing, stroke: &Stroke, snapshot: &Snapshot) -> Ask {
        if stroke.key == "escape" {
            self.choosing = None;
            self.said = Some("No key changed".to_owned());
            return Ask::Nothing;
        }
        match choosing {
            Choosing::View { name } => {
                let views: Vec<String> = snapshot
                    .installed
                    .iter()
                    .find(|one| one.name == name)
                    .map(|one| one.listed().into_iter().map(|view| view.id.clone()).collect())
                    .unwrap_or_default();
                let at =
                    stroke.key.parse::<usize>().ok().filter(|_| stroke.plain).and_then(|number| number.checked_sub(1));
                if let Some(view) = at.and_then(|at| views.get(at).cloned()) {
                    self.choosing = Some(Choosing::Key { name, view });
                }
                Ask::Nothing
            }
            Choosing::Key { name, view } => {
                if stroke.plain && stroke.key == "backspace" {
                    self.choosing = None;
                    return Ask::SetKeys { name, view, keys: Some(Vec::new()) };
                }
                // Only a key with Ctrl, Alt or Cmd, or a function key: a letter alone is typing.
                let function = stroke.key.strip_prefix('f').is_some_and(|number| number.parse::<u8>().is_ok());
                if stroke.plain && !function {
                    return Ask::Nothing;
                }
                self.choosing = None;
                Ask::SetKeys { name, view, keys: Some(vec![stroke.chord.clone()]) }
            }
        }
    }
}

#[cfg(test)]
mod tests;

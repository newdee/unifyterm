//! The plugins' page in the window (`docs/plan-plugins.md`, the plugins' page): what it is
//! shown ([`Workspace::panel_snapshot`]), what it asks done ([`Workspace::panel_event`]), and the
//! keys of the plugins' views bound again when they change. What reaches the network or starts a
//! program (the sources read, a plugin downloaded and greeted) is done in the background; what the
//! settings file is told is done as `ut plugin` does it, and the file read again at once.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use gpui::{AppContext as _, Context, Entity, Window};
use unifyterm_config::{Agents, Config, File, PluginFlag, ViewKey};
use unifyterm_plugin::client::Looked;
use unifyterm_plugin::host::Host;
use unifyterm_plugin::manifest::View;
use unifyterm_plugin::source;
use unifyterm_plugin::types::{InitializeParams, StartedFor};
use unifyterm_secrets::Keeper;

use crate::plugin_panel::model::{
    Ask, Asked, Catalog, Fact, Health, Held, Installed, KeyMark, Mark, Offer, Opened, Origin, Sends, Snapshot, Target,
    ToolRow, ViewRow, Work,
};
use crate::{InPlace, Workspace};

/// How many of what agents sent through a plugin its page shows.
const SENDS_SHOWN: usize = 3;
use crate::plugin_panel::{PanelEvent, PluginPanel};
use crate::plugins::State;

/// A plugin downloaded and greeted, to be let in.
#[derive(Debug, Clone)]
struct Prepared {
    name: String,
    program: PathBuf,
    source: String,
    version: String,
    /// The plugin's folder was made for this look: it goes when the install is not taken.
    made_folder: Made,
    /// What it gives, said once it is let in ("views Articles · Feeds, 1 tool for agents").
    gives: String,
}

/// What the panel has going in the background, each thing apart: any number at once, one of each
/// ([`Work`]), so that one finished never says, takes or undoes another's.
#[derive(Debug, Default)]
pub(crate) struct Jobs {
    /// What is being done, and what the panel says of it.
    working: BTreeMap<Work, String>,
    /// The installs and updates downloaded that are not what was said yes to, the first first.
    held: Vec<(Prepared, Held)>,
    /// Each plugin whose last install or update failed, and why, till it is tried again.
    failed: BTreeMap<String, String>,
}

impl Jobs {
    /// Why nothing more is done to the plugin `name` now: it is being worked on, or it is held.
    fn plugin_busy(&self, name: &str) -> Option<String> {
        crate::plugin_panel::model::plugin_busy(&self.working, self.held.iter().map(|(_, held)| held), name)
    }

    /// The install or update held for `name`, taken out.
    fn take_held(&mut self, name: &str) -> Option<Prepared> {
        let at = self.held.iter().position(|(_, held)| held.name == name)?;
        Some(self.held.remove(at).0)
    }
}

/// What a plugin gives, as said once it is let in.
fn gives_of(looked: &Looked) -> String {
    let m = &looked.manifest;
    let views: Vec<&str> = m.views.iter().map(|view| view.title.as_str()).collect();
    let mut text = if views.is_empty() { "no view".to_owned() } else { format!("views {}", views.join(" · ")) };
    match m.tools.len() {
        0 => {}
        1 => text.push_str(", 1 tool for agents"),
        many => {
            let _ = write!(text, ", {many} tools for agents");
        }
    }
    text
}

/// How long what the sources offer is used before they are read again by themselves.
const READ_EVERY: Duration = Duration::from_hours(24);
/// How often the window looks whether the sources are due; a read that failed is tried again then.
pub(crate) const LOOK_EVERY: Duration = Duration::from_hours(1);

/// What the sources offer, as this window knows it, and the later versions of the plugins
/// installed from them: the panel's installed page and the plugins' button both say these.
#[derive(Debug, Default)]
pub(crate) struct Sources {
    pub(crate) catalog: Catalog,
    /// When every source was last read (some may have given no answer).
    read_at: Option<Instant>,
    /// When the last read began: a read is not begun again within [`LOOK_EVERY`].
    begun_at: Option<Instant>,
    /// Counts the reads begun: a read's answer is taken only when no later read began.
    reads: u64,
    /// Each plugin installed from a source that offers a later version: its name, that version.
    pub(crate) later: BTreeMap<String, String>,
}

impl Sources {
    /// Whether the sources are to be read again by themselves at `now`: never read, or read
    /// [`READ_EVERY`] ago, and no read begun within [`LOOK_EVERY`].
    fn due(&self, now: Instant) -> bool {
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        since(self.read_at).is_none_or(|since| since >= READ_EVERY)
            && since(self.begun_at).is_none_or(|since| since >= LOOK_EVERY)
    }
}

/// How a read of the sources is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// The person asked: the panel says it reads, and what went wrong.
    Said,
    /// By itself (`updates.check`): nothing said; what went wrong goes to the log.
    Quiet,
}

/// Each plugin of `installed` (its name, where it came from) whose source offers a later version:
/// its name, that version.
fn later_versions(offers: &[Offer], installed: &[(String, source::Installed)]) -> BTreeMap<String, String> {
    installed
        .iter()
        .filter_map(|(name, kept)| {
            offers
                .iter()
                .find(|offer| offer.offered.name == *name && offer.source == kept.source)
                .filter(|offer| source::later(&offer.offered.version, &kept.version))
                .map(|offer| (name.clone(), offer.offered.version.clone()))
        })
        .collect()
}

/// Whether a plugin's folder was made for a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Made {
    Now,
    Before,
}

fn health(state: &State) -> Health {
    match state {
        State::Up => Health::Up,
        State::Starting => Health::Starting,
        State::WithItsView => Health::NotStarted,
        State::Elsewhere => Health::Elsewhere,
        State::Down { why, .. } => Health::Down(why.clone()),
    }
}

/// The keys of the plugins' views (`views` gives each plugin's), but none of a view opened only
/// from a row: neither its own nor the settings' (a view the plugin does not have, or one not yet
/// known, keeps the settings' as before).
fn listed_view_keys(config: &Config, views: &dyn Fn(&str) -> Option<Vec<View>>) -> Vec<ViewKey> {
    let opened_from_a_row = |key: &ViewKey| {
        views(&key.plugin).is_some_and(|views| views.iter().any(|view| view.id == key.view && !view.listed()))
    };
    config
        .view_keys(&|name| views(name).map(|all| all.into_iter().filter(View::listed).collect()))
        .into_iter()
        .filter(|key| !opened_from_a_row(key))
        .collect()
}
/// What the question asked before a plugin is let in shows: what its source says, and what the
/// program said in its hello that matters.
fn asked_of(name: &str, looked: &Looked, offered: &source::Offered, source: &str) -> Asked {
    let m = &looked.manifest;
    let mut facts = Vec::new();
    // The program is not the version its source says it is: said first, in the color to heed.
    if m.version != offered.version {
        facts.push(Fact::heed(
            "Version",
            format!("the source says {}, the program says {}", offered.version, m.version),
        ));
    }
    let views: Vec<&str> = m.views.iter().map(|view| view.title.as_str()).collect();
    facts.push(Fact::plain("Views", if views.is_empty() { "none".to_owned() } else { views.join(" · ") }));
    for action in m.actions.iter().filter(|action| action.sends) {
        let asks = action.confirm.clone().unwrap_or_default();
        facts.push(Fact::plain("Sends", format!("{}, asking \"{asks}\" each time", action.title)));
    }
    if !m.tools.is_empty() {
        let sending = m.tools.iter().filter(|tool| tool.sends).count();
        let reading = m.tools.len() - sending;
        let mut text = if reading == 1 {
            "1 tool that reads or drafts".to_owned()
        } else {
            format!("{reading} tools that read or draft")
        };
        if sending > 0 {
            let verb = if sending == 1 { "sends" } else { "send" };
            let _ = write!(text, ", {sending} that {verb} (given only with agents = \"send\")");
        }
        facts.push(Fact::plain("For agents", text));
    }
    if !offered.needs.is_empty() {
        facts.push(Fact::plain("Needs", format!("{}, on the PATH", offered.needs.join(", "))));
    }
    if !looked.left_out.is_empty() {
        facts.push(Fact::heed(
            "Left out",
            match looked.left_out.len() {
                1 => format!("1 thing it gave (ut plugin check {name} names it)"),
                many => format!("{many} things it gave (ut plugin check {name} names them)"),
            },
        ));
    }
    facts.push(Fact::plain("From", source.to_owned()));
    if !offered.homepage.is_empty() {
        facts.push(Fact::plain("Homepage", offered.homepage.clone()));
    }
    facts.push(Fact::plain("Started", format!("said hello in {} ms", looked.millis)));
    Asked {
        name: name.to_owned(),
        title: m.title.clone(),
        version: offered.version.clone(),
        about: offered.description.clone(),
        icon: m.icon.clone(),
        accent: m.accent,
        facts,
    }
}
/// Starts `command` as the plugin `name`, greets it, and ends it.
fn look_at(name: &str, command: &[String], config: &Config, data: &Path) -> Result<(Looked, Made)> {
    let folder = unifyterm_plugin::folder(data, name);
    let made = if folder.exists() { Made::Before } else { Made::Now };
    std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
    let plugin = config.plugins.get(name).cloned().unwrap_or_default();
    let params = InitializeParams {
        started_for: StartedFor::Check,
        ..InitializeParams::from_host(
            env!("CARGO_PKG_VERSION"),
            folder.clone(),
            plugin.settings_json(),
            &plugin.proxy,
            &config.language.shown.tag(),
        )
    };
    let secrets = Keeper::at(data.join(unifyterm_secrets::FILE), &config.secrets.key_command);
    match unifyterm_plugin::client::look(command, &params, Host::new(name, Some(secrets))) {
        Ok(looked) => Ok((looked, made)),
        Err(error) => {
            if made == Made::Now {
                let _ = std::fs::remove_dir_all(&folder);
            }
            Err(error)
        }
    }
}

/// Sources that could not be read, and why.
type Unread = Vec<(String, String)>;

/// Every source read: what each offers, said in `locale`, and the ones that could not be read.
fn read_sources(data: &Path, locale: &str) -> Result<(Vec<Offer>, Unread)> {
    let mut offers = Vec::new();
    let mut unread = Vec::new();
    for kept in source::sources(data)? {
        match source::catalog(&kept, locale) {
            Ok(catalog) => {
                offers.extend(catalog.plugins.into_iter().map(|offered| Offer {
                    source: kept.clone(),
                    offered,
                    installed: None,
                }));
            }
            Err(error) => unread.push((kept, format!("{error:#}"))),
        }
    }
    Ok((offers, unread))
}

impl Workspace {
    /// `keys.plugins`, or the plugins' button: the plugins' page shows in place of the terminal
    /// (on its first page) and takes the keys, or the terminal shows again.
    pub(crate) fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shown = if self.in_place == InPlace::Plugins { InPlace::Terminal } else { InPlace::Plugins };
        self.show_in_place(shown, window, cx);
    }

    /// The plugins' page shown: from its first page, with what there is now.
    pub(crate) fn panel_opened(&mut self, cx: &mut Context<'_, Self>) {
        self.read_sources_if_due(cx);
        let snapshot = self.panel_snapshot();
        self.panel.update(cx, |panel, cx| {
            panel.model.opened();
            panel.use_snapshot(snapshot, cx);
        });
    }

    /// What there is, for the plugins' page.
    pub(crate) fn panel_snapshot(&self) -> Snapshot {
        let config = &self.settings.config;
        let shared = self.shared_view_keys();
        let data = unifyterm_history::data_directory().ok();
        // What agents sent, read once for every plugin.
        let sent = data.as_deref().map_or_default(|data| unifyterm_plugin::sent::Journal::at(data).all());
        let now = unifyterm_history::now_ms();
        let mut installed = Vec::new();
        if !config.mail.mailboxes().is_empty() {
            installed.push(self.mail_row());
        }
        for one in self.plugins.shown() {
            let Some(plugin) = config.plugins.get(&one.name) else { continue };
            // The plugin's own `keys` open it: shown beside its first view, as the person's.
            let own: Vec<KeyMark> =
                plugin.keys.iter().map(|key| KeyMark { key: key.clone(), mark: Mark::Changed }).collect();
            let views = one.manifest.as_ref().map_or_else(Vec::new, |manifest| {
                let first = manifest.views.iter().position(View::listed);
                manifest
                    .views
                    .iter()
                    .enumerate()
                    .map(|(at, view)| {
                        let listed = view.listed();
                        let mut keys = if Some(at) == first { own.clone() } else { Vec::new() };
                        if listed {
                            keys.extend(KeyMark::of(&shared, &one.name, &view.id));
                        }
                        ViewRow {
                            id: view.id.clone(),
                            title: view.title.clone(),
                            keys,
                            opened: if listed { Opened::Directly } else { Opened::FromARow },
                            unread: one.unread_of(&view.id),
                        }
                    })
                    .collect()
            });
            let tools = one.manifest.as_ref().map_or_else(Vec::new, |manifest| {
                manifest.tools.iter().map(|tool| ToolRow { title: tool.title.clone(), sends: tool.sends }).collect()
            });
            let from_source = data.as_deref().and_then(|data| source::installed(data, &one.name));
            let owner = unifyterm_plugin::host::owner(&one.name);
            let mine: Vec<&unifyterm_plugin::sent::Sent> = sent.iter().filter(|sent| sent.owner == owner).collect();
            let sends = Sends {
                in_the_hour: mine.iter().filter(|sent| now - sent.at_ms < unifyterm_plugin::sent::HOUR_MS).count(),
                last: mine.iter().rev().take(SENDS_SHOWN).map(|sent| (*sent).clone()).collect(),
            };
            installed.push(Installed {
                name: one.name.clone(),
                icon: one.icon.clone(),
                accent: one.accent,
                title: one.title.clone(),
                version: one
                    .manifest
                    .as_ref()
                    .map(|manifest| manifest.version.clone())
                    .or(from_source.as_ref().map(|kept| kept.version.clone())),
                origin: match from_source {
                    Some(kept) => Origin::Source(kept.source),
                    None => Origin::Program(plugin.command.join(" ")),
                },
                latest: self.sources.later.get(&one.name).cloned(),
                agents: plugin.agents,
                agents_most: plugin.agents_most(),
                background: plugin.background,
                pinned: plugin.pinned,
                views,
                health: health(&one.state),
                status: one.said().map(str::to_owned),
                unread: one.unread(),
                left_out: one.left_out.clone(),
                log: one.log().map(str::to_owned).collect(),
                tools,
                sends,
                settings: plugin.settings.iter().map(|(key, value)| format!("{key} = {value}")).collect(),
            });
        }
        let sources = data.as_deref().and_then(|data| source::sources(data).ok()).unwrap_or_default();
        Snapshot {
            installed,
            sources,
            catalog: self.catalog_with_installed(),
            working: self.jobs.working.clone(),
            held: self.jobs.held.iter().map(|(_, held)| held.clone()).collect(),
            failed: self.jobs.failed.clone(),
        }
    }

    /// The mail, as a row of the installed page: part of UnifyTerm, one view, the window's key.
    fn mail_row(&self) -> Installed {
        let config = &self.settings.config;
        let unread = u32::try_from(self.mail.unread).unwrap_or(u32::MAX);
        Installed {
            name: "mail".to_owned(),
            icon: "✉".to_owned(),
            accent: None,
            title: "Mail".to_owned(),
            version: None,
            origin: Origin::BuiltIn,
            latest: None,
            agents: config.mail.agents,
            agents_most: config.mail.agents_most,
            background: true,
            pinned: true,
            views: vec![ViewRow {
                id: "mail".to_owned(),
                title: "Mail".to_owned(),
                keys: config.keys.mail.iter().map(|key| KeyMark { key: key.clone(), mark: Mark::Window }).collect(),
                opened: Opened::Directly,
                unread,
            }],
            health: Health::Up,
            status: None,
            unread,
            left_out: Vec::new(),
            log: Vec::new(),
            tools: Vec::new(),
            sends: Sends::default(),
            settings: Vec::new(),
        }
    }

    /// The catalog, each offer with the version installed of it.
    fn catalog_with_installed(&self) -> Catalog {
        let Catalog::Read { offers, unread } = &self.sources.catalog else { return self.sources.catalog.clone() };
        let data = unifyterm_history::data_directory().ok();
        let offers = offers
            .iter()
            .map(|offer| {
                let installed = self.settings.config.plugins.contains_key(&offer.offered.name).then(|| {
                    data.as_deref()
                        .and_then(|data| source::installed(data, &offer.offered.name))
                        .map(|kept| kept.version)
                        .or_else(|| {
                            self.plugins
                                .one(&offer.offered.name)?
                                .manifest
                                .as_ref()
                                .map(|manifest| manifest.version.clone())
                        })
                        .unwrap_or_else(|| "?".to_owned())
                });
                Offer { installed, ..offer.clone() }
            })
            .collect();
        Catalog::Read { offers, unread: unread.clone() }
    }

    /// The panel is given what there is now, when it shows.
    pub(crate) fn refresh_panel(&mut self, cx: &mut Context<'_, Self>) {
        if self.in_place != InPlace::Plugins {
            return;
        }
        let snapshot = self.panel_snapshot();
        self.panel.update(cx, |panel, cx| panel.use_snapshot(snapshot, cx));
    }

    /// Lines the plugins wrote, and nothing else changed: only their last lines are shown anew, so a
    /// plugin that writes much reads no settings and no journal of sends.
    pub(crate) fn refresh_panel_logs(&mut self, cx: &mut Context<'_, Self>) {
        if self.in_place != InPlace::Plugins {
            return;
        }
        let logs: Vec<(String, Vec<String>)> =
            self.plugins.shown().iter().map(|one| (one.name.clone(), one.log().map(str::to_owned).collect())).collect();
        self.panel.update(cx, |panel, cx| panel.use_logs(logs, cx));
    }

    /// The keys of the plugins' views, with the plugins as they are now.
    pub(crate) fn shared_view_keys(&self) -> Vec<ViewKey> {
        listed_view_keys(&self.settings.config, &|name| {
            self.plugins.one(name)?.manifest.as_ref().map(|manifest| manifest.views.clone())
        })
    }

    /// The window's keys bound again when the plugins' views' keys changed (a plugin said hello).
    pub(crate) fn bind_view_keys_if_changed(&mut self, cx: &mut Context<'_, Self>) {
        let shared = self.shared_view_keys();
        if shared != self.view_keys_bound {
            let bindings = crate::window_bindings(&self.settings.config, &shared, cx);
            cx.clear_key_bindings();
            cx.bind_keys(bindings);
            self.view_keys_bound = shared;
        }
    }

    /// A plugin's view, from the panel or a view's key: shown (not hidden when it shows already),
    /// at `view` when one is named.
    pub(crate) fn open_plugin(
        &mut self,
        name: &str,
        view: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.plugin_shown(name, cx) {
            self.show_plugin(name, window, cx);
        }
        if let (Some(view), Some(one)) = (view, &self.plugin_view) {
            one.view.update(cx, |shown, cx| shown.open_view(view, cx));
        }
    }

    /// A view's key: its view, or the terminal again when that view shows already.
    pub(crate) fn plugin_key(
        &mut self,
        name: &str,
        view: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(view) = view else {
            self.show_plugin(name, window, cx);
            return;
        };
        let same = self.plugin_shown(name, cx)
            && self.plugin_view.as_ref().is_some_and(|one| one.view.read(cx).shown_view().as_deref() == Some(view));
        if same {
            self.hide_plugin(window, cx);
        } else {
            self.open_plugin(name, Some(view), window, cx);
        }
    }

    pub(crate) fn panel_event(
        &mut self,
        _: &Entity<PluginPanel>,
        event: &PanelEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let PanelEvent::Ask(asked) = event;
        match asked.clone() {
            Ask::Nothing => {}
            Ask::Leave => self.show_in_place(InPlace::Terminal, window, cx),
            // What is opened shows in place of the page, in the same tab, and takes the keys.
            Ask::Open(target) => match target {
                Target::Mail => {
                    if self.in_place != InPlace::Mail {
                        self.toggle_mail(window, cx);
                    }
                }
                Target::Plugin { name, view } => {
                    self.open_plugin(&name, view.as_deref(), window, cx);
                    self.keys_to_shown(window, cx);
                }
            },
            Ask::Pin(name) => self.change_settings(
                &format!("{name}: "),
                |file| {
                    let on = file.toggle_plugin(&name, PluginFlag::Pinned)?;
                    Ok(if on {
                        "in the row of tabs now".to_owned()
                    } else {
                        "out of the row of tabs: in the panel".to_owned()
                    })
                },
                cx,
            ),
            Ask::Background(name) => self.change_settings(
                &format!("{name}: "),
                |file| {
                    let on = file.toggle_plugin(&name, PluginFlag::Background)?;
                    Ok(if on {
                        "starts with the window now".to_owned()
                    } else {
                        "starts when it is opened now".to_owned()
                    })
                },
                cx,
            ),
            Ask::SetKeys { name, view, keys } => self.change_settings(
                &format!("{name} › {view}: "),
                |file| {
                    file.set_view_keys(&name, &view, keys.as_deref())?;
                    Ok(match keys.as_deref() {
                        Some([]) => "no key now".to_owned(),
                        Some(keys) => format!("{} now", keys.join(", ")),
                        None => "the plugin's own key again".to_owned(),
                    })
                },
                cx,
            ),
            Ask::SetAgents { name, agents } => self.change_settings(
                &format!("{name}: "),
                |file| {
                    file.set_plugin_agents(&name, agents)?;
                    Ok(match agents {
                        Agents::Send => "agents may send now".to_owned(),
                        Agents::Draft => "agents read and draft now; they do not send".to_owned(),
                    })
                },
                cx,
            ),
            Ask::Restart(name) => self.restart(name, cx),
            Ask::Update { name, version } => self.update(name, version, cx),
            Ask::UpdateAll(updates) => {
                for (name, version) in updates {
                    self.update(name, version, cx);
                }
            }
            Ask::Install(offer) => self.install(offer, cx),
            Ask::TakeHeld(name) => {
                if let Some(prepared) = self.jobs.take_held(&name) {
                    self.let_in(&prepared, cx);
                }
            }
            Ask::ForgetHeld(name) => {
                if let Some(prepared) = self.jobs.take_held(&name) {
                    self.forget(&prepared);
                }
            }
            Ask::Remove(name) => self.remove_plugin(&name, cx),
            Ask::AddSource(given) => self.add_source(&given, cx),
            Ask::RemoveSource(given) => self.remove_source(&given, cx),
            Ask::ReadCatalog => self.read_catalog(cx),
        }
        // A plugin installed, updated or removed: its later version is known again.
        self.note_later();
        self.refresh_panel(cx);
        cx.notify();
    }

    /// The settings file changed by `change`, saved and read again at once; what it says, or why
    /// not, is said in the panel.
    fn change_settings(
        &mut self,
        about: &str,
        change: impl FnOnce(&mut File) -> Result<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let done = self.settings_path.clone().ok_or_else(|| anyhow!("no settings file")).and_then(|path| {
            let mut file = File::open(&path)?;
            let said = change(&mut file)?;
            file.save()?;
            Ok((said, Config::load(&path)?))
        });
        let said = match done {
            Ok((said, config)) => {
                self.use_settings(config, cx);
                format!("{about}{said}")
            }
            Err(error) => format!("{about}{error:#}"),
        };
        self.panel.update(cx, |panel, cx| panel.say(said, cx));
    }

    fn say_in_panel(&self, text: String, cx: &mut Context<'_, Self>) {
        self.panel.update(cx, |panel, cx| panel.say(text, cx));
    }

    /// `work` begun in the background: the panel says `text` of it until it ends.
    fn begin(&mut self, work: Work, text: String, cx: &mut Context<'_, Self>) {
        self.jobs.working.insert(work, text);
        self.refresh_panel(cx);
    }

    /// `work` ended: the panel no longer says it, and shows what there is now.
    fn end(&mut self, work: &Work, cx: &mut Context<'_, Self>) {
        self.jobs.working.remove(work);
        self.note_later();
        self.refresh_panel(cx);
        cx.notify();
    }

    /// Whether the plugin `name` is being worked on, or held: if so, the panel says so.
    fn refused_while_busy(&self, name: &str, cx: &mut Context<'_, Self>) -> bool {
        let Some(busy) = self.jobs.plugin_busy(name) else { return false };
        self.say_in_panel(crate::plugin_panel::model::not_now(&busy), cx);
        true
    }

    /// The install or update of `name` failed: why is said, and kept on its row till it is tried
    /// again (another job ending says over the foot).
    fn failed(&mut self, name: String, error: &anyhow::Error, cx: &mut Context<'_, Self>) {
        let why = format!("{error:#}");
        self.say_in_panel(format!("{name}: {why}"), cx);
        self.jobs.failed.insert(name, why);
    }

    /// The sources read, the person having asked (the install page, a source added or taken away).
    fn read_catalog(&mut self, cx: &mut Context<'_, Self>) {
        self.read_sources_as(Reading::Said, cx);
    }

    /// Another language in the settings: what the sources offer, once read, is read again in it.
    pub(crate) fn read_sources_in_another_language(&mut self, cx: &mut Context<'_, Self>) {
        if self.sources.catalog != Catalog::NotRead {
            self.read_sources_as(Reading::Quiet, cx);
        }
    }

    /// The sources read by themselves when they are due (`updates.check`, and a plugin installed
    /// from one): when the window opens, each [`LOOK_EVERY`], and when the panel shows.
    pub(crate) fn read_sources_if_due(&mut self, cx: &mut Context<'_, Self>) {
        // `ut plugin update` writes down the version it took after the settings: the window may
        // have read the settings before that, so the later versions are looked at again here too.
        self.note_later();
        cx.notify();
        if !self.settings.config.updates.check || !self.sources.due(Instant::now()) {
            return;
        }
        let Ok(data) = unifyterm_history::data_directory() else { return };
        if self.settings.config.plugins.keys().any(|name| source::installed(&data, name).is_some()) {
            self.read_sources_as(Reading::Quiet, cx);
        }
    }

    /// Reads the sources in the background. A quiet read keeps what was read before until the
    /// answer comes; a read begun later wins over one begun before it.
    fn read_sources_as(&mut self, how: Reading, cx: &mut Context<'_, Self>) {
        let Ok(data) = unifyterm_history::data_directory() else { return };
        self.sources.reads += 1;
        self.sources.begun_at = Some(Instant::now());
        let this_read = self.sources.reads;
        if how == Reading::Said || self.sources.catalog == Catalog::NotRead {
            self.sources.catalog = Catalog::Reading;
        }
        if how == Reading::Said {
            self.begin(Work::Sources, "Reading the sources…".to_owned(), cx);
        }
        let locale = self.settings.config.language.shown.tag();
        cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move { read_sources(&data, &locale) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.sources.reads != this_read {
                    return;
                }
                // The read taken ends the reading said, whichever read it was.
                this.jobs.working.remove(&Work::Sources);
                match (read, how) {
                    (Ok((offers, unread)), _) => {
                        this.sources.catalog = Catalog::Read { offers, unread };
                        this.sources.read_at = Some(Instant::now());
                    }
                    (Err(error), Reading::Said) => {
                        this.sources.catalog = Catalog::Read { offers: Vec::new(), unread: Vec::new() };
                        this.say_in_panel(format!("{error:#}"), cx);
                    }
                    (Err(error), Reading::Quiet) => {
                        log::warn!("plugins: the sources were not read: {error:#}");
                        // Nothing read before: the install page reads them again, and says why not.
                        if this.sources.catalog == Catalog::Reading {
                            this.sources.catalog = Catalog::NotRead;
                        }
                    }
                }
                this.note_later();
                this.refresh_panel(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The later versions of the plugins installed from a source, from what the sources offer
    /// (kept as they were while the sources have not been read).
    pub(crate) fn note_later(&mut self) {
        let Catalog::Read { offers, .. } = &self.sources.catalog else { return };
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let installed: Vec<(String, source::Installed)> = self
            .settings
            .config
            .plugins
            .keys()
            .filter_map(|name| Some((name.clone(), source::installed(&data, name)?)))
            .collect();
        self.sources.later = later_versions(offers, &installed);
    }

    /// The plugin `name` started again: its run asked to end and waited for away from the window,
    /// then started (whatever its settings say of starting with the window). One not running is
    /// started.
    fn restart(&mut self, name: String, cx: &mut Context<'_, Self>) {
        if self.refused_while_busy(&name, cx) {
            return;
        }
        let Some(ending) = self.plugins.end_to_start_again(&name) else {
            self.plugins.open(&name);
            self.tell_plugin_view(&[], &[], cx);
            self.say_in_panel(format!("{name}: starting"), cx);
            return;
        };
        let work = Work::Plugin(name.clone());
        self.begin(work.clone(), format!("Starting {name} again…"), cx);
        cx.spawn(async move |this, cx| {
            cx.background_spawn(async move { ending.wait() }).await;
            let _ = this.update(cx, |this, cx| {
                this.plugins.started_again(&name);
                this.tell_plugin_view(&[], &[], cx);
                this.end(&work, cx);
                this.say_in_panel(format!("{name}: started again"), cx);
            });
        })
        .detach();
    }

    /// The install the person said yes to: downloaded, its sha256 checked and greeted in the
    /// background, then let in ([`Self::let_in_or_hold`]). Any number go at once, one for each plugin.
    fn install(&mut self, offer: Offer, cx: &mut Context<'_, Self>) {
        let name = offer.offered.name.clone();
        if self.refused_while_busy(&name, cx) {
            return;
        }
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let config = self.settings.config.clone();
        self.jobs.failed.remove(&name);
        let work = Work::Plugin(name.clone());
        self.begin(work.clone(), format!("Downloading {} {}…", offer.offered.title, offer.offered.version), cx);
        cx.spawn(async move |this, cx| {
            let ready = cx
                .background_spawn(async move {
                    let program = source::download(&data, &offer.offered)?;
                    let command = [program.display().to_string()];
                    match look_at(&offer.offered.name, &command, &config, &data) {
                        Ok((looked, made)) => Ok((offer, program, looked, made)),
                        Err(error) => {
                            let _ = std::fs::remove_dir_all(data.join(source::PROGRAMS).join(&offer.offered.name));
                            Err(error)
                        }
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.jobs.working.remove(&work);
                match ready {
                    Ok((offer, program, looked, made)) => {
                        let asked = asked_of(&offer.offered.name, &looked, &offer.offered, &offer.source);
                        let prepared = Prepared {
                            name: offer.offered.name.clone(),
                            program,
                            source: offer.source.clone(),
                            version: offer.offered.version.clone(),
                            made_folder: made,
                            gives: gives_of(&looked),
                        };
                        this.let_in_or_hold(prepared, Held { name: offer.offered.name, from: None, asked }, cx);
                    }
                    Err(error) => this.failed(name, &error, cx),
                }
                this.end(&work, cx);
            });
        })
        .detach();
    }

    /// The update to `version` the person said yes to: the later version downloaded, checked and
    /// greeted in the background, then let in ([`Self::let_in_or_hold`]).
    fn update(&mut self, name: String, version: String, cx: &mut Context<'_, Self>) {
        if self.refused_while_busy(&name, cx) {
            return;
        }
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let Some(kept) = source::installed(&data, &name) else {
            self.say_in_panel(format!("{name} was not installed from a source"), cx);
            return;
        };
        let config = self.settings.config.clone();
        self.jobs.failed.remove(&name);
        let work = Work::Plugin(name.clone());
        self.begin(work.clone(), format!("Downloading {name} {version}…"), cx);
        let about = name.clone();
        cx.spawn(async move |this, cx| {
            let ready = cx
                .background_spawn(async move {
                    let catalog = source::catalog(&kept.source, &config.language.shown.tag())?;
                    let offered = catalog
                        .plugins
                        .into_iter()
                        .find(|offered| offered.name == name)
                        .ok_or_else(|| anyhow!("{} no longer offers {name}", kept.source))?;
                    if !source::later(&offered.version, &kept.version) {
                        return Err(anyhow!("{name} {}: the latest", kept.version));
                    }
                    let program = source::download(&data, &offered)?;
                    let command = [program.display().to_string()];
                    let looked = look_at(&name, &command, &config, &data);
                    let Ok((looked, _)) = looked else {
                        if let Some(folder) = program.parent().filter(|folder| !kept.program.starts_with(folder)) {
                            let _ = std::fs::remove_dir_all(folder);
                        }
                        return Err(looked.err().unwrap_or_else(|| anyhow!("no hello")));
                    };
                    Ok((name, kept, offered, program, looked))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.jobs.working.remove(&work);
                match ready {
                    Ok((name, kept, offered, program, looked)) => {
                        let mut asked = asked_of(&name, &looked, &offered, &kept.source);
                        // The source offers another version than the one said yes to.
                        if offered.version != version {
                            asked.facts.insert(
                                0,
                                Fact::heed(
                                    "Version",
                                    format!("you said yes to {version}; the source offers {} now", offered.version),
                                ),
                            );
                        }
                        let prepared = Prepared {
                            name: name.clone(),
                            program,
                            source: kept.source.clone(),
                            version: offered.version,
                            made_folder: Made::Before,
                            gives: gives_of(&looked),
                        };
                        this.let_in_or_hold(prepared, Held { name, from: Some(kept.version), asked }, cx);
                    }
                    Err(error) => this.failed(about, &error, cx),
                }
                this.end(&work, cx);
            });
        })
        .detach();
    }

    /// A plugin downloaded and greeted: let in at once when it is what was said yes to; held, for
    /// the person to look at, when it is not (`held` says how). An update of a plugin taken out of
    /// the settings meanwhile is not let in.
    fn let_in_or_hold(&mut self, prepared: Prepared, held: Held, cx: &mut Context<'_, Self>) {
        if held.from.is_some() && !self.settings.config.plugins.contains_key(&prepared.name) {
            self.say_in_panel(format!("{}: removed meanwhile; the update was not taken", prepared.name), cx);
            self.forget(&prepared);
            return;
        }
        if held.asked.facts.iter().any(Fact::heeded) {
            self.say_in_panel(format!("{}: downloaded; look at it before it is let in", held.asked.title), cx);
            self.jobs.held.push((prepared, held));
            return;
        }
        self.let_in(&prepared, cx);
    }

    /// The program in the settings, written down where it came from; for an update the version
    /// before goes. Not let in (the settings could not be written): what was downloaded goes.
    fn let_in(&mut self, prepared: &Prepared, cx: &mut Context<'_, Self>) {
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let was = source::installed(&data, &prepared.name).map(|kept| kept.version);
        let command = [prepared.program.display().to_string()];
        let name = prepared.name.clone();
        self.change_settings(
            &format!("{name}: "),
            |file| {
                file.set_plugin(&name, &command)?;
                Ok(match &was {
                    Some(was) => format!("{was} -> {}, {}", prepared.version, prepared.gives),
                    None => format!("installed {}, {}", prepared.version, prepared.gives),
                })
            },
            cx,
        );
        if self.settings.config.plugins.get(&name).is_some_and(|plugin| plugin.command == command) {
            let record = source::Installed {
                source: prepared.source.clone(),
                version: prepared.version.clone(),
                program: prepared.program.clone(),
            };
            if let Err(error) = source::record(&data, &name, &record) {
                self.say_in_panel(format!("{name}: {error:#}"), cx);
            }
            source::forget_other_versions(&data, &name, &prepared.program);
        } else {
            self.forget(prepared);
        }
    }

    /// What was downloaded for an install or update not let in goes.
    fn forget(&self, prepared: &Prepared) {
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let in_use = source::installed(&data, &prepared.name).map(|kept| kept.program);
        if let Some(folder) = prepared.program.parent()
            && in_use.as_ref().is_none_or(|program| !program.starts_with(folder))
        {
            let _ = std::fs::remove_dir_all(folder);
        }
        if in_use.is_none() && !self.settings.config.plugins.contains_key(&prepared.name) {
            let _ = std::fs::remove_dir_all(data.join(source::PROGRAMS).join(&prepared.name));
            if prepared.made_folder == Made::Now {
                let _ = std::fs::remove_dir_all(unifyterm_plugin::folder(&data, &prepared.name));
            }
        }
    }

    /// The plugin out of the settings (it stops), and what it keeps: its folder, its program from
    /// a source, its secrets. As `ut plugin remove`.
    fn remove_plugin(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        // Not while it is downloaded or held: what is let in after would put it back.
        if self.refused_while_busy(name, cx) {
            return;
        }
        self.change_settings(
            &format!("{name}: "),
            |file| {
                file.remove_plugin(name)?;
                Ok("removed".to_owned())
            },
            cx,
        );
        if self.settings.config.plugins.contains_key(name) {
            return;
        }
        let Ok(data) = unifyterm_history::data_directory() else { return };
        for folder in [unifyterm_plugin::folder(&data, name), data.join(source::PROGRAMS).join(name)] {
            if folder.exists()
                && let Err(error) = std::fs::remove_dir_all(&folder)
            {
                log::warn!("plugins.{name}: {}: {error}", folder.display());
            }
        }
        let secrets = data.join(unifyterm_secrets::FILE);
        if secrets.exists()
            && let Err(error) = Keeper::at(secrets, &self.settings.config.secrets.key_command)
                .open()
                .and_then(|secrets| secrets.forget_owner(&unifyterm_plugin::host::owner(name)))
        {
            self.say_in_panel(format!("{name}: removed; its secrets stay: {error:#}"), cx);
        }
    }

    fn add_source(&mut self, given: &str, cx: &mut Context<'_, Self>) {
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let given = source::normal(given);
        let work = Work::Source(given.clone());
        if let Some(busy) = self.jobs.working.get(&work) {
            self.say_in_panel(busy.clone(), cx);
            return;
        }
        self.begin(work.clone(), format!("Reading {given}…"), cx);
        let locale = self.settings.config.language.shown.tag();
        cx.spawn(async move |this, cx| {
            let read = {
                let given = given.clone();
                cx.background_spawn(async move { source::catalog(&given, &locale) }).await
            };
            let _ = this.update(cx, |this, cx| {
                // The list of sources is read and written here, one at a time: two sources added
                // at once each keep the other.
                let added = read.and_then(|catalog| {
                    let mut kept = source::sources(&data)?;
                    if kept.contains(&given) {
                        return Ok(format!("{given} is a source already"));
                    }
                    kept.push(given.clone());
                    source::keep_sources(&data, &kept)?;
                    Ok(format!("added the source {given} ({} plugins)", catalog.plugins.len()))
                });
                this.end(&work, cx);
                this.say_in_panel(added.unwrap_or_else(|error| format!("{error:#}")), cx);
                this.read_catalog(cx);
            });
        })
        .detach();
    }

    fn remove_source(&mut self, given: &str, cx: &mut Context<'_, Self>) {
        let Ok(data) = unifyterm_history::data_directory() else { return };
        let done = source::sources(&data).and_then(|mut kept| {
            kept.retain(|one| one != given);
            source::keep_sources(&data, &kept)
        });
        let said = match done {
            Ok(()) => format!("took away the source {given}"),
            Err(error) => format!("{error:#}"),
        };
        self.say_in_panel(said, cx);
        self.read_catalog(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin_panel::model::FactTone;

    fn looked(json: serde_json::Value) -> Looked {
        let manifest: unifyterm_plugin::manifest::Manifest = serde_json::from_value(json).expect("a manifest");
        Looked { manifest, left_out: vec!["one".into()], said: vec![], millis: 12 }
    }

    #[test]
    fn the_question_before_a_plugin_is_let_in_says_what_matters() {
        let looked = looked(serde_json::json!({
            "protocol": 1, "name": "feishu", "title": "Feishu", "version": "0.2.1", "icon": "F",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats"}, {"id": "mail", "kind": "inbox", "title": "Mail"}],
            "actions": [{"id": "reply", "title": "Reply", "on": "thread", "sends": true, "confirm": "Send it?"}],
            "tools": [{"name": "read", "title": "Read"}, {"name": "send", "title": "Send", "sends": true}]
        }));
        let offered: source::Offered = serde_json::from_value(serde_json::json!({
            "name": "feishu", "title": "Feishu", "version": "0.3.0", "description": "Feishu chats",
            "homepage": "https://example.com/feishu", "needs": ["lark-cli"]
        }))
        .expect("an offer");
        let asked = asked_of("feishu", &looked, &offered, "newdee/ut-plugins");
        assert_eq!(
            (asked.title.as_str(), asked.version.as_str(), asked.about.as_str(), asked.icon.as_str()),
            ("Feishu", "0.3.0", "Feishu chats", "F"),
            "the version installed is the source's"
        );
        let facts: Vec<(&str, &str, FactTone)> =
            asked.facts.iter().map(|fact| (fact.label, fact.value.as_str(), fact.tone)).collect();
        assert_eq!(
            facts,
            [
                ("Version", "the source says 0.3.0, the program says 0.2.1", FactTone::Heed),
                ("Views", "Chats · Mail", FactTone::Plain),
                ("Sends", "Reply, asking \"Send it?\" each time", FactTone::Plain),
                (
                    "For agents",
                    "1 tool that reads or drafts, 1 that sends (given only with agents = \"send\")",
                    FactTone::Plain
                ),
                ("Needs", "lark-cli, on the PATH", FactTone::Plain),
                ("Left out", "1 thing it gave (ut plugin check feishu names it)", FactTone::Heed),
                ("From", "newdee/ut-plugins", FactTone::Plain),
                ("Homepage", "https://example.com/feishu", FactTone::Plain),
                ("Started", "said hello in 12 ms", FactTone::Plain),
            ]
        );
        // The same version, nothing left out, no homepage, no needs: none of those said.
        let mut quiet = looked;
        quiet.left_out.clear();
        let plain: source::Offered =
            serde_json::from_value(serde_json::json!({"name": "feishu", "title": "Feishu", "version": "0.2.1"}))
                .expect("an offer");
        let labels: Vec<&str> = asked_of("feishu", &quiet, &plain, "s").facts.iter().map(|fact| fact.label).collect();
        assert_eq!(labels, ["Views", "Sends", "For agents", "From", "Started"]);
        // What decides whether it is let in at once or held: only the facts to heed.
        assert!(asked.facts.iter().any(Fact::heeded), "another version, things left out: held");
        assert!(!asked_of("feishu", &quiet, &plain, "s").facts.iter().any(Fact::heeded), "as said: let in at once");
    }

    #[test]
    fn what_a_plugin_gives_is_said_once_it_is_let_in() {
        let mut one = looked(serde_json::json!({
            "protocol": 1, "name": "rss", "title": "RSS", "version": "0.4.0",
            "views": [{"id": "a", "kind": "inbox", "title": "Articles"}, {"id": "f", "kind": "inbox", "title": "Feeds"}],
            "tools": [{"name": "read", "title": "Read"}]
        }));
        assert_eq!(gives_of(&one), "views Articles · Feeds, 1 tool for agents");
        one.manifest.views.clear();
        one.manifest.tools.clear();
        assert_eq!(gives_of(&one), "no view");
    }

    fn prepared(name: &str) -> Prepared {
        Prepared {
            name: name.to_owned(),
            program: PathBuf::from("p"),
            source: "s".to_owned(),
            version: "0.1.0".to_owned(),
            made_folder: Made::Before,
            gives: String::new(),
        }
    }

    #[test]
    fn each_job_is_apart_and_one_taken_leaves_the_others() {
        let mut jobs = Jobs::default();
        jobs.working.insert(Work::Plugin("a".into()), "Downloading a…".into());
        jobs.working.insert(Work::Plugin("b".into()), "Downloading b…".into());
        let held = |name: &str| Held {
            name: name.to_owned(),
            from: None,
            asked: Asked {
                name: name.to_owned(),
                title: name.to_owned(),
                version: "0.1.0".to_owned(),
                about: String::new(),
                icon: String::new(),
                accent: None,
                facts: Vec::new(),
            },
        };
        jobs.held = vec![(prepared("c"), held("c")), (prepared("d"), held("d"))];
        assert_eq!(jobs.plugin_busy("a").as_deref(), Some("Downloading a…"));
        assert_eq!(jobs.plugin_busy("d").as_deref(), Some("d waits for your answer"));
        assert_eq!(jobs.plugin_busy("e"), None);
        jobs.working.remove(&Work::Plugin("a".into()));
        assert_eq!(jobs.plugin_busy("b").as_deref(), Some("Downloading b…"), "one ended: the other goes on");
        assert_eq!(jobs.take_held("d").map(|one| one.name), Some("d".to_owned()));
        assert_eq!(jobs.take_held("d").map(|one| one.name), None, "taken once");
        assert_eq!(jobs.held.len(), 1);
        assert_eq!(jobs.held[0].1.name, "c", "the other held stays");
    }
    #[test]
    fn a_view_opened_from_a_row_has_no_keys_of_its_own_nor_the_settings() {
        let config = unifyterm_config::Config::parse(
            "[plugins.docker]\ncommand = [\"d\"]\n[plugins.docker.view_keys]\nlog = [\"f8\"]\nold = [\"f7\"]",
        )
        .expect("settings");
        let view = |id: &str, opened: &str, keys: &[&str]| -> View {
            serde_json::from_value(
                serde_json::json!({"id": id, "kind": "log", "title": id, "opened": opened, "keys": keys}),
            )
            .expect("a view")
        };
        let views = |name: &str| {
            (name == "docker").then(|| {
                vec![view("containers", "directly", &["ctrl-alt-d"]), view("log", "from-item", &["ctrl-alt-l"])]
            })
        };
        let keys: Vec<(String, String)> =
            listed_view_keys(&config, &views).into_iter().map(|key| (key.view, key.key)).collect();
        assert_eq!(
            keys,
            [("old".to_owned(), "f7".to_owned()), ("containers".to_owned(), "ctrl-alt-d".to_owned())],
            "the settings' for a view it does not have stay, as before"
        );
        // A view of one item asking first for a key another view asks for takes nothing from it
        // (settings that give the log no keys: it would have only those).
        let plain = unifyterm_config::Config::parse("[plugins.docker]\ncommand = [\"d\"]").expect("settings");
        let first = |name: &str| {
            (name == "docker").then(|| {
                vec![view("log", "from-item", &["ctrl-alt-x"]), view("containers", "directly", &["ctrl-alt-x"])]
            })
        };
        let given: Vec<(String, Option<String>)> =
            listed_view_keys(&plain, &first).into_iter().map(|key| (key.view, key.taken_by)).collect();
        assert_eq!(given, [("containers".to_owned(), None)], "not taken by the log");
        // Not yet known: the settings' all stay, as before.
        let unknown: Vec<String> = listed_view_keys(&config, &|_| None).into_iter().map(|key| key.view).collect();
        assert_eq!(unknown, ["log", "old"]);
    }
    #[test]
    fn a_plugin_s_state_is_said_as_the_panel_says_it() {
        assert_eq!(health(&State::Up), Health::Up);
        assert_eq!(health(&State::WithItsView), Health::NotStarted);
        assert_eq!(health(&State::Elsewhere), Health::Elsewhere);
        let down = State::Down { why: "gone".into(), again_at: std::time::Instant::now() };
        assert_eq!(health(&down), Health::Down("gone".into()));
    }

    #[test]
    fn the_sources_are_read_and_one_that_cannot_be_is_said() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path().join("data");
        let list = source::write_test_source(folder.path(), "pretend", "0.1.0", b"program").expect("a source");
        let gone = source::file_address(&folder.path().join("gone.json"));
        source::keep_sources(&data, &[list.clone(), gone.clone()]).expect("kept");
        let (offers, unread) = read_sources(&data, "en").expect("read");
        assert_eq!(
            offers.iter().map(|offer| (offer.offered.name.as_str(), offer.source.as_str())).collect::<Vec<_>>(),
            [("pretend", list.as_str())]
        );
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0].0, gone);
    }

    fn offer(source: &str, name: &str, version: &str) -> Offer {
        let offered: source::Offered = serde_json::from_value(serde_json::json!({
            "name": name, "title": name, "version": version, "description": "", "builds": {}
        }))
        .expect("an offer");
        Offer { source: source.to_owned(), offered, installed: None }
    }

    fn kept(source: &str, version: &str) -> source::Installed {
        source::Installed { source: source.to_owned(), version: version.to_owned(), program: PathBuf::from("p") }
    }

    #[test]
    fn a_later_version_is_one_the_plugin_s_own_source_offers() {
        let offers = [
            offer("a/one", "feishu", "0.2.2"),
            offer("b/two", "mail", "9.0.0"),
            offer("a/one", "mail", "0.1.0"),
            offer("a/one", "same", "1.0.0"),
            offer("a/one", "older", "0.9.0"),
            offer("a/one", "pre", "1.1.0-rc.1"),
        ];
        let installed = [
            ("feishu".to_owned(), kept("a/one", "0.2.1")),
            ("mail".to_owned(), kept("a/one", "0.1.0")),
            ("same".to_owned(), kept("a/one", "1.0.0")),
            ("older".to_owned(), kept("a/one", "1.0.0")),
            ("pre".to_owned(), kept("a/one", "1.0.0")),
            ("gone".to_owned(), kept("c/three", "0.1.0")),
        ];
        let later = later_versions(&offers, &installed);
        let expected: BTreeMap<String, String> =
            [("feishu", "0.2.2"), ("pre", "1.1.0-rc.1")].map(|(name, version)| (name.into(), version.into())).into();
        // `mail` 9.0.0 is in another source: not its own. `pre`: as `source::later` orders it.
        assert_eq!(later, expected);
        assert_eq!(
            source::later("1.1.0-rc.1", "1.0.0"),
            later.contains_key("pre"),
            "the same order as ut plugin update"
        );
        assert!(later_versions(&[], &installed).is_empty(), "nothing offered: nothing later");
        assert!(later_versions(&offers, &[]).is_empty(), "nothing installed from a source: nothing later");
    }

    #[test]
    fn the_sources_are_read_by_themselves_once_a_day_and_tried_again_each_hour() {
        let start = Instant::now();
        let mut sources = Sources::default();
        assert!(sources.due(start), "never read");
        sources.begun_at = Some(start);
        assert!(!sources.due(start + LOOK_EVERY / 2), "a read begun: not begun again");
        assert!(sources.due(start + LOOK_EVERY), "no answer within the hour: tried again");
        sources.read_at = Some(start + Duration::from_secs(5));
        assert!(!sources.due(start + LOOK_EVERY), "read: not again within the day");
        assert!(!sources.due(start + READ_EVERY), "a day after the read began, not after it ended");
        assert!(sources.due(start + Duration::from_secs(5) + READ_EVERY), "a day after the read");
        assert!(!sources.due(start), "a clock before the read: not due, no panic");
    }
}

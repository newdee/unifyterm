//! The plugins of the settings (`[plugins.NAME]`) in the window: the ones that start with it
//! (`background = true`) are kept running on threads of their own, each once on the machine (a
//! lock, as a mailbox's sync); what they tell of comes to the window ([`Plugins::take`]): the count
//! on each one's button in the row of tabs, a note at the window's foot and `on_new` for a new
//! thing, lines for the log. A plugin that ends is started again (`unifyterm_plugin::runtime`).
//! Their views come later: until then a plugin's key, or its button, shows how it is.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use unifyterm_config::Plugin;
use unifyterm_plugin::host::{Host, Open};
use unifyterm_plugin::manifest::Manifest;
use unifyterm_plugin::runtime::{self, Event, Request, Restart, Spec, Stop};
use unifyterm_plugin::types::Color;
use unifyterm_plugin::types::{ChartPoints, InitializeParams, LOG_LINES_MOST, LogEnded, LogLines, Notify};
use unifyterm_plugin::wire::Notice;
use unifyterm_secrets::Keeper;

/// How long a lock held is asked for again before the plugin is taken to run elsewhere: one let go
/// a moment ago (the plugin started again) may still be held by a program just being started.
const LOCK_GRACE: Duration = Duration::from_secs(1);
/// How often a window that does not hold a plugin's lock asks for it again.
const LOCK_AGAIN: Duration = Duration::from_secs(30);
/// How long the window waits, as it closes, for its plugins to end: each is asked to end, given
/// the client's wait, then ended with what it started (its job ended, or a signal: a moment more).
const END_MOST: Duration = Duration::from_secs(unifyterm_plugin::client::END_WAIT.as_secs() + 2);
/// How many of a plugin's last lines the window keeps for the plugins' page.
pub(crate) const LOG_KEPT: usize = 50;

/// How a plugin is, as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    /// Not started with the window: it starts when its view is opened.
    WithItsView,
    Starting,
    Up,
    /// Not running: why, and when it is started again.
    Down {
        why: String,
        again_at: Instant,
    },
    /// Another UnifyTerm window runs it (it holds the machine's lock).
    Elsewhere,
}

/// A plugin, as its button and its notes show it.
#[derive(Debug, Clone)]
pub(crate) struct Shown {
    /// Its name in the settings.
    pub(crate) name: String,
    /// The mark on its button: its own once it has said hello, the name's first letter before.
    pub(crate) icon: String,
    pub(crate) title: String,
    pub(crate) accent: Option<Color>,
    pub(crate) keys: Vec<String>,
    pub(crate) state: State,
    /// What it offers, once it has said hello.
    pub(crate) manifest: Option<Manifest>,
    /// Which run it is: a number the window gives each hello, never the same twice (a view tells a
    /// plugin started again by it, even with the same hello).
    pub(crate) run: u64,
    /// What it last said of itself (`status`).
    status: Option<String>,
    /// The unread count of each of its views.
    counts: BTreeMap<String, u32>,
    on_new: Vec<String>,
    /// What its last hello gave that was left out, and why.
    pub(crate) left_out: Vec<String>,
    /// What it said last on its error output, and why it stopped, the oldest first: the plugins'
    /// page shows them ([`LOG_KEPT`] at most).
    log: VecDeque<String>,
}

impl Shown {
    fn new(name: &str, plugin: &Plugin) -> Self {
        let icon = name.chars().next().map_or_default(|first| first.to_uppercase().collect());
        Self {
            name: name.to_owned(),
            icon,
            title: name.to_owned(),
            accent: None,
            keys: plugin.keys.clone(),
            state: if plugin.background { State::Starting } else { State::WithItsView },
            manifest: None,
            run: 0,
            status: None,
            counts: BTreeMap::new(),
            on_new: plugin.on_new.clone(),
            left_out: Vec::new(),
            log: VecDeque::new(),
        }
    }

    /// What it last said of itself (`status`).
    pub(crate) fn said(&self) -> Option<&str> {
        self.status.as_deref()
    }

    /// Its last lines (error output, and why it stopped), the oldest first.
    pub(crate) fn log(&self) -> impl Iterator<Item = &str> {
        self.log.iter().map(String::as_str)
    }

    /// A line kept for its log, the oldest let go past [`LOG_KEPT`].
    fn keep_line(&mut self, line: String) {
        if self.log.len() == LOG_KEPT {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    /// The count on its button: its views' unread, while it runs.
    pub(crate) fn unread(&self) -> u32 {
        if self.state == State::Up { self.counts.values().sum() } else { 0 }
    }

    /// The unread count of its view `view`, while it runs.
    pub(crate) fn unread_of(&self, view: &str) -> u32 {
        if self.state == State::Up { self.counts.get(view).copied().unwrap_or(0) } else { 0 }
    }

    /// Whether its button is drawn as not running.
    pub(crate) fn faint(&self) -> bool {
        self.state != State::Up
    }

    /// How it is, in a line: in the note its key shows (with its key under it), and on its
    /// button's tip ([`Shown::tip`]).
    pub(crate) fn status(&self, now: Instant) -> String {
        match &self.state {
            State::Up => {
                let said = self.status.as_ref().map_or_default(|said| format!(" · {said}"));
                format!("running · {} unread{said}", self.unread())
            }
            State::Starting => "starting…".to_owned(),
            State::WithItsView => {
                "not started: it starts when its view opens, and views come in a later version".to_owned()
            }
            State::Down { why, again_at } => {
                format!("not running: {why} · started again in {}", wait_text(again_at.saturating_duration_since(now)))
            }
            State::Elsewhere => "runs in another UnifyTerm window: its notes and counts are there".to_owned(),
        }
    }
}

impl Shown {
    /// Its button's tip: what it is, how it is, its key.
    pub(crate) fn tip(&self, now: Instant) -> String {
        let keys = self.keys.first().map_or_default(|key| format!(" · {key}"));
        format!("{} · {}{keys}", self.title, self.status(now))
    }
}

/// A wait as it is said: seconds under two minutes, minutes above.
fn wait_text(wait: Duration) -> String {
    let seconds = wait.as_secs();
    if seconds < 120 { format!("{seconds} s") } else { format!("{} min", seconds.div_ceil(60)) }
}

/// A new thing a plugin told of: for the note at the window's foot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Note {
    pub(crate) name: String,
    pub(crate) icon: String,
    pub(crate) accent: Option<Color>,
    pub(crate) title: String,
    pub(crate) body: String,
}

/// A plugin's view whose items changed (`view/changed`): which items, when it said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Changed {
    pub(crate) plugin: String,
    pub(crate) view: String,
    /// The items that changed; none: any of them.
    pub(crate) items: Option<Vec<String>>,
}

/// What came from the plugins since the window last looked.
#[derive(Debug, Default)]
pub(crate) struct Came {
    /// A button looks otherwise.
    pub(crate) changed: bool,
    /// A plugin said a line on its error output: only the plugins' page shows it.
    pub(crate) logged: bool,
    /// The newest new thing, for the note.
    pub(crate) note: Option<Note>,
    /// The views whose items changed.
    pub(crate) views_changed: Vec<Changed>,
    /// What to open (an address in the browser, a file with the system): a plugin asked, just after
    /// the person ran its action.
    pub(crate) opens: Vec<Open>,
    /// What the plugins said to their open views (a log's lines, a chart's points), in order: the
    /// plugin, and what it said.
    pub(crate) logs: Vec<(String, ViewNotice)>,
}

/// What a plugin says to one of its open views: a log stream's lines or end, a chart's new points.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ViewNotice {
    Lines(LogLines),
    Ended(LogEnded),
    Points(ChartPoints),
}

/// What a plugin's thread tells the window.
enum Told {
    Event(Event),
    Elsewhere,
}

/// A plugin's thread: how it is stopped, how it is asked, and how the window knows it has ended.
struct Running {
    name: String,
    stop: Arc<Stop>,
    asks: Sender<Request>,
    ended: Receiver<()>,
}

/// What every plugin is started with, from the settings: another starts them all again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Given {
    /// `secrets.key_command`: their secrets are opened with it.
    pub(crate) key_command: Vec<String>,
    /// The language they are told (`language.shown`, as [`unifyterm_config::Language::tag`] says it).
    pub(crate) locale: String,
    /// Whether the settings' font draws Nerd Font icons (`host.nerdFont`, 0.36): the window looks
    /// at the font's glyphs ([`crate::nerd_font`]).
    pub(crate) nerd_font: bool,
    /// The settings plugins are told (`host.settings`, [`unifyterm_config::TO_PLUGINS`]).
    pub(crate) settings: serde_json::Map<String, serde_json::Value>,
}

impl Given {
    /// What the settings give every plugin; `nerd_font` as the window found it in their font.
    pub(crate) fn of(config: &unifyterm_config::Config, nerd_font: crate::NerdFont) -> Self {
        Self {
            key_command: config.secrets.key_command.clone(),
            locale: config.language.shown.tag(),
            nerd_font: nerd_font == crate::NerdFont::Drawn,
            settings: config.to_plugins(),
        }
    }
}

/// The window's plugins.
pub(crate) struct Plugins {
    /// Their settings, as they were started with them.
    settings: BTreeMap<String, Plugin>,
    shown: Vec<Shown>,
    told: Receiver<(String, Told)>,
    send: Sender<(String, Told)>,
    running: Vec<Running>,
    data: Option<PathBuf>,
    version: String,
    /// What every plugin is started with, as the running ones were.
    given: Given,
    /// How many hellos the window has had, of all its plugins: each run's number.
    hellos: u64,
    /// The plugins ending to be started again: not started by anything else meanwhile.
    ending: Vec<String>,
}

/// A plugin's run asked to end, to be started again: [`Ending::wait`] waits for it.
pub(crate) struct Ending {
    ended: Receiver<()>,
}

impl Ending {
    /// Waits, [`END_MOST`] at most, for the run to have ended and let go of the machine's lock.
    pub(crate) fn wait(self) {
        let _ = self.ended.recv_timeout(END_MOST);
    }
}

impl Plugins {
    /// The plugins of `plugins`, the ones that start with the window started; `data` is UnifyTerm's
    /// data directory (their folders, their secrets, the machine's locks), `version` this
    /// UnifyTerm's, `given` what each is started with.
    pub(crate) fn start(plugins: &BTreeMap<String, Plugin>, given: &Given, data: Option<&Path>, version: &str) -> Self {
        let (send, told) = mpsc::channel();
        let mut started = Self {
            settings: BTreeMap::new(),
            shown: Vec::new(),
            told,
            send,
            running: Vec::new(),
            data: data.map(Path::to_path_buf),
            version: version.to_owned(),
            given: given.clone(),
            hellos: 0,
            ending: Vec::new(),
        };
        started.update(plugins, given);
        started
    }

    /// The settings' plugins now: one that is new, or whose settings changed, starts (again); one
    /// that is gone, or changed, ends; the others run on as they are, their counts kept. Another
    /// `secrets.key_command`, another language, or another value of a setting they are told,
    /// starts them all again ([`Given`]).
    pub(crate) fn update(&mut self, plugins: &BTreeMap<String, Plugin>, given: &Given) {
        let same_given = self.given == *given;
        self.given = given.clone();
        let kept = |name: &str| same_given && self.settings.get(name).is_some_and(|old| plugins.get(name) == Some(old));
        let ending: Vec<String> = self.settings.keys().filter(|name| !kept(name)).cloned().collect();
        let starting: Vec<String> = plugins.keys().filter(|name| !kept(name)).cloned().collect();
        self.stop_these(&ending);
        let mut shown: Vec<Shown> = Vec::with_capacity(plugins.len());
        for (name, plugin) in plugins {
            if starting.contains(name) {
                shown.push(self.begin(name, plugin));
            } else if let Some(old) = self.shown.iter().find(|one| one.name == *name) {
                shown.push(old.clone());
            }
        }
        self.shown = shown;
        self.settings = plugins.clone();
    }

    /// What every plugin was started with.
    pub(crate) fn given(&self) -> &Given {
        &self.given
    }

    /// The plugin `name` as its button first shows it; started, when it starts with the window.
    fn begin(&mut self, name: &str, plugin: &Plugin) -> Shown {
        let mut one = Shown::new(name, plugin);
        if plugin.background {
            self.launch(name, plugin, &mut one);
        }
        one
    }

    /// What the plugin `name` is greeted with: its folder in `data`, its settings and proxy, and
    /// what every plugin is told ([`Given`]).
    fn params(&self, name: &str, plugin: &Plugin, data: &Path) -> InitializeParams {
        let mut params = InitializeParams::from_host(
            &self.version,
            unifyterm_plugin::folder(data, name),
            plugin.settings_json(),
            &plugin.proxy,
            &self.given.locale,
        );
        params.host.nerd_font = Some(self.given.nerd_font);
        params.host.settings.clone_from(&self.given.settings);
        params
    }

    /// Starts the plugin `name` on a thread of its own (it waits there for the machine's lock).
    fn launch(&mut self, name: &str, plugin: &Plugin, one: &mut Shown) {
        let Some(data) = self.data.clone() else {
            one.state = State::Down { why: "no data directory".into(), again_at: Instant::now() };
            return;
        };
        let params = self.params(name, plugin, &data);
        // Its secrets: sealed in the data directory's, under its name in the settings.
        let secrets = Keeper::at(data.join(unifyterm_secrets::FILE), &self.given.key_command);
        let spec = Spec {
            command: plugin.command.clone(),
            params,
            restart: Restart::default(),
            answer_within: unifyterm_plugin::client::CALL_WAIT,
            act_within: runtime::ACTION_WAIT,
            host: Host::new(name, Some(secrets)),
        };
        match keep(name.to_owned(), spec, data, self.send.clone()) {
            Ok(running) => {
                self.running.push(running);
                one.state = State::Starting;
            }
            Err(error) => log::warn!("plugins.{name}: no thread to run it: {error}"),
        }
    }

    /// Its view is opened: the plugin `name` starts, when it does not run yet (nor is ending to be
    /// started again: [`Plugins::started_again`] starts it then).
    pub(crate) fn open(&mut self, name: &str) {
        if self.running.iter().any(|one| one.name == name) || self.ending.iter().any(|ending| ending == name) {
            return;
        }
        let Some(plugin) = self.settings.get(name).cloned() else { return };
        let Some(at) = self.shown.iter().position(|one| one.name == name) else { return };
        let mut one = self.shown[at].clone();
        self.launch(name, &plugin, &mut one);
        self.shown[at] = one;
    }

    /// The plugin `name` is to be started again: its run is asked to end, and what tells it has
    /// ended is given back, to be waited on away from the window ([`Ending::wait`]); then
    /// [`Plugins::started_again`] starts it. None: it was not running (open it to start it).
    pub(crate) fn end_to_start_again(&mut self, name: &str) -> Option<Ending> {
        let at = self.running.iter().position(|one| one.name == name)?;
        let running = self.running.remove(at);
        running.stop.stop();
        self.ending.push(name.to_owned());
        if let Some(one) = self.shown.iter_mut().find(|one| one.name == name) {
            one.state = State::Starting;
            one.keep_line("started again by you".to_owned());
        }
        Some(Ending { ended: running.ended })
    }

    /// The plugin `name` ended for [`Plugins::end_to_start_again`]: it starts, while the settings
    /// still have it.
    pub(crate) fn started_again(&mut self, name: &str) {
        self.ending.retain(|ending| ending != name);
        // The run that ended told its last before it ended: none of it is of the run to come.
        self.forget_told(&[name.to_owned()]);
        self.open(name);
    }

    /// Where what is asked of the plugin `name` goes, while it is started (its view asks there).
    pub(crate) fn asker(&self, name: &str) -> Option<Sender<Request>> {
        self.running.iter().find(|one| one.name == name).map(|one| one.asks.clone())
    }

    /// The folder of the plugin `name`, where the files it hands over are.
    pub(crate) fn folder(&self, name: &str) -> Option<PathBuf> {
        self.data.as_deref().map(|data| unifyterm_plugin::folder(data, name))
    }
    /// The plugins as their buttons show them, in the settings' order (by name).
    pub(crate) fn shown(&self) -> &[Shown] {
        &self.shown
    }

    /// The plugin `name`.
    pub(crate) fn one(&self, name: &str) -> Option<&Shown> {
        self.shown.iter().find(|one| one.name == name)
    }

    /// Takes what the plugins told since the last time: their buttons change, `on_new` runs for
    /// each new thing, and the newest is given for the note.
    pub(crate) fn take(&mut self, now: Instant) -> Came {
        let mut came = Came::default();
        while let Ok((name, told)) = self.told.try_recv() {
            // One ending to be started again: what it tells is of the run that ends.
            if self.ending.contains(&name) {
                continue;
            }
            let Some(one) = self.shown.iter_mut().find(|one| one.name == name) else { continue };
            match told {
                Told::Elsewhere => came.changed |= set(&mut one.state, State::Elsewhere),
                Told::Event(Event::Up { manifest, left_out }) => {
                    for why in &left_out {
                        log::warn!("plugins.{name}: left out: {why}");
                    }
                    one.left_out = left_out;
                    for clash in unifyterm_plugin::keys::taken_in(&manifest) {
                        log::warn!("plugins.{name}: {clash}, UnifyTerm's key there");
                    }
                    (one.icon, one.title, one.accent) =
                        (manifest.icon.clone(), manifest.title.clone(), manifest.accent);
                    one.manifest = Some(*manifest);
                    self.hellos += 1;
                    one.run = self.hellos;
                    one.counts.clear();
                    one.state = State::Up;
                    came.changed = true;
                }
                Told::Event(Event::Down { again_in: None, .. }) => {}
                Told::Event(Event::Down { why, again_in: Some(wait) }) => {
                    log::warn!("plugins.{name}: not running: {why}; started again in {}", wait_text(wait));
                    one.keep_line(format!("not running: {why}"));
                    one.state = State::Down { why, again_at: now + wait };
                    came.changed = true;
                }
                Told::Event(Event::Log(line)) => {
                    log::info!("plugins.{name}: {line}");
                    one.keep_line(line);
                    came.logged = true;
                }
                Told::Event(Event::Open(open)) => came.opens.push(open),
                Told::Event(Event::Notice(notice)) => match notice {
                    Notice::Badge(badge) => {
                        came.changed |= one.counts.insert(badge.view, badge.count) != Some(badge.count);
                    }
                    Notice::Notify(notify) => {
                        run_on_new(&name, &one.on_new, &notify);
                        came.note = Some(Note {
                            name: name.clone(),
                            icon: one.icon.clone(),
                            accent: one.accent,
                            title: notify.title,
                            body: notify.body,
                        });
                    }
                    Notice::Status(status) => {
                        came.changed |= one.status.as_deref() != Some(status.text.as_str());
                        one.status = Some(status.text);
                    }
                    Notice::ViewChanged(changed) => came.views_changed.push(Changed {
                        plugin: name.clone(),
                        view: changed.view,
                        items: changed.items,
                    }),
                    Notice::LogLines(mut lines) => {
                        if lines.lines.len() > LOG_LINES_MOST {
                            log::warn!(
                                "plugins.{name}: log/lines brought {} lines, more than {LOG_LINES_MOST}; the rest let go",
                                lines.lines.len()
                            );
                            lines.lines.truncate(LOG_LINES_MOST);
                        }
                        came.logs.push((name.clone(), ViewNotice::Lines(lines)));
                    }
                    Notice::LogEnded(ended) => came.logs.push((name.clone(), ViewNotice::Ended(ended))),
                    Notice::ChartPoints(points) => came.logs.push((name.clone(), ViewNotice::Points(points))),
                    // What it offers changed while it runs (checked already): the same run, so its
                    // counts and its streams stay; its view takes the new views, filters and actions.
                    Notice::ManifestChanged(manifest) => {
                        for clash in unifyterm_plugin::keys::taken_in(&manifest) {
                            log::warn!("plugins.{name}: {clash}, UnifyTerm's key there");
                        }
                        (one.icon, one.title, one.accent) =
                            (manifest.icon.clone(), manifest.title.clone(), manifest.accent);
                        one.manifest = Some(*manifest);
                        came.changed = true;
                    }
                    Notice::Log(_) | Notice::Unknown(_) => {}
                },
            }
        }
        came
    }

    /// Stops every plugin: each is asked to end, and given [`END_MOST`] in all, so that none is left
    /// running when the window has closed.
    pub(crate) fn stop(&mut self) {
        let all: Vec<String> = self.running.iter().map(|one| one.name.clone()).collect();
        self.stop_these(&all);
    }

    /// Stops the plugins `names` (those running), [`END_MOST`] in all: when this returns they have
    /// ended, and let go of the machine's locks.
    fn stop_these(&mut self, names: &[String]) {
        let (ending, running): (Vec<Running>, Vec<Running>) =
            self.running.drain(..).partition(|one| names.contains(&one.name));
        self.running = running;
        for one in &ending {
            one.stop.stop();
        }
        let until = Instant::now() + END_MOST;
        for one in ending {
            let _ = one.ended.recv_timeout(until.saturating_duration_since(Instant::now()));
        }
        self.forget_told(names);
    }

    /// What the plugins `names` told after the window last looked is of runs that are over: it
    /// goes, and what the others told is kept, in its order.
    fn forget_told(&mut self, names: &[String]) {
        let left: Vec<(String, Told)> = self.told.try_iter().filter(|(name, _)| !names.contains(name)).collect();
        for kept in left {
            let _ = self.send.send(kept);
        }
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Changes `state` to `new`; whether it changed.
fn set(state: &mut State, new: State) -> bool {
    let changed = *state != new;
    *state = new;
    changed
}

/// Runs the plugin `name`'s `on_new` for `notify`; what goes wrong is said in the log.
fn run_on_new(name: &str, on_new: &[String], notify: &Notify) {
    let words = unifyterm_plugin::hook::words(on_new, name, notify);
    let input = unifyterm_plugin::hook::input(name, notify);
    if let Err(error) = unifyterm_process::hand_off(&words, &input, &format!("plugins.{name}.on_new")) {
        log::warn!("{error}");
    }
}

/// Keeps the plugin `name` running on a thread of its own, once on the machine: it waits for the
/// machine's lock of it (another window may hold it), then runs until stopped.
fn keep(name: String, spec: Spec, data: PathBuf, send: Sender<(String, Told)>) -> std::io::Result<Running> {
    let stop = Arc::new(Stop::default());
    let (done, ended) = mpsc::channel();
    let (asks, asked) = mpsc::channel::<Request>();
    let stopping = Arc::clone(&stop);
    let label = name.clone();
    std::thread::Builder::new().name(format!("plugin {name}")).spawn(move || {
        while !stopping.stopped() {
            match unifyterm_process::Lock::take_within(&data, &format!("plugin-{name}"), LOCK_GRACE) {
                Ok(Some(_held)) => {
                    runtime::run(&spec, &stopping, &asked, &mut |event| {
                        let _ = send.send((name.clone(), Told::Event(event)));
                    });
                    break;
                }
                Ok(None) => {
                    let _ = send.send((name.clone(), Told::Elsewhere));
                    // Another window runs it: what this one asks is answered so.
                    while let Ok(request) = asked.try_recv() {
                        let _ = request.reply.send(Err("it runs in another UnifyTerm window".to_owned()));
                    }
                }
                Err(error) => log::warn!("plugins.{name}: the machine's lock: {error}"),
            }
            if stopping.wait(LOCK_AGAIN) {
                break;
            }
        }
        let _ = done.send(());
    })?;
    Ok(Running { name: label, stop, asks, ended })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> BTreeMap<String, Plugin> {
        unifyterm_config::Config::parse(text).expect("settings").plugins
    }

    #[test]
    fn a_plugin_not_started_with_the_window_says_so_and_runs_nothing() {
        let data = tempfile::tempdir().expect("a folder");
        let plugins = Plugins::start(
            &settings("[plugins.gh]\ncommand = [\"x\"]\nkeys = [\"f9\"]"),
            &Given::default(),
            Some(data.path()),
            "test",
        );
        let gh = plugins.one("gh").expect("shown");
        assert_eq!((gh.icon.as_str(), gh.state.clone(), gh.unread()), ("G", State::WithItsView, 0));
        assert!(gh.status(Instant::now()).contains("starts when its view opens"));
        assert!(plugins.running.is_empty(), "nothing started");
    }

    #[test]
    fn what_a_plugin_tells_changes_its_button_and_a_new_thing_is_a_note() {
        let mut plugins = Plugins::start(
            &settings("[plugins.feishu]\ncommand = [\"x\"]\nkeys = [\"ctrl-alt-f\"]"),
            &Given::default(),
            None,
            "test",
        );
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let manifest: unifyterm_plugin::manifest::Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "feishu", "title": "Feishu", "version": "0.1.0", "icon": "飞", "accent": "cyan",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats"}, {"id": "mentions", "kind": "inbox", "title": "@"}]
        }))
        .expect("a manifest");
        let tell = |told: Told| send.send(("feishu".to_owned(), told)).expect("sent");
        tell(Told::Event(Event::Up { manifest: Box::new(manifest), left_out: vec![] }));
        for (view, count) in [("chats", 2), ("mentions", 1)] {
            tell(Told::Event(Event::Notice(Notice::Badge(unifyterm_plugin::types::Badge {
                view: view.into(),
                count,
            }))));
        }
        let notify =
            Notify { view: "chats".into(), item: Some("c1".into()), title: "Lin".into(), body: "Thursday?".into() };
        tell(Told::Event(Event::Notice(Notice::Notify(notify))));
        let now = Instant::now();
        let came = plugins.take(now);
        let feishu = plugins.one("feishu").expect("shown");
        assert!(came.changed);
        assert_eq!(
            (feishu.icon.as_str(), feishu.accent, feishu.unread()),
            ("飞", Some(Color::Cyan), 3),
            "its views' counts added"
        );
        assert_eq!(
            came.note.map(|note| (note.icon, note.title, note.body)),
            Some(("飞".into(), "Lin".into(), "Thursday?".into()))
        );
        assert_eq!(feishu.status(now), "running · 3 unread", "the note shows its key on a line of its own");
        assert_eq!(feishu.tip(now), "Feishu · running · 3 unread · ctrl-alt-f");
        assert!(!plugins.take(now).changed, "nothing more: nothing changed");

        tell(Told::Event(Event::Down { why: "it ended".into(), again_in: Some(Duration::from_secs(60)) }));
        let came = plugins.take(now);
        let feishu = plugins.one("feishu").expect("shown");
        assert!(came.changed && feishu.faint() && feishu.unread() == 0, "not running: no count");
        assert_eq!(feishu.status(now), "not running: it ended · started again in 60 s");
        tell(Told::Elsewhere);
        assert!(plugins.take(now).changed);
        assert!(plugins.one("feishu").expect("shown").status(now).contains("another UnifyTerm window"));
    }

    #[test]
    fn a_page_a_plugin_was_let_open_is_given_to_the_window_once() {
        let mut plugins =
            Plugins::start(&settings("[plugins.feishu]\ncommand = [\"x\"]"), &Given::default(), None, "test");
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let open = |open: Open| ("feishu".to_owned(), Told::Event(Event::Open(open)));
        send.send(open(Open::Url("https://example.com/a".into()))).expect("sent");
        send.send(open(Open::Path("/a/file.txt".into()))).expect("sent");
        let came = plugins.take(Instant::now());
        assert_eq!(
            came.opens,
            [Open::Url("https://example.com/a".into()), Open::Path("/a/file.txt".into())],
            "in the order asked"
        );
        assert!(!came.changed && came.note.is_none(), "nothing else changes");
        assert!(plugins.take(Instant::now()).opens.is_empty(), "given once");
    }

    #[test]
    fn each_hello_is_a_run_of_its_own_even_with_the_same_hello_and_after_new_settings() {
        let mut plugins =
            Plugins::start(&settings("[plugins.docker]\ncommand = [\"x\"]"), &Given::default(), None, "test");
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "docker", "title": "Docker", "version": "0.1.0"
        }))
        .expect("a manifest");
        let hello = |manifest: &Manifest| {
            send.send((
                "docker".to_owned(),
                Told::Event(Event::Up { manifest: Box::new(manifest.clone()), left_out: vec![] }),
            ))
            .expect("sent");
        };
        hello(&manifest);
        plugins.take(Instant::now());
        let first = plugins.one("docker").expect("shown").run;
        hello(&manifest);
        plugins.take(Instant::now());
        let second = plugins.one("docker").expect("shown").run;
        assert!(second > first, "the same hello again: another run ({first}, {second})");
        plugins.update(&settings("[plugins.docker]\ncommand = [\"y\"]"), &Given::default());
        hello(&manifest);
        plugins.take(Instant::now());
        let third = plugins.one("docker").expect("shown").run;
        assert!(third > second, "made anew by new settings: still a number not had before ({second}, {third})");
    }

    #[test]
    fn a_log_s_lines_and_its_end_are_given_to_the_window_in_order_and_too_many_lines_are_cut() {
        let mut plugins =
            Plugins::start(&settings("[plugins.docker]\ncommand = [\"x\"]"), &Given::default(), None, "test");
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let line = |n: usize| unifyterm_plugin::types::LogLine { text: format!("line {n}"), ..Default::default() };
        let lines = |count: usize| LogLines { stream: "s1".into(), lines: (0..count).map(line).collect() };
        let tell = |notice: Notice| send.send(("docker".to_owned(), Told::Event(Event::Notice(notice)))).expect("sent");
        tell(Notice::LogLines(lines(2)));
        tell(Notice::LogLines(lines(LOG_LINES_MOST + 5)));
        tell(Notice::LogEnded(LogEnded { stream: "s1".into(), why: "exit 137".into() }));
        tell(Notice::ChartPoints(ChartPoints {
            view: "cpu".into(),
            series: vec![unifyterm_plugin::types::SeriesPoints { id: "a".into(), points: vec![[1., 0.5]; 3] }],
        }));
        let came = plugins.take(Instant::now());
        let told: Vec<(String, usize)> = came
            .logs
            .iter()
            .map(|(name, notice)| match notice {
                ViewNotice::Lines(lines) => (name.clone(), lines.lines.len()),
                ViewNotice::Ended(_) => (name.clone(), 0),
                ViewNotice::Points(points) => (name.clone(), 100 + points.series[0].points.len()),
            })
            .collect();
        assert_eq!(
            told,
            [
                ("docker".to_owned(), 2),
                ("docker".to_owned(), LOG_LINES_MOST),
                ("docker".to_owned(), 0),
                ("docker".to_owned(), 103)
            ],
            "in order; the second cut to the most a message may bring"
        );
        assert!(!came.changed && came.note.is_none(), "a log changes no button");
        assert!(plugins.take(Instant::now()).logs.is_empty(), "given once");
    }

    #[test]
    fn a_new_thing_runs_on_new_with_the_placeholders_filled() {
        let folder = tempfile::tempdir().expect("a folder");
        let out = folder.path().join("told");
        let on_new = if cfg!(windows) {
            format!("[\"cmd\", \"/c\", \"echo {{title}}: {{body}} > {}\"]", out.display()).replace('\\', "\\\\")
        } else {
            format!("[\"sh\", \"-c\", \"echo '{{title}}: {{body}}' > '{}'\"]", out.display())
        };
        let text = format!("[plugins.feishu]\ncommand = [\"x\"]\non_new = {on_new}");
        let mut plugins = Plugins::start(&settings(&text), &Given::default(), None, "test");
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let notify = Notify { view: "chats".into(), item: None, title: "Lin".into(), body: "Thursday".into() };
        send.send(("feishu".to_owned(), Told::Event(Event::Notice(Notice::Notify(notify))))).expect("sent");
        assert!(plugins.take(Instant::now()).note.is_some());
        let until = Instant::now() + Duration::from_secs(10);
        while !std::fs::read_to_string(&out).is_ok_and(|said| said.contains("Lin")) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(std::fs::read_to_string(&out).expect("on_new ran").trim(), "Lin: Thursday");
    }

    #[test]
    fn a_plugin_runs_in_one_window_and_another_says_where_it_is() {
        let data = tempfile::tempdir().expect("a folder");
        // A program that is not there: the first window holds the lock all the same, and tries again.
        let text = "[plugins.feishu]\ncommand = [\"unifyterm-no-such-plugin\"]\nbackground = true";
        let mut first = Plugins::start(&settings(text), &Given::default(), Some(data.path()), "test");
        let mut second = Plugins::start(&settings(text), &Given::default(), Some(data.path()), "test");
        // Which window takes it first is the threads' race: one of them runs it, the other says so.
        let state = |plugins: &Plugins| plugins.one("feishu").expect("shown").state.clone();
        let settled = |first: &Plugins, second: &Plugins| {
            let (one, other) = (state(first), state(second));
            (matches!(one, State::Down { .. }) && other == State::Elsewhere)
                || (one == State::Elsewhere && matches!(other, State::Down { .. }))
        };
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until && !settled(&first, &second) {
            first.take(Instant::now());
            second.take(Instant::now());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(settled(&first, &second), "{:?} and {:?}", state(&first), state(&second));
        let started = Instant::now();
        first.stop();
        second.stop();
        assert!(started.elapsed() < Duration::from_secs(2), "both stopped at once: {:?}", started.elapsed());
        // Stopped means ended: the lock is free at once, for the plugins started again with new settings.
        let free = unifyterm_process::Lock::take(data.path(), "plugin-feishu").expect("asked");
        assert!(free.is_some(), "the machine's lock was let go before stop returned");
    }

    /// A plugin of the fewest words: it answers the hello and then runs on, reading nothing.
    fn tiny_plugin(folder: &Path) -> String {
        let hello =
            r#"{"jsonrpc":"2.0","id":1,"result":{"protocol":1,"name":"tiny","title":"Tiny","version":"0","icon":"T"}}"#;
        let (file, text) = if cfg!(windows) {
            ("tiny.cmd", format!("@echo {hello}\r\n@ping -n 30 127.0.0.1 >nul\r\n"))
        } else {
            ("tiny.sh", format!("#!/bin/sh\nprintf '%s\\n' '{hello}'\nsleep 30\n"))
        };
        let path = folder.join(file);
        std::fs::write(&path, text).expect("written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("runnable");
        }
        path.display().to_string().replace('\\', "\\\\")
    }

    #[test]
    fn a_window_s_plugins_have_ended_when_stop_returns() {
        let data = tempfile::tempdir().expect("a folder");
        let text = format!("[plugins.tiny]\ncommand = [\"{}\"]\nbackground = true", tiny_plugin(data.path()));
        let mut plugins = Plugins::start(&settings(&text), &Given::default(), Some(data.path()), "test");
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until && plugins.one("tiny").is_some_and(|one| one.state != State::Up) {
            plugins.take(Instant::now());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(plugins.one("tiny").map(|one| one.state.clone()), Some(State::Up), "it said hello");
        plugins.stop();
        // It was asked to end, did not, and was ended: only then is the machine's lock let go.
        let free = unifyterm_process::Lock::take(data.path(), "plugin-tiny").expect("asked");
        assert!(free.is_some(), "stop returned before the plugin had ended");
    }

    /// The run of `name` as its stop: held, it cannot be freed and its place given to a new run's,
    /// so that being the same one is told by `Arc::ptr_eq`.
    fn stop_of(plugins: &Plugins, name: &str) -> Option<Arc<Stop>> {
        plugins.running.iter().find(|one| one.name == name).map(|one| Arc::clone(&one.stop))
    }

    #[test]
    fn new_settings_start_and_end_only_the_plugins_that_changed() {
        let data = tempfile::tempdir().expect("a folder");
        let tiny = tiny_plugin(data.path());
        let both = format!(
            "[plugins.a]\ncommand = [\"{tiny}\"]\nbackground = true\n[plugins.b]\ncommand = [\"{tiny}\"]\nbackground = true"
        );
        let mut plugins = Plugins::start(&settings(&both), &Given::default(), Some(data.path()), "test");
        let up = |plugins: &mut Plugins, names: &[&str]| {
            let until = Instant::now() + Duration::from_secs(10);
            while Instant::now() < until
                && !names.iter().all(|name| plugins.one(name).is_some_and(|one| one.state == State::Up))
            {
                plugins.take(Instant::now());
                std::thread::sleep(Duration::from_millis(50));
            }
            names.iter().all(|name| plugins.one(name).is_some_and(|one| one.state == State::Up))
        };
        assert!(up(&mut plugins, &["a", "b"]), "both said hello");
        let a_run = stop_of(&plugins, "a").expect("a runs");
        // b changes (a key), c is new, a stays as it is.
        let changed = format!("{both}\nkeys = [\"f9\"]\n[plugins.c]\ncommand = [\"{tiny}\"]");
        plugins.update(&settings(&changed), &Given::default());
        assert!(stop_of(&plugins, "a").is_some_and(|now| Arc::ptr_eq(&now, &a_run)) && !a_run.stopped(), "a runs on");
        assert_eq!(plugins.one("a").map(|one| one.state.clone()), Some(State::Up), "and is shown as it was");
        assert_eq!(plugins.one("b").map(|one| one.state.clone()), Some(State::Starting), "b starts again");
        assert_eq!(plugins.one("c").map(|one| one.state.clone()), Some(State::WithItsView), "c is shown");
        assert!(up(&mut plugins, &["a", "b"]), "b is up again");
        plugins.update(
            &settings(&format!("[plugins.b]\ncommand = [\"{tiny}\"]\nbackground = true\nkeys = [\"f9\"]")),
            &Given::default(),
        );
        assert_eq!(plugins.shown().iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["b"], "a and c are gone");
        assert!(unifyterm_process::Lock::take(data.path(), "plugin-a").expect("asked").is_some(), "a has ended");
        assert_eq!(plugins.running.len(), 1);
    }

    #[test]
    fn a_plugin_is_greeted_with_what_every_plugin_is_told() {
        let config = unifyterm_config::Config::parse("[markdown]\ntheme = \"night\"\n[language]\nshown = \"zh\"")
            .expect("settings");
        let given = Given::of(&config, crate::NerdFont::Drawn);
        assert_eq!(given.settings, config.to_plugins(), "the settings plugins are told");
        let plugins = Plugins::start(&BTreeMap::new(), &given, None, "test");
        let params = plugins.params("a", &Plugin::default(), Path::new("data"));
        assert_eq!(params.host.settings["markdown.theme"], serde_json::json!("night"));
        assert_eq!(params.host.nerd_font, Some(true));
        assert_eq!(params.locale, given.locale);
    }

    #[test]
    fn another_language_starts_every_plugin_again_and_the_same_one_none() {
        let data = tempfile::tempdir().expect("a folder");
        let tiny = tiny_plugin(data.path());
        let text = format!("[plugins.a]\ncommand = [\"{tiny}\"]\nbackground = true");
        let english =
            Given { key_command: vec![], locale: "en".into(), nerd_font: false, settings: serde_json::Map::new() };
        let mut plugins = Plugins::start(&settings(&text), &english, Some(data.path()), "test");
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until && plugins.one("a").is_some_and(|one| one.state != State::Up) {
            plugins.take(Instant::now());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(plugins.one("a").map(|one| one.state.clone()), Some(State::Up));
        let first = stop_of(&plugins, "a").expect("a runs");
        plugins.update(&settings(&text), &english);
        assert!(stop_of(&plugins, "a").is_some_and(|now| Arc::ptr_eq(&now, &first)), "the same: runs on");
        assert!(!first.stopped());
        plugins.update(&settings(&text), &Given { locale: "zh-CN".into(), ..english.clone() });
        assert!(first.stopped(), "another language: the run is ended");
        assert!(stop_of(&plugins, "a").is_some_and(|now| !Arc::ptr_eq(&now, &first)), "and started again");
        assert_eq!(plugins.one("a").map(|one| one.state.clone()), Some(State::Starting));
        assert_eq!(plugins.given.locale, "zh-CN");
        let first = stop_of(&plugins, "a").expect("a runs");
        plugins.update(&settings(&text), &Given { locale: "zh-CN".into(), nerd_font: true, ..english.clone() });
        assert!(first.stopped(), "a font with Nerd Font icons now: the run is ended, to be told so");
        let first = stop_of(&plugins, "a").expect("a runs");
        let told = unifyterm_config::Config::parse("[markdown]\ntheme = \"book\"").expect("settings").to_plugins();
        let book = Given { locale: "zh-CN".into(), nerd_font: true, settings: told, ..english.clone() };
        plugins.update(&settings(&text), &book);
        assert!(first.stopped(), "another Markdown theme: the run is ended, to be told it");
        let first = stop_of(&plugins, "a").expect("a runs");
        plugins.update(&settings(&text), &book);
        assert!(!first.stopped(), "the same settings again: runs on");
        plugins.stop();
    }

    #[test]
    fn a_plugin_started_again_is_a_new_run_and_one_ending_is_not_started_meanwhile() {
        let data = tempfile::tempdir().expect("a folder");
        let text = format!("[plugins.tiny]\ncommand = [\"{}\"]\nbackground = true", tiny_plugin(data.path()));
        let mut plugins = Plugins::start(&settings(&text), &Given::default(), Some(data.path()), "test");
        let up = |plugins: &mut Plugins| {
            let until = Instant::now() + Duration::from_secs(10);
            while Instant::now() < until && plugins.one("tiny").is_some_and(|one| one.state != State::Up) {
                plugins.take(Instant::now());
                std::thread::sleep(Duration::from_millis(50));
            }
            plugins.one("tiny").map(|one| (one.state.clone(), one.run))
        };
        let (state, first_run) = up(&mut plugins).expect("shown");
        assert_eq!(state, State::Up, "it said hello");
        let ending = plugins.end_to_start_again("tiny").expect("it was running");
        assert_eq!(plugins.one("tiny").map(|one| one.state.clone()), Some(State::Starting));
        assert!(plugins.running.is_empty(), "its run is no longer the window's");
        plugins.open("tiny");
        assert!(plugins.running.is_empty(), "its view opened meanwhile does not start a second run");
        assert!(plugins.end_to_start_again("tiny").is_none(), "not running: nothing to end");
        // What the run that ends tells, read while it ends or left for after: none of it counts.
        let of_the_old_run =
            || Told::Event(Event::Down { why: "of the old run".into(), again_in: Some(Duration::from_secs(5)) });
        plugins.send.send(("tiny".to_owned(), of_the_old_run())).expect("sent");
        assert!(!plugins.take(Instant::now()).changed, "read while it ends");
        assert_eq!(plugins.one("tiny").map(|one| one.state.clone()), Some(State::Starting));
        ending.wait();
        plugins.send.send(("tiny".to_owned(), of_the_old_run())).expect("sent");
        assert!(
            unifyterm_process::Lock::take(data.path(), "plugin-tiny").expect("asked").is_some(),
            "ended: the machine's lock is free before it starts again"
        );
        plugins.started_again("tiny");
        assert_eq!(plugins.running.len(), 1, "started");
        let (state, run) = up(&mut plugins).expect("shown");
        assert_eq!(state, State::Up, "it said hello again");
        assert!(run > first_run, "a new run: {run} after {first_run}");
        assert_eq!(
            plugins.one("tiny").and_then(|one| one.log().last().map(str::to_owned)).as_deref(),
            Some("started again by you")
        );
        plugins.stop();
    }

    #[test]
    fn a_plugin_s_last_lines_and_what_it_left_out_are_kept_for_the_plugins_page() {
        let mut plugins =
            Plugins::start(&settings("[plugins.feishu]\ncommand = [\"x\"]"), &Given::default(), None, "test");
        let (send, told) = mpsc::channel();
        plugins.told = told;
        let tell = |told: Told| send.send(("feishu".to_owned(), told)).expect("sent");
        let manifest: unifyterm_plugin::manifest::Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "feishu", "title": "Feishu", "version": "0.1.0"
        }))
        .expect("a manifest");
        tell(Told::Event(Event::Up { manifest: Box::new(manifest), left_out: vec!["a view: no title".into()] }));
        for line in 0..LOG_KEPT + 2 {
            tell(Told::Event(Event::Log(format!("line {line}"))));
        }
        let came = plugins.take(Instant::now());
        assert!(came.changed && came.logged);
        let feishu = plugins.one("feishu").expect("shown");
        assert_eq!(feishu.left_out, ["a view: no title"]);
        let log: Vec<&str> = feishu.log().collect();
        assert_eq!(log.len(), LOG_KEPT, "the oldest let go");
        assert_eq!((log[0], log[LOG_KEPT - 1]), ("line 2", format!("line {}", LOG_KEPT + 1).as_str()));
        tell(Told::Event(Event::Log("one more".into())));
        let came = plugins.take(Instant::now());
        assert!(came.logged && !came.changed, "a line alone changes no button");
        tell(Told::Event(Event::Down { why: "gone".into(), again_in: Some(Duration::from_secs(5)) }));
        plugins.take(Instant::now());
        assert_eq!(plugins.one("feishu").and_then(|one| one.log().last()), Some("not running: gone"));
    }

    #[test]
    fn waits_are_said_in_seconds_then_minutes() {
        assert_eq!(wait_text(Duration::from_secs(30)), "30 s");
        assert_eq!(wait_text(Duration::from_secs(119)), "119 s");
        assert_eq!(wait_text(Duration::from_secs(120)), "2 min");
        assert_eq!(wait_text(Duration::from_secs(600)), "10 min");
    }
}

//! UnifyTerm: one terminal for Windows, macOS and Linux. The window and its
//! tabs are here; a tab's view is in `terminal`, its screen and pty in
//! `session`.

// A release build on Windows is a window program: no console opens with it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agents;
mod art;
mod boxdraw;
mod calm;
mod candidates;
mod config;
#[cfg(windows)]
mod console_focus;
mod corners;
mod follow;
mod frame;
mod graphics;
mod helper;
mod inbox;
mod keys;
mod lights;
mod link;
mod logging;
mod mailbox;
mod marks;
mod motion;
mod pictures;
mod plugin_panel;
mod plugin_side;
mod plugin_view;
mod plugins;
mod powerline;
mod prompt;
mod recorder;
mod session;
mod shell;
mod shine;
mod terminal;
mod theme;
mod update;
mod workspace_panel;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnimationExt, App, Bounds, ClipboardItem, Context, Entity, FontWeight, Hsla, KeyBinding, MouseButton,
    MouseMoveEvent, Pixels, Point, SharedString, Subscription, TitlebarOptions, Window, WindowBackgroundAppearance,
    WindowBounds, WindowControlArea, WindowOptions, actions, div, point, prelude::*, px, rgb, size,
};

use config::Config;
use lights::Lights;
use shell::{Commands, Hooks};
use terminal::{Backdrop, Settings, TerminalEvent, TerminalView};

actions!(
    unifyterm,
    [
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        Copy,
        Paste,
        SelectAll,
        ToggleAgents,
        ToggleFullScreen,
        ToggleTabBar,
        Explain,
        ToggleMail,
        AddMail,
        ToggleSide,
        TogglePanel
    ]
);

/// A plugin's key (`[plugins.NAME] keys`: the plugin; a view's key: that view).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = unifyterm, no_json)]
struct ShowPlugin {
    name: String,
    view: Option<String>,
}

const APP_NAME: &str = "UnifyTerm";
const WINDOW_SIZE: (f32, f32) = (960., 620.);
/// The row of tabs, and a tab in it: as the preview page (demo/appearance.html)
/// draws them, but for the row's height, which is 54 there. The row is the
/// window's title bar too, and that much would be taken from the text.
const TAB_BAR_HEIGHT: f32 = 46.;
const TAB_HEIGHT: f32 = 36.;
const TAB_LEAST_WIDTH: f32 = 112.;
/// The short line under the tab in use: how wide, how thick.
const TAB_MARK: (f32, f32) = (30., 2.);
/// A command that ran this long and ended in a tab not in use marks that tab with a dot (milliseconds),
/// which pulses this slowly, this wide (pixels).
const LONG_COMMAND_MS: i64 = 10_000;
const ENDED_PULSE: Duration = Duration::from_millis(1400);
const ENDED_DOT: f32 = 7.;
/// The sign before a tab's name.
const TAB_SIGN: &str = "›_";
/// A tab's close button and the new-tab button: each one's width and height.
const TAB_CLOSE: (f32, f32) = (25., 26.);
const TAB_ADD: (f32, f32) = (30., 32.);
/// With `window.tab_bar = "auto-hide"`: the row comes when the pointer has
/// been this near the window's top edge for this long. Windows keeps the top
/// 4 pixels of a window that is not maximized for sizing it, and tells the
/// window nothing of the pointer there: the edge is wider than that.
const BAR_EDGE: f32 = 10.;
const BAR_DWELL: Duration = Duration::from_millis(150);
/// It goes when the pointer is this far below it.
const BAR_LEAVE: f32 = 12.;
/// How long it shows after a tab was opened, closed or gone to.
const BAR_PEEK: Duration = Duration::from_millis(1500);
/// Room at the left of the tabs for macOS's three window buttons, and where they sit.
const TRAFFIC_LIGHTS_WIDTH: f32 = 76.;
const TRAFFIC_LIGHTS_AT: (f32, f32) = (13., 17.);
/// One of the window buttons UnifyTerm draws on Windows (minimize, maximize, close).
const WINDOW_BUTTON_WIDTH: f32 = 46.;
/// The face Windows keeps its window buttons' glyphs in (10 and 11 both have it).
const WINDOW_GLYPHS: &str = "Segoe MDL2 Assets";
/// The close button under the pointer: Windows' own red, with white on it.
const CLOSE_RED: u32 = 0x00c4_2b1c;
const CLOSE_WHITE: u32 = 0x00ff_ffff;
/// The agents' sidebar, in pixels: its width, and its heading's height.
const SIDEBAR_WIDTH: f32 = 268.;
const SIDEBAR_HEAD: f32 = 56.;
/// The theme's picture at the sidebar's foot: its height, and how far down
/// it the sidebar's own color fades out over it (as on the preview page).
const SIDEBAR_PICTURE: f32 = 180.;
const SIDEBAR_PICTURE_FADE: f32 = 0.54;
/// A window lower than this has no room for the picture beside the agents' cards.
const SIDEBAR_PICTURE_FROM: f32 = 480.;
/// How often the mailbox's file is looked at for new mail and what was read.
const MAIL_LOOK: Duration = Duration::from_millis(1500);
/// How long the note of new mail, or of a plugin's new thing, stays.
const MAIL_NOTE: Duration = Duration::from_secs(6);
/// How often what the plugins told is taken.
const PLUGINS_LOOK: Duration = Duration::from_millis(250);
/// How often the settings file is looked at for a change.
const SETTINGS_LOOK: Duration = Duration::from_millis(500);
/// The longest title a tab shows, in characters.
const TAB_TITLE_CHARS: usize = 28;
const USAGE: &str = "usage: unifyterm [--config FILE] [--cwd DIRECTORY] [-e PROGRAM [ARGS...]]
       unifyterm --replay FILE [--size COLUMNSxLINES]

  --config FILE        read settings from FILE, not the default config.toml
  --cwd DIRECTORY      start the tabs in DIRECTORY, not in your home directory
  -e PROGRAM [ARGS...] run PROGRAM in the first tab, not the shell
  --replay FILE        print the screen that FILE's bytes draw, and leave:
                       FILE is what a program printed, as UNIFYTERM_RAW_LOG saves it
  --size CxL           the replay's screen size (default 100x30)
  -V, --version        print the version
  -h, --help           print this text

Environment:
  UNIFYTERM_DATA_DIR    keep UnifyTerm's data (command links, start scripts, history,
                       log) in this directory instead of the system's one
  UNIFYTERM_RAW_LOG     a file to append every byte the first tab's program prints to;
                       later tabs write to the name with .2, .3 added";

/// The replay's screen size when `--size` is not given.
const REPLAY_SIZE: (u16, u16) = (100, 30);
/// History kept by a replay's screen: none, it prints the last screen only.
const REPLAY_HISTORY: usize = 0;

/// `unifyterm 0.1.0 (c5a6513)`: the version and the commit it was built from.
fn version() -> String {
    format!("{APP_NAME} {} ({})", env!("CARGO_PKG_VERSION"), env!("UNIFYTERM_COMMIT"))
}

/// What the command line asked for.
#[derive(Debug, PartialEq, Default)]
struct Args {
    config: Option<PathBuf>,
    /// The first tab's program and its arguments.
    command: Option<(String, Vec<String>)>,
    /// The directory the tabs start in, when one was asked for.
    cwd: Option<PathBuf>,
    /// A file of terminal output to draw and print, with no window.
    replay: Option<PathBuf>,
    /// The replay's screen size as (columns, lines).
    size: Option<(u16, u16)>,
}

/// `100x30` as (100, 30). Neither may be 0.
fn parse_size(text: &str) -> Option<(u16, u16)> {
    let (columns, lines) = text.split_once('x')?;
    let (columns, lines) = (columns.parse::<u16>().ok()?, lines.parse::<u16>().ok()?);
    (columns > 0 && lines > 0).then_some((columns, lines))
}

/// The screen that the bytes in `file` draw, as text.
fn replay(file: &std::path::Path, (columns, lines): (u16, u16)) -> anyhow::Result<String> {
    use anyhow::Context as _;
    let bytes = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
    let mut screen = session::Screen::new(columns, lines, REPLAY_HISTORY, theme::Theme::default(), None);
    screen.feed(&bytes);
    Ok(screen.text())
}

/// What to do instead of opening a window.
#[derive(Debug, PartialEq)]
enum Early {
    /// Print this and leave with success.
    Print(String),
    /// Print this to stderr and leave with failure.
    Usage(String),
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, Early> {
    let mut parsed = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(Early::Print(USAGE.into())),
            "-V" | "--version" => return Err(Early::Print(version())),
            "--config" => {
                let file = args.next().ok_or_else(|| Early::Usage("--config needs a file".into()))?;
                parsed.config = Some(file.into());
            }
            "--cwd" => {
                let directory = args.next().ok_or_else(|| Early::Usage("--cwd needs a directory".into()))?;
                parsed.cwd = Some(directory.into());
            }
            "--replay" => {
                let file = args.next().ok_or_else(|| Early::Usage("--replay needs a file".into()))?;
                parsed.replay = Some(file.into());
            }
            "--size" => {
                let size = args.next().ok_or_else(|| Early::Usage("--size needs a size like 100x30".into()))?;
                parsed.size = Some(
                    parse_size(&size).ok_or_else(|| Early::Usage(format!("--size {size}: not a size like 100x30")))?,
                );
            }
            "-e" => {
                let program = args.next().ok_or_else(|| Early::Usage("-e needs a program".into()))?;
                parsed.command = Some((program, args.by_ref().collect()));
            }
            other => return Err(Early::Usage(format!("unknown argument: {other}"))),
        }
    }
    Ok(parsed)
}

/// The directory the tabs' programs start in: the one `--cwd` names, else
/// the home directory.
///
/// A terminal is where work starts. It is opened from the Dock, the Start
/// menu or a launcher far more often than from another shell, and the
/// directory such a start leaves it in (`/` from the Finder, its own folder
/// from a Windows shortcut) is nobody's choice: so that directory is not
/// used, on any system. The current directory is only the last resort, for
/// an account with no home directory.
fn tab_directory(asked: Option<&std::path::Path>, home: Option<PathBuf>) -> Result<PathBuf, String> {
    let Some(asked) = asked else {
        return home
            .filter(|home| home.is_dir())
            .or_else(|| std::env::current_dir().ok())
            .ok_or_else(|| "no home directory and no current directory to start in".to_owned());
    };
    let directory = std::path::absolute(asked).map_err(|error| format!("--cwd {}: {error}", asked.display()))?;
    if directory.is_dir() { Ok(directory) } else { Err(format!("--cwd {}: not a directory", asked.display())) }
}

/// The settings file the window reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SettingsFile {
    path: PathBuf,
    /// Named with `--config`: the shells are told, so that `ut setting` changes this file.
    asked: Asked,
}

/// Whether the settings file is the default one or one `--config` named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Default,
    WithConfig,
}

/// What tells one state of a file from the next: when it was written, and its size.
/// `None` for a file that is not there.
fn stamp(path: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// What is above the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TitleBar {
    /// The row of tabs is the title bar: the window is moved by it, and on
    /// Windows it holds the window's three buttons (macOS keeps its own).
    Tabs,
    /// The system's title bar, with the row of tabs under it.
    System,
}

impl TitleBar {
    /// The tabs, where GPUI can take the system's bar away (Windows, macOS)
    /// and the settings do not ask for it. Elsewhere the window manager
    /// draws the bar and the borders, and a window without them could not
    /// be moved or sized.
    const fn choose(config: &config::WindowConfig) -> Self {
        if cfg!(any(target_os = "windows", target_os = "macos")) && !config.system_title_bar {
            Self::Tabs
        } else {
            Self::System
        }
    }
}

struct Tab {
    view: Entity<TerminalView>,
    /// What the tab is called until its program sets a title.
    name: String,
    _events: Subscription,
    /// A long command ended here while another tab was in use: a pulsing dot in its color, until
    /// the tab is chosen (`effects.command_flash`).
    ended: Option<motion::Outcome>,
}

struct Workspace {
    tabs: Vec<Tab>,
    active: usize,
    settings: Arc<Settings>,
    /// UnifyTerm's commands, when the settings have them on and they could be made ready.
    commands: Option<Commands>,
    /// The history file's keeper, when the settings have the history on and the file opened.
    recorder: Option<recorder::Recorder>,
    /// The shells' hooks: with the history on.
    hooks: Option<Hooks>,
    /// Where each tab's program starts (see [`tab_directory`]).
    directory: PathBuf,
    /// The settings file, when `--config` named it: the tabs' shells are told (see [`Workspace::start`]).
    named_settings: Option<PathBuf>,
    /// The folder of the user's own themes: `themes` beside the settings file.
    themes: Option<PathBuf>,
    title_bar: TitleBar,
    /// Help with commands: the local fix always, a model's help when the settings name one.
    helper: Arc<helper::Helper>,
    sidebar: Sidebar,
    /// A newer UnifyTerm, named in the row of tabs (`updates.check`).
    newer: Option<update::Newer>,
    bar: Bar,
    /// What the system was last told of the window: that what is behind it shows through, or not.
    behind: Behind,
    /// Where the look's pictures are, and the pictures: the one at the foot
    /// of the sidebar, and the wallpaper behind the text.
    pictures_at: config::Pictures,
    picture: Option<Arc<gpui::Image>>,
    wallpaper: Option<Arc<gpui::Image>>,
    pictures: art::Shown,
    wallpapers: art::Shown,
    corners_told: CornersTold,
    /// Whether the system's three buttons show (macOS; see [`lights`]).
    lights: Lights,
    mail: Mail,
    /// What shows in place of the active tab's terminal.
    in_place: InPlace,
    plugins: plugins::Plugins,
    /// The plugin's view opened last, kept while another thing shows.
    plugin_view: Option<PluginShown>,
    /// The view of a plugin taken out of the settings was closed: the terminal takes the keys
    /// when the window is next drawn (nothing else that closes it has the window at hand).
    keys_to_terminal: bool,
    /// The note at the window's foot, and when it was put up: a new mail, a plugin's new thing.
    note: Option<(Note, std::time::Instant)>,
    /// What agents sent (`agents-sent.jsonl`), as far as the window has told of it.
    agents_sent: AgentsSent,
    /// The plugins' column at the terminal's right, and whether it shows.
    side: Entity<plugin_side::PluginSide>,
    side_shown: bool,
    _side_events: Subscription,
    /// The plugins' page (`keys.plugins`), and what the sources offer as last read.
    panel: Entity<plugin_panel::PluginPanel>,
    _panel_events: Subscription,
    sources: workspace_panel::Sources,
    /// What the panel has going in the background (downloads, greetings, sources read), and the
    /// installs held for the person to look at.
    jobs: workspace_panel::Jobs,
    /// The keys of the plugins' views as last bound.
    view_keys_bound: Vec<unifyterm_config::ViewKey>,
    /// The settings file, which the panel changes.
    settings_path: Option<PathBuf>,
}

/// What agents sent, read from the journal each `ut mcp` writes: looked at when the file
/// changes; only what came after the window opened is told of.
struct AgentsSent {
    journal: Option<unifyterm_plugin::sent::Journal>,
    changed: Option<std::time::SystemTime>,
    told_until: i64,
}

impl AgentsSent {
    fn from_now(data: Option<&std::path::Path>) -> Self {
        let journal = data.map(unifyterm_plugin::sent::Journal::at);
        let changed = journal.as_ref().and_then(|journal| std::fs::metadata(journal.path()).ok()?.modified().ok());
        Self { journal, changed, told_until: unifyterm_history::now_ms() }
    }

    /// The newest sent since the last time, when the journal changed.
    fn newer(&mut self) -> Option<unifyterm_plugin::sent::Sent> {
        let journal = self.journal.as_ref()?;
        let changed = std::fs::metadata(journal.path()).ok()?.modified().ok()?;
        if self.changed == Some(changed) {
            return None;
        }
        self.changed = Some(changed);
        let newest =
            journal.all().into_iter().filter(|sent| sent.at_ms > self.told_until).max_by_key(|sent| sent.at_ms)?;
        self.told_until = newest.at_ms;
        Some(newest)
    }
}

/// A plugin's view: it shows while [`InPlace::Plugin`] is what shows.
struct PluginShown {
    view: Entity<plugin_view::PluginView>,
    _events: Subscription,
}

/// What shows in place of the active tab's terminal: one thing at a time. Choosing a tab shows
/// its terminal again; the tab's name says what shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InPlace {
    Terminal,
    Mail,
    /// The plugin's view kept in [`Workspace::plugin_view`].
    Plugin,
    /// The plugins' page.
    Plugins,
}

/// What the note at the window's foot tells of.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Note {
    /// A new mail: its conversation, who, what.
    Mail { thread: i64, who: String, subject: String },
    /// A plugin's new thing, or how a plugin is (its key or its button was pressed).
    Plugin(plugins::Note),
    /// An agent sent something, where the person lets it (`agents = "send"`).
    Agent(unifyterm_plugin::sent::Sent),
}

/// The mail: the view (it shows while [`InPlace::Mail`] is what shows), the sync, and what the
/// row of tabs says of it.
struct Mail {
    view: Entity<mailbox::MailView>,
    /// The syncs running for this window: one for each mailbox.
    sync: Vec<Arc<unifyterm_mail::Stopper>>,
    unread: usize,
    /// The newest mail from someone else seen so far: a newer one is told of.
    newest: Option<i64>,
    _events: Subscription,
}

impl Mail {
    /// The mail's view, hidden, with its syncs: nothing counted yet.
    fn new(view: Entity<mailbox::MailView>, sync: Vec<Arc<unifyterm_mail::Stopper>>, events: Subscription) -> Self {
        Self { view, sync, unread: 0, newest: None, _events: events }
    }
}

/// What the system was last told of the window's corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CornersTold {
    /// Nothing yet: the window has just opened.
    NotYet,
    /// These (`None`: its own choice).
    These(Option<unifyterm_config::Corners>),
}

/// The row of tabs while it keeps out of the way (`window.tab_bar = "auto-hide"`).
#[derive(Default)]
struct Bar {
    /// It lies over the text now.
    shown: bool,
    /// The pointer came to the top edge, and the wait before the row comes has begun.
    coming: bool,
    /// Shown for a tab that changed: it stays at least until then.
    kept_until: Option<std::time::Instant>,
    /// Counts the times it was shown for a tab: a wait begun for an earlier time hides nothing.
    peeks: u64,
    /// What the key asked of this window (Ctrl-Shift-B): it goes over the
    /// settings' `window.tab_bar` until that setting is changed.
    asked: Option<config::TabBar>,
}

/// Where the pointer is, for a row of tabs that keeps out of the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pointer {
    /// In the window, within `BAR_EDGE` of its top: it calls the row.
    AtTheEdge,
    /// In the window, on the row or within `BAR_LEAVE` under it: it keeps the row.
    OnTheRow,
    /// Lower in the window, or not in the window at all: the row may go.
    Elsewhere,
}

impl Pointer {
    /// Where a pointer at `at` is in a window of `size`. A pointer outside
    /// the window is elsewhere, above the window too: the system still says
    /// where it is (a negative height), and that is not on the row.
    fn at(at: Point<Pixels>, size: gpui::Size<Pixels>) -> Self {
        let inside = at.x >= px(0.) && at.x < size.width && at.y >= px(0.) && at.y < size.height;
        if !inside {
            Self::Elsewhere
        } else if at.y <= px(BAR_EDGE) {
            Self::AtTheEdge
        } else if at.y <= px(TAB_BAR_HEIGHT + BAR_LEAVE) {
            Self::OnTheRow
        } else {
            Self::Elsewhere
        }
    }
}

/// Whether what is behind the window shows through it, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Behind {
    Hidden,
    Seen,
    /// Seen as through frosted glass.
    Blurred,
}

impl Behind {
    /// What the look asks for: seen through with `theme.opacity` under 1,
    /// blurred with `theme.blur` too. With nothing seen through there is
    /// nothing to blur.
    fn of(theme: &theme::Theme) -> Self {
        match (theme.opacity < 1.0, theme.blur) {
            (false, _) => Self::Hidden,
            (true, false) => Self::Seen,
            (true, true) => Self::Blurred,
        }
    }

    /// What GPUI is asked for.
    const fn appearance(self) -> WindowBackgroundAppearance {
        match self {
            Self::Hidden => WindowBackgroundAppearance::Opaque,
            Self::Seen => WindowBackgroundAppearance::Transparent,
            Self::Blurred => WindowBackgroundAppearance::Blurred,
        }
    }
}

/// A color as GPUI takes it.
fn solid(color: theme::Rgb) -> Hsla {
    rgb(color.hex()).into()
}

/// A color that lets `1 - opacity` of what is behind the window through.
fn seen_through(color: theme::Rgb, opacity: f32) -> Hsla {
    Hsla { a: opacity, ..solid(color) }
}

/// A plugin's color (a color name of the theme's): the theme's own of that name.
fn accent_of(color: Option<unifyterm_plugin::types::Color>, theme: &theme::Theme) -> Option<Hsla> {
    use unifyterm_plugin::types::Color;
    let index = match color? {
        Color::Red => 1,
        Color::Green => 2,
        Color::Yellow => 3,
        Color::Blue => 4,
        Color::Magenta => 5,
        Color::Cyan => 6,
        Color::Unknown => return None,
    };
    Some(solid(theme.ansi[index]))
}

/// A plugin's shade (0.26): faint is the muted ink, a color the theme's; none (or a color not
/// known): the plain ink.
fn shade_of(tone: Option<unifyterm_plugin::types::RowTone>, theme: &theme::Theme) -> Option<Hsla> {
    use unifyterm_plugin::types::RowTone;
    match tone? {
        RowTone::Faint => Some(solid(theme.muted())),
        RowTone::Color(color) => accent_of(Some(color), theme),
    }
}

/// The color a plugin's rule gives `value` (0.26); none: the plain ink.
fn ruled(rule: Option<&unifyterm_plugin::manifest::Rule>, value: f64, theme: &theme::Theme) -> Option<Hsla> {
    shade_of(rule?.of_value(value), theme)
}

/// A button's tip: a line of text in a small panel.
struct Tip {
    text: SharedString,
    panel: Hsla,
    edge: Hsla,
    ink: Hsla,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .px_2()
            .py_1()
            .rounded(px(6.))
            .border_1()
            .border_color(self.edge)
            .bg(self.panel)
            .text_color(self.ink)
            .text_size(px(12.))
            .child(self.text.clone())
    }
}

/// The agents' sidebar.
#[derive(Default)]
struct Sidebar {
    shown: bool,
    agents: Option<agents::Agents>,
    /// Counts the times it was shown: a poll started for an earlier time stops.
    shown_times: u64,
    quiet: agents::Quiet,
    /// What the last click did.
    note: Option<String>,
}

/// What the window starts with.
struct Start {
    settings: Arc<Settings>,
    /// Where the look's pictures are, when it has them.
    pictures: config::Pictures,
    commands: Option<Commands>,
    recorder: Option<recorder::Recorder>,
    hooks: Option<Hooks>,
    directory: PathBuf,
    /// The settings file, to read again when it changes, and whether it was named with `--config`.
    file: Option<SettingsFile>,
    helper: Arc<helper::Helper>,
    /// The first tab's program and its arguments; the shell when `None`.
    command: Option<(String, Vec<String>)>,
    /// Lines to show at the top of the first tab: what is wrong with the settings.
    notices: Vec<String>,
}

impl Workspace {
    /// A window with one tab.
    fn new(start: Start, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let Start {
            settings,
            pictures: pictures_at,
            commands,
            recorder,
            hooks,
            directory,
            file,
            helper,
            command,
            notices,
        } = start;
        let sidebar = Sidebar::default();
        let title_bar = TitleBar::choose(&settings.config.window);
        let named_settings = file.as_ref().filter(|file| file.asked == Asked::WithConfig).map(|file| file.path.clone());
        let themes = file.as_ref().map(|file| unifyterm_config::themes::directory(&file.path));
        let theme_named = settings.config.theme.name.clone();
        // The window was opened with what the settings asked for then (see `main`).
        let behind = Behind::of(&settings.theme);
        let (mut pictures, mut wallpapers) = (art::Shown::default(), art::Shown::default());
        let shown = pictures.of(pictures_at.picture.as_ref());
        let wallpaper = wallpapers.of(pictures_at.wallpaper.as_ref());
        // With a wallpaper the window draws what is behind the text: the tabs are told before the first one opens.
        let settings = if wallpaper.is_some() {
            Arc::new(Settings {
                config: settings.config.clone(),
                theme: settings.theme.clone(),
                backdrop: Backdrop::Wallpaper,
                prompt: settings.prompt.clone(),
                effects: settings.effects,
            })
        } else {
            settings
        };
        let settings_path = file.as_ref().map(|file| file.path.clone());
        let mail_view = cx.new(|cx| mailbox::MailView::new(Arc::clone(&settings), settings_path.clone(), cx));
        let mail_events = cx.subscribe_in(&mail_view, window, Self::mail_event);
        let mail_sync = mailbox::start_syncs(&settings.config);
        let plugins = start_plugins(&settings.config, cx.text_system());
        let side = cx.new(|cx| plugin_side::PluginSide::new(Arc::clone(&settings), cx));
        let side_events = cx.subscribe_in(&side, window, Self::side_event);
        let panel = cx.new(|cx| plugin_panel::PluginPanel::new(Arc::clone(&settings), cx));
        let panel_events = cx.subscribe_in(&panel, window, Self::panel_event);
        let view_keys_bound = settings.config.view_keys(&|_| None);
        let mut workspace = Self {
            tabs: Vec::new(),
            active: 0,
            settings,
            commands,
            recorder,
            hooks,
            directory,
            named_settings,
            themes,
            title_bar,
            helper,
            sidebar,
            newer: None,
            bar: Bar::default(),
            behind,
            pictures_at,
            picture: shown,
            wallpaper,
            pictures,
            wallpapers,
            corners_told: CornersTold::NotYet,
            lights: Lights::Shown,
            mail: Mail::new(mail_view, mail_sync, mail_events),
            in_place: InPlace::Terminal,
            plugins,
            plugin_view: None,
            keys_to_terminal: false,
            note: None,
            agents_sent: AgentsSent::from_now(unifyterm_history::data_directory().ok().as_deref()),
            side,
            side_shown: false,
            _side_events: side_events,
            panel,
            _panel_events: panel_events,
            sources: workspace_panel::Sources::default(),
            jobs: workspace_panel::Jobs::default(),
            view_keys_bound,
            settings_path,
        };
        Self::watch(cx);
        if let Some(file) = file {
            Self::follow_settings(file.path, theme_named, cx);
        }
        workspace.open(command, window, cx);
        if workspace.settings.config.agents.sidebar {
            workspace.toggle_agents(cx);
        }
        if workspace.settings.config.updates.check {
            Self::look_for_update(cx);
        }
        #[cfg(windows)]
        Self::keep_keyboard_from_hidden_consoles(window, cx);
        if let (Some(tab), false) = (workspace.tabs.first(), notices.is_empty()) {
            let text: Vec<String> = notices.iter().map(|notice| format!("{APP_NAME}: {notice}")).collect();
            tab.view.update(cx, |view, _| view.announce(&text.join("\n")));
        }
        workspace
    }

    /// When a program in a tab brings its hidden console window to the front
    /// (keepane going to a pane does), the window takes the keyboard back (see `console_focus`).
    #[cfg(windows)]
    fn keep_keyboard_from_hidden_consoles(window: &mut Window, cx: &mut Context<'_, Self>) {
        /// The window in front may change a moment after this one loses the keyboard: it is looked at again then.
        const LOOK_AGAIN: Duration = Duration::from_millis(100);
        cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                return;
            }
            cx.spawn_in(window, async move |_, cx| {
                for wait in [Duration::ZERO, LOOK_AGAIN] {
                    cx.background_executor().timer(wait).await;
                    if console_focus::own_hidden_console_in_front() {
                        let _ = cx.update(|window, _| window.activate_window());
                        break;
                    }
                }
            })
            .detach();
        })
        .detach();
    }

    /// Looks at the mailbox now and then: the unread count in the row of tabs, a note of new
    /// mail, and the view read again when it shows.
    fn watch_mail(cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(MAIL_LOOK).await;
                if this.update(cx, Self::look_at_mail).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// What the window looks at now and then: the mailbox, the plugins, the plugins' sources.
    fn watch(cx: &mut Context<'_, Self>) {
        Self::watch_mail(cx);
        Self::watch_plugins(cx);
        Self::watch_sources(cx);
    }

    /// Reads the plugins' sources when they are due: now, then each hour looks again
    /// (`updates.check`: a later version of a plugin is said in the panel and on its button).
    fn watch_sources(cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                if this.update(cx, Self::read_sources_if_due).is_err() {
                    break;
                }
                cx.background_executor().timer(workspace_panel::LOOK_EVERY).await;
            }
        })
        .detach();
    }

    fn look_at_mail(&mut self, cx: &mut Context<'_, Self>) {
        let note_was = self.note.is_some();
        if self.note.as_ref().is_some_and(|(_, put)| put.elapsed() > MAIL_NOTE) {
            self.note = None;
        }
        let counts = self.mail.view.update(cx, |view, _| view.counts());
        let Some((unread, newest)) = counts else {
            if note_was != self.note.is_some() {
                cx.notify();
            }
            return;
        };
        let newer = self.mail.newest.is_some_and(|seen| newest > seen);
        if newer
            && self.in_place != InPlace::Mail
            && self.settings.config.mail.notify
            && let Some(summary) = self.mail.view.read(cx).newest()
        {
            let note = Note::Mail { thread: summary.id, who: summary.with, subject: summary.subject };
            self.note = Some((note, std::time::Instant::now()));
        }
        let changed = unread != self.mail.unread || newer || note_was != self.note.is_some();
        (self.mail.unread, self.mail.newest) = (unread, Some(newest));
        if changed {
            cx.notify();
        }
    }

    /// Shows the mail in place of the terminal, or the terminal again.
    fn toggle_mail(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.in_place == InPlace::Mail {
            self.show_in_place(InPlace::Terminal, window, cx);
            return;
        }
        self.show_in_place(InPlace::Mail, window, cx);
        self.note = self.note.take().filter(|(note, _)| !matches!(note, Note::Mail { .. }));
        self.mail.view.update(cx, |view, cx| view.shown(window, cx));
        let focus = self.mail.view.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    /// `shown` in place of the terminal (the terminal itself: the active tab's), and the keys to
    /// it; a plugin's view no longer shown is told so at once (a log it shows stops being read).
    fn show_in_place(&mut self, shown: InPlace, window: &mut Window, cx: &mut Context<'_, Self>) {
        let was = std::mem::replace(&mut self.in_place, shown);
        if was == InPlace::Plugin && shown != InPlace::Plugin {
            self.tell_plugin_view(&[], &[], cx);
        }
        if shown == InPlace::Plugins {
            self.panel_opened(cx);
        }
        self.keys_to_shown(window, cx);
        cx.notify();
    }

    /// The mail, with the form that adds a mailbox.
    fn add_mail(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.in_place != InPlace::Mail {
            self.toggle_mail(window, cx);
        }
        self.mail.view.update(cx, |view, cx| view.open_form(mailbox::Purpose::Add, window, cx));
    }

    /// Every mailbox's sync stops and starts again: with new settings, or a new sign-in.
    fn restart_mail(&mut self, config: &unifyterm_config::Config) {
        for old in self.mail.sync.drain(..) {
            old.stop();
        }
        self.mail.sync = mailbox::start_syncs(config);
    }

    /// The note of new mail was clicked: the mail, at that conversation.
    fn open_mail_at(&mut self, thread: i64, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.in_place != InPlace::Mail {
            self.toggle_mail(window, cx);
        }
        self.note = None;
        self.mail.view.update(cx, |view, cx| view.choose(thread, cx));
    }

    /// Takes what the plugins told now and then: their buttons, and a note of a new thing.
    fn watch_plugins(cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PLUGINS_LOOK).await;
                let alive = this.update(cx, |this, cx| {
                    let came = this.plugins.take(std::time::Instant::now());
                    // What agents sent since the last look: the newest is said.
                    if let Some(sent) = this.agents_sent.newer() {
                        this.note = Some((Note::Agent(sent), std::time::Instant::now()));
                        cx.notify();
                    }
                    if let Some(note) = came.note.clone() {
                        this.note = Some((Note::Plugin(note), std::time::Instant::now()));
                    }
                    this.tell_plugin_view(&came.views_changed, &came.logs, cx);
                    let plugins = &this.plugins;
                    let side_seen = if this.side_shown { plugin_view::Seen::Yes } else { plugin_view::Seen::No };
                    this.side.update(cx, |side, cx| {
                        side.use_plugins(plugins, side_seen, cx);
                        for (plugin, notice) in &came.logs {
                            if let plugins::ViewNotice::Points(points) = notice {
                                side.chart_points(plugin, points, cx);
                            }
                        }
                        for changed in &came.views_changed {
                            side.view_changed(&changed.plugin, &changed.view, cx);
                        }
                    });
                    // A sign-in page, or a file, a plugin asked for just after the person ran its
                    // action. Started by the window, so it stays when the plugin is stopped.
                    for open in &came.opens {
                        match open {
                            unifyterm_plugin::host::Open::Url(url) => cx.open_url(url),
                            unifyterm_plugin::host::Open::Path(path) => cx.open_with_system(path),
                        }
                    }
                    if came.changed {
                        // A plugin that said hello gives its views keys: bound now.
                        this.bind_view_keys_if_changed(cx);
                    }
                    if came.changed {
                        this.refresh_panel(cx);
                    } else if came.logged {
                        this.refresh_panel_logs(cx);
                    }
                    if came.changed || came.note.is_some() {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A plugin's key, or its button: its view in place of the terminal (started, when it is not
    /// yet), or the terminal again when it shows already.
    fn show_plugin(&mut self, name: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.plugin_shown(name, cx) {
            self.hide_plugin(window, cx);
            return;
        }
        if self.plugins.one(name).is_none() {
            return;
        }
        self.plugins.open(name);
        let same = self.plugin_view.as_ref().is_some_and(|one| one.view.read(cx).name() == name);
        if !same {
            // The view it takes the place of lets go of what it reads (a log's stream).
            if let Some(old) = self.plugin_view.take() {
                old.view.update(cx, plugin_view::PluginView::leave);
            }
            let settings = Arc::clone(&self.settings);
            let view = cx.new(|cx| plugin_view::PluginView::new(name, settings, cx));
            let events =
                cx.subscribe_in(&view, window, |this, _, event: &plugin_view::PluginEvent, window, cx| match event {
                    plugin_view::PluginEvent::Leave => this.hide_plugin(window, cx),
                    plugin_view::PluginEvent::OpenTab { title, command } => {
                        this.open_plugin_tab(title, command, window, cx);
                    }
                });
            self.plugin_view = Some(PluginShown { view, _events: events });
        }
        self.in_place = InPlace::Plugin;
        self.note = self.note.take().filter(|(note, _)| !matches!(note, Note::Plugin(told) if told.name == name));
        self.tell_plugin_view(&[], &[], cx);
        if let Some(one) = &self.plugin_view {
            let focus = one.view.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// `keys.side`: the plugins' column shows and takes the keys; when it has them, it goes.
    fn toggle_side(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let has_keys = self.side.read(cx).focus.is_focused(window);
        if self.side_shown && has_keys {
            self.side_shown = false;
            self.tell_beside(cx);
            self.keys_to_shown(window, cx);
        } else {
            self.side_shown = true;
            self.tell_beside(cx);
            let plugins = &self.plugins;
            self.side.update(cx, |side, cx| side.use_plugins(plugins, plugin_view::Seen::Yes, cx));
            let focus = self.side.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// The keys to what the window shows: a plugin's view, the mail, the plugins' page, or the
    /// terminal.
    fn keys_to_shown(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let focus = match (self.in_place, &self.plugin_view) {
            (InPlace::Plugin, Some(one)) => one.view.read(cx).focus.clone(),
            (InPlace::Mail, _) => self.mail.view.read(cx).focus.clone(),
            (InPlace::Plugins, _) => self.panel.read(cx).focus.clone(),
            (InPlace::Terminal | InPlace::Plugin, _) => {
                let Some(tab) = self.tabs.get(self.active) else { return };
                tab.view.read(cx).focus.clone()
            }
        };
        window.focus(&focus, cx);
    }

    /// Whether the view of the plugin `name` shows.
    fn plugin_shown(&self, name: &str, cx: &App) -> bool {
        self.in_place == InPlace::Plugin
            && self.plugin_view.as_ref().is_some_and(|one| one.view.read(cx).name() == name)
    }

    /// What the plugins' column asked.
    fn side_event(
        &mut self,
        _: &Entity<plugin_side::PluginSide>,
        event: &plugin_side::SideEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            plugin_side::SideEvent::Leave => self.keys_to_shown(window, cx),
            plugin_side::SideEvent::Open { plugin, view, item } => {
                if !self.plugin_shown(plugin, cx) {
                    self.show_plugin(plugin, window, cx);
                }
                if let Some(one) = &self.plugin_view {
                    let (view, item) = (view.clone(), item.clone());
                    one.view.update(cx, |shown, cx| match item {
                        Some(item) => shown.open_at(&view, item, cx),
                        None => shown.open_view(&view, cx),
                    });
                    let focus = one.view.read(cx).focus.clone();
                    window.focus(&focus, cx);
                }
            }
        }
        cx.notify();
    }

    /// A new tab running `command`, named `title`: a plugin's action asked for it, and the person
    /// said yes. The terminal shows, at that tab.
    fn open_plugin_tab(&mut self, title: &str, command: &[String], window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((program, args)) = command.split_first() else { return };
        let before = self.tabs.len();
        self.hide_plugin(window, cx);
        self.open(Some((program.clone(), args.to_vec())), window, cx);
        if self.tabs.len() > before
            && let Some(tab) = self.tabs.last_mut()
        {
            title.clone_into(&mut tab.name);
        }
    }

    /// The width the columns at the right take (the plugins', the agents'), when they show: the
    /// mail's and a plugin's view lay themselves out in what is left.
    fn beside(&self) -> f32 {
        let side = if self.side_shown { plugin_side::WIDTH } else { 0. };
        let agents = if self.sidebar.shown { SIDEBAR_WIDTH } else { 0. };
        side + agents
    }

    /// The columns at the right came or went: the views beside them are told.
    fn tell_beside(&mut self, cx: &mut Context<'_, Self>) {
        let beside = self.beside();
        self.mail.view.update(cx, |view, cx| view.set_beside(beside, cx));
        if let Some(one) = &self.plugin_view {
            one.view.update(cx, |view, cx| view.set_beside(beside, cx));
        }
    }

    /// The terminal again in place of the plugin's view, when it shows.
    fn hide_plugin(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.in_place == InPlace::Plugin {
            self.show_in_place(InPlace::Terminal, window, cx);
        }
    }

    /// Tells the plugin's view how its plugin is now, whether it is seen, which views changed,
    /// and what its plugin said of its log streams.
    fn tell_plugin_view(
        &mut self,
        changed: &[plugins::Changed],
        logs: &[(String, plugins::ViewNotice)],
        cx: &mut Context<'_, Self>,
    ) {
        let Some(one) = &self.plugin_view else { return };
        let view = one.view.clone();
        let name = view.read(cx).name().to_owned();
        let Some(shown) = self.plugins.one(&name).cloned() else {
            // Taken out of the settings: its view goes, the terminal again.
            self.plugin_view = None;
            if self.in_place == InPlace::Plugin {
                self.in_place = InPlace::Terminal;
                self.keys_to_terminal = true;
            }
            cx.notify();
            return;
        };
        let (asks, folder) = (self.plugins.asker(&name), self.plugins.folder(&name));
        // Seen while it is in place of the terminal: the mail, the plugins' page or another tab
        // hides it.
        let seen = if self.in_place == InPlace::Plugin { plugin_view::Seen::Yes } else { plugin_view::Seen::No };
        let keep = self
            .settings
            .config
            .plugins
            .get(&name)
            .map_or(plugin_view::LOG_KEEP_DEFAULT, unifyterm_config::Plugin::log_lines);
        let beside = self.beside();
        view.update(cx, |view, cx| {
            view.use_plugin(&shown, asks, folder, cx);
            view.set_beside(beside, cx);
            view.seen(seen, keep, cx);
            for changed in changed.iter().filter(|changed| changed.plugin == name) {
                view.view_changed(&changed.view, changed.items.as_deref(), cx);
            }
            for (_, notice) in logs.iter().filter(|(plugin, _)| *plugin == name) {
                view.log_notice(notice, cx);
            }
        });
    }
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "GPUI hands a subscriber the event by reference")]
    fn mail_event(
        &mut self,
        _: &Entity<mailbox::MailView>,
        event: &mailbox::MailEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            mailbox::MailEvent::Leave if self.in_place == InPlace::Mail => self.toggle_mail(window, cx),
            mailbox::MailEvent::Leave => {}
            mailbox::MailEvent::SignedIn => {
                let config = self.settings.config.clone();
                self.restart_mail(&config);
            }
        }
    }

    /// Asks in the background whether a newer UnifyTerm is out; a newer one is named in the row of tabs.
    fn look_for_update(cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async {
                    let data = unifyterm_history::data_directory()?;
                    let program = std::env::current_exe()?;
                    let now = std::time::SystemTime::now();
                    update::check(&data, now, env!("CARGO_PKG_VERSION"), &program, update::ask_github)
                })
                .await;
            match found {
                Ok(newer) => {
                    let _ = this.update(cx, |this, cx| {
                        this.newer = newer;
                        cx.notify();
                    });
                }
                Err(error) => log::warn!("update: no word of a newer version: {error:#}"),
            }
        })
        .detach();
    }

    /// The notice of a newer version was clicked: the release page opens, and that version is not named again.
    fn open_update(&mut self, cx: &mut Context<'_, Self>) {
        let Some(newer) = self.newer.take() else { return };
        cx.open_url(update::RELEASE_PAGE);
        if let Err(error) = unifyterm_history::data_directory().and_then(|data| update::dismiss(&data, &newer.version))
        {
            log::warn!("update: {error:#}");
        }
        cx.notify();
    }

    /// Reads the settings file again whenever it changes (`ut setting`
    /// writes it; so does an editor), and gives every tab the new settings.
    ///
    /// The font, the colors and the padding change at once. The shell and
    /// its arguments are used by the next tab. What was set up when the
    /// window opened (UnifyTerm's commands, the history, the model, the
    /// title bar) stays until UnifyTerm starts again. A file that is wrong
    /// changes nothing: the settings in use stay, and the log says why.
    ///
    /// The file of the theme in use, when it is one of the user's own
    /// (`theme_named` is the theme as the window opens), is followed the
    /// same way: who writes a theme sees each change as it is saved.
    fn follow_settings(path: PathBuf, theme_named: Option<String>, cx: &mut Context<'_, Self>) {
        use unifyterm_config::themes;
        type Stamp = Option<(std::time::SystemTime, u64)>;
        cx.spawn(async move |this, cx| {
            let folder = themes::directory(&path);
            let file_of = |name: Option<&str>| name.map(|name| themes::file_of(name, &folder));
            let stamps = |theme: Option<&std::path::Path>| -> [Stamp; 2] { [stamp(&path), theme.and_then(stamp)] };
            let young = |stamps: &[Stamp; 2]| {
                stamps.iter().flatten().any(|(written, _)| unifyterm_programs::stamp_is_young(*written))
            };
            let mut theme = file_of(theme_named.as_deref());
            let mut seen = stamps(theme.as_deref());
            // Read while its time was young: a change of the same size in the same step of the
            // file system's clock would not show, so the file is read once more when it is older.
            let mut unsettled = young(&seen);
            loop {
                cx.background_executor().timer(SETTINGS_LOOK).await;
                let now = stamps(theme.as_deref());
                // Read now: a stamp changed, or the time that was young is young no longer.
                let read_now = now != seen || (unsettled && !young(&now));
                if !read_now {
                    continue;
                }
                let read = Config::load(&path);
                // The settings may name another theme now: its file is the one to follow. Its stamp
                // is taken before the window reads it, so a change after this look is seen by the next.
                if let Ok(config) = &read {
                    theme = file_of(config.theme.name.as_deref());
                }
                seen = [now[0], theme.as_deref().and_then(stamp)];
                unsettled = young(&seen);
                let alive = this.update(cx, |this, cx| match read {
                    Ok(config) => {
                        for said in &config.keys_given_way {
                            log::info!("settings: {said}");
                        }
                        this.use_settings(config, cx);
                    }
                    Err(error) => log::warn!("settings: the changed file is not used: {error:#}"),
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Puts settings that were read again to use (see [`Workspace::follow_settings`]).
    ///
    /// A theme that is not there, or whose file is wrong, changes no color:
    /// the colors in use stay, and the log says why.
    fn use_settings(&mut self, config: Config, cx: &mut Context<'_, Self>) {
        let made = config::theme(&config, self.themes.as_deref()).unwrap_or_else(|error| {
            log::warn!("theme: the colors in use stay: {error:#}");
            // The Markdown theme is a setting of its own: it is used all the same.
            let theme = theme::Theme { markdown: config.markdown.theme.palette(), ..self.settings.theme.clone() };
            config::Made {
                theme,
                pictures: self.pictures_at.clone(),
                prompt: self.settings.prompt.clone(),
                // The theme's effects stay with its colors; the settings, or the system, may still
                // turn them all off.
                effects: if config.effects.enabled == Some(false) {
                    config::Effects::NONE
                } else {
                    calm::effects(self.settings.effects)
                },
            }
        });
        let config::Made { theme, pictures: pictures_at, prompt, effects } = made;
        let picture = self.pictures.of(pictures_at.picture.as_ref());
        let wallpaper = self.wallpapers.of(pictures_at.wallpaper.as_ref());
        let same = |new: &Option<Arc<gpui::Image>>, old: &Option<Arc<gpui::Image>>| match (new, old) {
            (Some(new), Some(old)) => Arc::ptr_eq(new, old),
            (None, None) => true,
            _ => false,
        };
        let same_pictures = same(&picture, &self.picture) && same(&wallpaper, &self.wallpaper);
        if config == self.settings.config
            && theme == self.settings.theme
            && effects == self.settings.effects
            && same_pictures
        {
            return;
        }
        let backdrop = if wallpaper.is_some() { Backdrop::Wallpaper } else { Backdrop::Color };
        (self.pictures_at, self.picture, self.wallpaper) = (pictures_at, picture, wallpaper);
        // Other keys in the settings (a plugin's too): they are the window's keys from now on.
        let plugin_keys = |config: &Config| {
            config.plugins.iter().map(|(name, one)| (name.clone(), one.keys.clone())).collect::<Vec<_>>()
        };
        let keys_changed =
            config.keys != self.settings.config.keys || plugin_keys(&config) != plugin_keys(&self.settings.config);
        // Another plugin, or other settings of one: that one starts (again); the others run on.
        // What all are started with changed (the key command, the language): all start again.
        let given = plugins::Given::of(&config, nerd_font(cx.text_system(), &config.font));
        let other_language = given.locale != self.plugins.given().locale;
        if config.plugins != self.settings.config.plugins || given != *self.plugins.given() {
            self.plugins.update(&config.plugins, &given);
        }
        // The setting changed: it is what holds again, not what the key asked before.
        if config.window.tab_bar != self.settings.config.window.tab_bar {
            self.bar.asked = None;
        }
        // Another mailbox, or another way to it (or to its password): the sync starts again with it.
        if config.mail != self.settings.config.mail || config.secrets != self.settings.config.secrets {
            self.restart_mail(&config);
            (self.mail.unread, self.mail.newest) = (0, None);
        }
        cx.set_reduce_motion(!effects.any());
        self.settings = Arc::new(Settings { config, theme, backdrop, prompt, effects });
        if keys_changed {
            let shared = self.shared_view_keys();
            let bindings = window_bindings(&self.settings.config, &shared, cx);
            cx.clear_key_bindings();
            cx.bind_keys(bindings);
            self.view_keys_bound = shared;
        } else {
            self.bind_view_keys_if_changed(cx);
        }
        let for_panel = Arc::clone(&self.settings);
        self.panel.update(cx, |panel, cx| panel.use_settings(for_panel, cx));
        // A plugin added or removed, or updated by `ut plugin update`: its later version again.
        self.note_later();
        if other_language {
            self.read_sources_in_another_language(cx);
        }
        self.refresh_panel(cx);
        let for_mail = Arc::clone(&self.settings);
        self.mail.view.update(cx, |view, cx| view.use_settings(for_mail, cx));
        if let Some(one) = &self.plugin_view {
            let settings = Arc::clone(&self.settings);
            one.view.update(cx, |view, cx| view.use_settings(settings, cx));
        }
        let for_side = Arc::clone(&self.settings);
        self.side.update(cx, |side, cx| side.use_settings(for_side, cx));
        for tab in &self.tabs {
            let settings = Arc::clone(&self.settings);
            tab.view.update(cx, |view, cx| view.use_settings(settings, cx));
        }
        cx.notify();
    }

    /// Opens a tab running `command`, or the configured shell.
    ///
    /// A configured shell that does not start is replaced by the default
    /// one, with a line in the tab saying so: a mistake in the settings
    /// must not leave the user without a terminal. A `command` that does
    /// not start is reported; with no tab open, UnifyTerm then ends in failure.
    fn open(&mut self, command: Option<(String, Vec<String>)>, window: &mut Window, cx: &mut Context<'_, Self>) {
        let shell = &self.settings.config.shell;
        let asked = command.is_some();
        let (program, args) =
            command.unwrap_or_else(|| (shell.program.clone().unwrap_or_default(), shell.args.clone()));
        let program = (!program.is_empty()).then_some(program);
        let mut notice = None;
        let started = match self.start(program.as_deref(), &args) {
            Err(error) if !asked && program.is_some() => {
                notice = Some(format!("{APP_NAME}: shell.program did not start, this is the default shell: {error:#}"));
                self.start(None, &[])
            }
            started => started,
        };
        let ((session, events), name) = match started {
            Ok(started) => started,
            Err(error) => {
                log::error!("{error:#}");
                if self.tabs.is_empty() {
                    std::process::exit(1);
                }
                return;
            }
        };
        let settings = Arc::clone(&self.settings);
        let recorder = self.recorder.clone();
        let helper = Arc::clone(&self.helper);
        let view = cx.new(|cx| TerminalView::new(session, events, settings, recorder, helper, cx));
        if let Some(notice) = notice {
            view.update(cx, |view, _| view.announce(&notice));
        }
        let events = cx.subscribe_in(&view, window, Self::terminal_event);
        self.tabs.push(Tab { view, name, _events: events, ended: None });
        self.activate(self.tabs.len() - 1, window, cx);
    }

    /// Starts `program` (the default shell when `None`) in a session; the
    /// session, and the tab's name.
    fn start(
        &self,
        program: Option<&str>,
        args: &[String],
    ) -> anyhow::Result<((session::Session, smol::channel::Receiver<session::PtyEvent>), String)> {
        let mut command =
            shell::command(program, args, self.commands.as_ref(), self.hooks.as_ref(), shell::ShellStart::here())?;
        command.cwd(&self.directory);
        // UnifyTerm writes the prompt when the settings say so, through the hooks: a shell with
        // arguments of the user's has none, and keeps its own prompt.
        if self.settings.config.prompt.enabled && self.hooks.is_some() && args.is_empty() {
            match shell::Commands::program() {
                Ok(ut) => shell::prompt_by(&mut command, &ut),
                Err(error) => log::warn!("prompt: the shell keeps its own: {error:#}"),
            }
        }
        // `ut setting`, run in this tab, changes the file this window reads.
        match &self.named_settings {
            Some(file) => command.env(unifyterm_config::FILE_VARIABLE, file),
            None => command.env_remove(unifyterm_config::FILE_VARIABLE),
        }
        let name = command.get_argv().first().map_or_default(|program| tab_name(&program.to_string_lossy()));
        Ok((TerminalView::start(command, &self.settings)?, name))
    }
    fn activate(&mut self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(tab) = self.tabs.get_mut(index) else { return };
        tab.ended = None;
        let focus = tab.view.read(cx).focus.clone();
        self.active = index;
        // A tab chosen: its terminal shows again, if the mail, a plugin's view or the plugins'
        // page did.
        if self.in_place != InPlace::Terminal {
            self.show_in_place(InPlace::Terminal, window, cx);
        }
        window.focus(&focus, cx);
        window.set_window_title(&self.title(index, cx));
        self.show_bar_a_moment(window, cx);
        cx.notify();
    }

    /// Whether the row of tabs keeps out of the way now: the settings, or
    /// the key, ask for it. (On macOS the system's three buttons in the row
    /// go with it: see [`lights`].)
    fn bar_keeps_away(&self) -> bool {
        self.bar_mode() == config::TabBar::AutoHide
    }

    /// When the row of tabs shows, in this window: what its key last asked,
    /// else what the settings say.
    fn bar_mode(&self) -> config::TabBar {
        self.bar.asked.unwrap_or(self.settings.config.window.tab_bar)
    }

    /// The key for the row of tabs (Ctrl-Shift-B): a row that is always
    /// there keeps out of the way from now on, and one that keeps out of the
    /// way is always there. For this window, until the setting is changed.
    fn toggle_tab_bar(&mut self, cx: &mut Context<'_, Self>) {
        self.bar.asked = Some(match self.bar_mode() {
            config::TabBar::Always => config::TabBar::AutoHide,
            config::TabBar::AutoHide => config::TabBar::Always,
        });
        // Out of the way at once: the key said so, and no pointer is at the top edge.
        self.bar.shown = false;
        self.bar.kept_until = None;
        cx.notify();
    }

    /// A tab was opened, closed or gone to: a row that keeps out of the way
    /// shows which tab is the one in use now, for a moment.
    fn show_bar_a_moment(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.bar_keeps_away() {
            return;
        }
        self.bar.shown = true;
        self.bar.kept_until = Some(std::time::Instant::now() + BAR_PEEK);
        self.bar.peeks += 1;
        let peek = self.bar.peeks;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(BAR_PEEK).await;
            let _ = this.update_in(cx, |this, window, cx| {
                // The pointer on the row keeps it: it goes when the pointer leaves (see `pointer_moved`).
                let on_the_row = Pointer::at(window.mouse_position(), window.viewport_size()) == Pointer::OnTheRow;
                if this.bar.peeks == peek && !on_the_row {
                    this.bar.shown = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The pointer moved, to `at` in the window: a row of tabs that keeps
    /// out of the way comes when the pointer rests at the window's top
    /// edge, and goes when the pointer is well below it.
    fn pointer_moved(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.bar_keeps_away() {
            return;
        }
        let pointer = Pointer::at(at, window.viewport_size());
        if !self.bar.shown {
            if pointer != Pointer::AtTheEdge || self.bar.coming {
                return;
            }
            // A pointer on its way out of the window crosses the edge too: only one that stays there calls the row.
            self.bar.coming = true;
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(BAR_DWELL).await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.bar.coming = false;
                    if Pointer::at(window.mouse_position(), window.viewport_size()) == Pointer::AtTheEdge {
                        this.bar.shown = true;
                        this.bar.kept_until = None;
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        let kept = self.bar.kept_until.is_some_and(|until| std::time::Instant::now() < until);
        if pointer == Pointer::Elsewhere && !kept {
            self.bar.shown = false;
            cx.notify();
        }
    }

    /// Closes a tab; with the last one, the window and the app.
    fn close(&mut self, index: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            cx.quit();
            return;
        }
        // The tab to the right takes the closed one's place; past the end, the last.
        let next = if index < self.active { self.active - 1 } else { self.active.min(self.tabs.len() - 1) };
        self.activate(next, window, cx);
    }

    fn title(&self, index: usize, cx: &App) -> String {
        let tab = &self.tabs[index];
        match tab.view.read(cx).title() {
            // ConPTY's first title is the program's whole path: its name says as much.
            Some(title) if names_a_program(title) => tab_name(title),
            Some(title) => title.to_owned(),
            None => tab.name.clone(),
        }
    }

    fn terminal_event(
        &mut self,
        view: &Entity<TerminalView>,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|tab| &tab.view == view) else { return };
        match event {
            TerminalEvent::Exited => self.close(index, window, cx),
            TerminalEvent::Finished(finished) => {
                if let Some(recorder) = &self.recorder {
                    recorder.record(finished, &self.tabs[index].name);
                }
            }
            TerminalEvent::Ended(ended) => {
                let long = ended.duration_ms.is_some_and(|ms| ms >= LONG_COMMAND_MS);
                if index != self.active && long && self.settings.effects.command_flash {
                    self.tabs[index].ended = Some(motion::Outcome::of(ended.exit));
                    cx.notify();
                }
            }
            TerminalEvent::Title => {
                if index == self.active {
                    window.set_window_title(&self.title(index, cx));
                }
                cx.notify();
            }
        }
    }

    /// Shows or hides the agents' sidebar. While it shows, the agents are
    /// asked for every `agents.poll_ms`; while it is hidden, nothing runs.
    fn toggle_agents(&mut self, cx: &mut Context<'_, Self>) {
        self.sidebar.shown = !self.sidebar.shown;
        self.tell_beside(cx);
        let sidebar = &mut self.sidebar;
        cx.notify();
        if !sidebar.shown {
            return;
        }
        sidebar.shown_times += 1;
        sidebar.note = None;
        // What it showed before may be old by now: "asking" until the first answer.
        sidebar.agents = None;
        let time = sidebar.shown_times;
        let command = self.settings.config.agents.command.clone();
        let every = Duration::from_millis(self.settings.config.agents.poll_ms);
        cx.spawn(async move |this, cx| {
            let wanted = |this: &Workspace| this.sidebar.shown && this.sidebar.shown_times == time;
            while this.read_with(cx, |this, _| wanted(this)).unwrap_or(false) {
                let command = command.clone();
                let found = cx.background_spawn(async move { agents::ask(&command) }).await;
                let kept = this.update(cx, |this, cx| {
                    if !wanted(this) {
                        return false;
                    }
                    this.sidebar.quiet.log(&found);
                    this.sidebar.agents = Some(found);
                    cx.notify();
                    true
                });
                if !kept.unwrap_or(false) {
                    break;
                }
                cx.background_executor().timer(every).await;
            }
        })
        .detach();
    }

    /// Brings an agent's pane to the front (`agents.focus`); when that fails,
    /// its place goes to the clipboard instead.
    fn go_to(&mut self, agent: &agents::Agent, cx: &mut Context<'_, Self>) {
        let command = agents::focus_command(&self.settings.config.agents.focus, &agent.pane);
        let (pane, place) = (agent.pane.clone(), agent.target.clone());
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { agents::focus(&command) }).await;
            let _ = this.update(cx, |this, cx| {
                this.sidebar.note = Some(match done {
                    Ok(()) => format!("Went to {pane}."),
                    Err(error) => {
                        log::warn!("agents: going to {pane}: {error}");
                        let copied = if place.is_empty() { pane } else { place };
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        format!("Could not go there ({error}); {copied} is copied.")
                    }
                });
                cx.notify();
            });
        })
        .detach();
    }

    /// The sidebar: a card for each agent, and a line saying why there are
    /// none, or that some of the list could not be read.
    fn sidebar(&self, window: &Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = &self.settings.theme;
        let (ink, muted, rule, well) =
            (solid(theme.foreground), solid(theme.muted()), solid(theme.rule()), solid(theme.well()));
        let mono = SharedString::from(self.settings.config.font.family.clone());
        let listed = match &self.sidebar.agents {
            Some(agents::Agents::Listed { agents, .. }) => agents.clone(),
            _ => Vec::new(),
        };
        let notice =
            self.sidebar.agents.as_ref().map_or_else(|| agents::Agents::Asking.notice(), agents::Agents::notice);
        let count = if listed.is_empty() { String::new() } else { listed.len().to_string() };
        let cards = listed.into_iter().enumerate().map(|(index, agent)| {
            let (title, place, figures) = (agent.title(), agent.place(), agent.figures());
            div()
                .id(("agent", index))
                .p_3()
                .rounded(px(theme.rounding))
                .border_1()
                .border_color(rule)
                .bg(solid(theme.panel()))
                .hover(move |card| card.bg(well))
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap_1()
                .on_click(cx.listener(move |this, _, _, cx| this.go_to(&agent, cx)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title)))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(11.))
                        .text_color(muted)
                        .child(SharedString::from(place)),
                )
                .child(div().text_size(px(12.)).child(SharedString::from(figures)))
        });
        let close = sign_button("hide-agents", TAB_CLOSE, "×", theme)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_agents(cx)));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(SIDEBAR_HEAD))
            .px_4()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("Agents"))
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(px(11.))
                            .text_color(muted)
                            .child(SharedString::from(count)),
                    ),
            )
            .child(close);
        div()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(seen_through(theme.bar(), theme.opacity))
            .border_l_1()
            .border_color(rule)
            .text_color(ink)
            .child(head)
            .child(
                div()
                    .id("agents")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_4()
                    .pb_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(notice.map(|notice| div().text_color(muted).child(SharedString::from(notice))))
                    .children(cards)
                    .children(
                        self.sidebar.note.clone().map(|note| div().text_color(muted).child(SharedString::from(note))),
                    ),
            )
            .children(self.sidebar_picture(window))
    }

    /// The look's picture, at the sidebar's foot: the sidebar's own color
    /// lies over its upper part and fades out. `None` for a look with no
    /// picture, and in a window too low for it.
    ///
    /// The picture fills the strip from side to side and is cut at the
    /// strip's edges: one wider than the strip is tall for it goes past both
    /// sides, and must not be drawn there, over the text beside the sidebar.
    fn sidebar_picture(&self, window: &Window) -> Option<gpui::Div> {
        let picture = self.picture.clone()?;
        if window.viewport_size().height < px(SIDEBAR_PICTURE_FROM) {
            return None;
        }
        let bar = solid(self.settings.theme.bar());
        let fade = gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(bar, 0.),
            gpui::linear_color_stop(Hsla { a: 0., ..bar }, SIDEBAR_PICTURE_FADE),
        );
        Some(
            div()
                .relative()
                .flex_none()
                .w_full()
                .h(px(SIDEBAR_PICTURE))
                .overflow_hidden()
                .child(gpui::img(picture).absolute().size_full().object_fit(gpui::ObjectFit::Cover))
                .child(div().absolute().size_full().bg(fade)),
        )
    }

    /// The sign and the name of what shows in place of the terminal, for the tab in use; none
    /// while the terminal shows (the tab keeps its own).
    fn in_place_name(&self, cx: &App) -> Option<(String, String)> {
        match self.in_place {
            InPlace::Terminal => None,
            InPlace::Mail => Some(("✉".to_owned(), "Mail".to_owned())),
            InPlace::Plugins => Some(("⊞".to_owned(), "Plugins".to_owned())),
            InPlace::Plugin => {
                let name = self.plugin_view.as_ref()?.view.read(cx).name().to_owned();
                let one = self.plugins.one(&name)?;
                Some((one.icon.clone(), one.title.clone()))
            }
        }
    }

    /// One tab of the row: its sign, its name, its close button; the one in
    /// use has the well's color behind it and a short line under it.
    fn tab(&self, index: usize, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = &self.settings.theme;
        let (ink, muted, well) = (solid(theme.foreground), solid(theme.muted()), solid(theme.well()));
        let active = index == self.active;
        // The tab in use is named after what shows in it.
        let (sign, name) = if active { self.in_place_name(cx) } else { None }
            .unwrap_or_else(|| (TAB_SIGN.to_owned(), self.title(index, cx)));
        let close =
            sign_button(("close", index), TAB_CLOSE, "×", theme).on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.close(index, window, cx);
            }));
        // Inside the tab's lower edge: one pixel lower, the tab's own line is drawn over half of it.
        let mark = div()
            .absolute()
            .left_3()
            .bottom(px(0.))
            .w(px(TAB_MARK.0))
            .h(px(TAB_MARK.1))
            .rounded(px(1.))
            .bg(solid(theme.accent()));
        div()
            .id(("tab", index))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(TAB_HEIGHT))
            .min_w(px(TAB_LEAST_WIDTH))
            .pl_3()
            .pr_1()
            .rounded(px(theme.rounding))
            .border_1()
            .border_color(if active { solid(theme.rule()) } else { gpui::transparent_black() })
            .font_family(SharedString::from(self.settings.config.font.family.clone()))
            .text_size(px(12.))
            .text_color(if active { ink } else { muted })
            .when(active, |tab| tab.bg(well))
            .when(!active, |tab| tab.hover(move |tab| tab.bg(well)))
            .on_click(cx.listener(move |this, _, window, cx| this.activate(index, window, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close(index, window, cx)))
            .child(div().text_color(if active { solid(theme.symbol()) } else { muted }).child(SharedString::from(sign)))
            .child(div().flex_1().child(SharedString::from(tab_title(&name))))
            .when_some(self.tabs.get(index).and_then(|tab| tab.ended), |tab, outcome| {
                let dot = div()
                    .flex_none()
                    .size(px(ENDED_DOT))
                    .rounded_full()
                    .bg(solid(outcome.color(theme)))
                    .with_animation(
                        ("ended", index),
                        gpui::Animation::new(ENDED_PULSE).repeat().with_easing(gpui::pulsating_between(0.35, 1.0)),
                        gpui::Styled::opacity,
                    );
                tab.child(dot)
            })
            .child(close)
            .when(active, |tab| tab.child(mark))
    }

    /// The row of tabs: the tabs, the new-tab button, the part that moves
    /// the window, the notice of a newer version, the window's buttons.
    fn tab_bar(&self, place: BarPlace, window: &Window, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let ink = solid(theme.foreground);
        let tabs: Vec<_> = (0..self.tabs.len()).map(|index| self.tab(index, cx)).collect();
        let add = sign_button("new-tab", TAB_ADD, "+", theme)
            .on_click(cx.listener(|this, _, window, cx| this.open(None, window, cx)));
        let newer = self.newer.as_ref().map(|newer| {
            div()
                .id("update")
                .flex_none()
                .h_full()
                .px_3()
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(solid(theme.ansi[3]))
                .hover(move |notice| notice.text_color(ink))
                .on_click(cx.listener(|this, _, _, cx| this.open_update(cx)))
                .child(SharedString::from(newer.text()))
        });
        // The mail's button, when a mailbox is set: the unread count, and pressed while the mail shows.
        let mail = (!self.settings.config.mail.mailboxes().is_empty()).then(|| {
            let (well, muted) = (solid(theme.well()), solid(theme.muted()));
            div()
                .id("mail")
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .h(px(TAB_HEIGHT - 6.))
                .px_2()
                .mr_1()
                .rounded(px(theme.button_rounding()))
                .text_size(px(14.))
                .text_color(if self.in_place == InPlace::Mail { solid(theme.accent()) } else { muted })
                .when(self.in_place == InPlace::Mail, |button| button.bg(well))
                .hover(move |button| button.bg(well))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_mail(window, cx)))
                .child("✉")
                .when(self.mail.unread > 0, |button| {
                    button.child(
                        div()
                            .px(px(5.))
                            .rounded_full()
                            .bg(solid(theme.accent()))
                            .text_color(solid(theme.background))
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(self.mail.unread.to_string())),
                    )
                })
        });
        let plugins = self.plugin_buttons(cx);
        let panel = self.panel_button(cx);
        let own_bar = self.title_bar == TitleBar::Tabs;
        // Full screen has no title bar: the tabs do not move the window then.
        let handle = window_handle(if window.is_fullscreen() { TitleBar::System } else { self.title_bar });
        // Full screen has no frame to minimize or restore (macOS draws its own buttons there).
        let buttons =
            (own_bar && cfg!(target_os = "windows") && !window.is_fullscreen()).then(|| window_buttons(window, theme));
        // macOS draws its three buttons at the row's left, but not in full screen and not while
        // they are hidden with the row; elsewhere the tabs begin a little in from the edge.
        let lights = own_bar && cfg!(target_os = "macos") && !window.is_fullscreen();
        let lead = if lights { TRAFFIC_LIGHTS_WIDTH } else { 12. };
        // Seen through like the text's background when it is part of the window; whole when it lies over the text.
        let lies_over = place == BarPlace::OverTheText;
        let behind = if lies_over { 1.0 } else { theme.opacity };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(TAB_BAR_HEIGHT))
            .bg(seen_through(theme.bar(), behind))
            .border_b_1()
            .border_color(solid(theme.rule()))
            .when(lies_over, |bar| bar.absolute().top_0().left_0().right_0().occlude().shadow_md())
            .child(div().flex_none().w(px(lead)))
            .child(div().flex().flex_none().items_center().gap_1().children(tabs).child(add))
            .child(handle)
            .children(newer)
            .children(mail)
            .children(plugins)
            .child(panel)
            .children(buttons)
    }

    /// A button for each plugin pinned to the row of tabs (`[plugins.NAME] pinned`), beside the
    /// mail's: its mark in its color, its unread count; faint while it does not run. Its tip says
    /// how it is; a click shows its view.
    fn plugin_buttons(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = &self.settings.theme;
        let (well, muted, panel, edge, ink) = (
            solid(theme.well()),
            solid(theme.muted()),
            solid(theme.panel()),
            solid(theme.edge()),
            solid(theme.foreground),
        );
        let now = std::time::Instant::now();
        self.plugins
            .shown()
            .iter()
            .filter(|one| self.settings.config.plugins.get(&one.name).is_some_and(|plugin| plugin.pinned))
            .map(|one| {
                let mark = if one.faint() { muted } else { accent_of(one.accent, theme).unwrap_or(muted) };
                let tip: SharedString = one.tip(now).into();
                let name = one.name.clone();
                let unread = one.unread();
                let down = matches!(one.state, plugins::State::Down { .. });
                div()
                    .id(SharedString::from(format!("plugin-{}", one.name)))
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .h(px(TAB_HEIGHT - 6.))
                    .px_2()
                    .mr_1()
                    .rounded(px(theme.button_rounding()))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(mark)
                    .when(one.faint(), |button| button.opacity(0.6))
                    .hover(move |button| button.bg(well))
                    .tooltip(move |_, cx| cx.new(|_| Tip { text: tip.clone(), panel, edge, ink }).into())
                    .on_click(cx.listener(move |this, _, window, cx| this.show_plugin(&name, window, cx)))
                    .child(SharedString::from(one.icon.clone()))
                    .when(unread > 0, |button| {
                        button.child(
                            div()
                                .px(px(5.))
                                .rounded_full()
                                .bg(solid(theme.accent()))
                                .text_color(solid(theme.background))
                                .text_size(px(10.))
                                .child(SharedString::from(unread.to_string())),
                        )
                    })
                    .when(down, |button| {
                        button.child(
                            div()
                                .absolute()
                                .top(px(5.))
                                .right(px(4.))
                                .size(px(6.))
                                .rounded_full()
                                .bg(solid(theme.ansi[1])),
                        )
                    })
            })
            .collect()
    }

    /// The plugins' button: the panel (`keys.plugins`), with the unread count of the plugins not
    /// pinned to the row of tabs; pressed while the panel shows.
    fn panel_button(&self, cx: &mut Context<'_, Self>) -> gpui::Stateful<gpui::Div> {
        let theme = &self.settings.theme;
        let (well, muted, panel, edge, ink) = (
            solid(theme.well()),
            solid(theme.muted()),
            solid(theme.panel()),
            solid(theme.edge()),
            solid(theme.foreground),
        );
        let unread: u32 = self
            .plugins
            .shown()
            .iter()
            .filter(|one| self.settings.config.plugins.get(&one.name).is_none_or(|plugin| !plugin.pinned))
            .map(plugins::Shown::unread)
            .sum();
        let key = self.settings.config.keys.plugins.first().map_or_default(|key| format!(" · {key}"));
        let later = &self.sources.later;
        let out = if later.is_empty() {
            String::new()
        } else {
            let each: Vec<String> = later.iter().map(|(name, version)| format!("{name} {version}")).collect();
            format!(" · out: {}", each.join(", "))
        };
        let tip: SharedString = format!("Plugins: open them, manage them, install more{key}{out}").into();
        div()
            .id("plugins-panel")
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .h(px(TAB_HEIGHT - 6.))
            .px_2()
            .mr_1()
            .rounded(px(theme.button_rounding()))
            .text_size(px(13.))
            .text_color(if self.in_place == InPlace::Plugins { solid(theme.accent()) } else { muted })
            .when(self.in_place == InPlace::Plugins, |button| button.bg(well))
            .hover(move |button| button.bg(well))
            .tooltip(move |_, cx| cx.new(|_| Tip { text: tip.clone(), panel, edge, ink }).into())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_panel(window, cx)))
            .child("⊞")
            .when(unread > 0, |button| {
                button.child(
                    div()
                        .px(px(5.))
                        .rounded_full()
                        .bg(solid(theme.accent()))
                        .text_color(solid(theme.background))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(unread.to_string())),
                )
            })
            // A later version of a plugin is out: a dot in the color of the notice of a newer UnifyTerm.
            .when(!later.is_empty(), |button| {
                button.child(
                    div().absolute().top(px(5.)).right(px(4.)).size(px(6.)).rounded_full().bg(solid(theme.ansi[3])),
                )
            })
    }

    /// The note at the window's foot on the right: a new mail (a click shows that conversation), a
    /// plugin's new thing or how a plugin is (a click puts it away).
    fn note_at_foot(&self, cx: &mut Context<'_, Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let (note, _) = self.note.clone()?;
        let theme = &self.settings.theme;
        let (mark, head, line, keys) = match &note {
            Note::Mail { who, subject, .. } => {
                let keys = self.settings.config.keys.mail.first().cloned().unwrap_or_default();
                ("✉".to_owned(), who.clone(), subject.clone(), keys)
            }
            Note::Agent(sent) => {
                let whose = sent.owner.split_once(':').map_or(sent.owner.as_str(), |(_, whose)| whose);
                ("↗".to_owned(), format!("{} sent, through {whose}", sent.by), sent.what.clone(), String::new())
            }
            Note::Plugin(told) => {
                let keys = self
                    .settings
                    .config
                    .plugins
                    .get(&told.name)
                    .and_then(|plugin| plugin.keys.first().cloned())
                    .unwrap_or_default();
                (told.icon.clone(), told.title.clone(), told.body.clone(), keys)
            }
        };
        let mark_color = match &note {
            Note::Plugin(told) => accent_of(told.accent, theme).unwrap_or(solid(theme.foreground)),
            Note::Mail { .. } => solid(theme.foreground),
            Note::Agent(_) => solid(theme.ansi[3]),
        };
        Some(
            div()
                .id("note")
                .absolute()
                .right(px(16.))
                .bottom(px(16.))
                .w(px(320.))
                .p_3()
                .rounded(px(theme.panel_rounding() + 2.))
                .border_1()
                .border_color(solid(theme.edge()))
                .bg(solid(theme.panel()))
                .shadow_lg()
                .occlude()
                .cursor_pointer()
                .text_color(solid(theme.foreground))
                .on_click(cx.listener(move |this, _, window, cx| match &note {
                    Note::Mail { thread, .. } => this.open_mail_at(*thread, window, cx),
                    Note::Plugin(_) | Note::Agent(_) => {
                        this.note = None;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().flex_none().text_color(mark_color).child(SharedString::from(mark)))
                        .child(div().min_w_0().truncate().child(SharedString::from(head))),
                )
                .child(div().text_size(px(12.)).text_color(solid(theme.muted())).child(SharedString::from(line)))
                .when(!keys.is_empty(), |note| {
                    note.child(
                        div().text_size(px(11.)).text_color(solid(theme.accent())).child(SharedString::from(keys)),
                    )
                }),
        )
    }
    /// Goes to the tab beside the active one, around the ends.
    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<'_, Self>) {
        let count = self.tabs.len();
        let next = match step {
            Step::Next => (self.active + 1) % count,
            Step::Previous => (self.active + count - 1) % count,
        };
        self.activate(next, window, cx);
    }
}

/// Where the row of tabs is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarPlace {
    /// Above the text, as a part of the window.
    InItsRow,
    /// Over the text, when it keeps out of the way and shows for a while: it
    /// takes the pointer from what is under it.
    OverTheText,
}

/// A small button that is one sign (a tab's or the sidebar's ×, the + of a
/// new tab): `size` is its width and height. What a click does is added by
/// who makes it.
fn sign_button(
    id: impl Into<gpui::ElementId>,
    size: (f32, f32),
    sign: &'static str,
    theme: &theme::Theme,
) -> gpui::Stateful<gpui::Div> {
    let (ink, well) = (solid(theme.foreground), solid(theme.well()));
    div()
        .id(id)
        .w(px(size.0))
        .h(px(size.1))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(theme.button_rounding()))
        .text_size(px(17.))
        .text_color(solid(theme.muted()))
        .hover(move |button| button.bg(well).text_color(ink))
        .child(sign)
}

/// Which neighbor of the active tab to go to.
#[derive(Clone, Copy, Debug)]
enum Step {
    Next,
    Previous,
}

/// What follows the last dot of a Windows program's file name, in any case.
const PROGRAM_EXTENSION: &str = "exe";

/// A file name without `.exe` (in any case of letters), if it ends in that.
fn without_program_extension(file: &str) -> Option<&str> {
    file.rsplit_once('.')
        .filter(|(_, extension)| extension.eq_ignore_ascii_case(PROGRAM_EXTENSION))
        .map(|(stem, _)| stem)
}

/// Whether a title is a program's file name or path (`...\nvim.EXE`).
fn names_a_program(title: &str) -> bool {
    without_program_extension(title).is_some()
}

/// A program's path as a tab's name: the file's name without `.exe`.
fn tab_name(program: &str) -> String {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    without_program_extension(file).unwrap_or(file).to_owned()
}

/// A title cut to what a tab has room for.
fn tab_title(title: &str) -> String {
    if title.chars().count() <= TAB_TITLE_CHARS {
        return title.to_owned();
    }
    let cut: String = title.chars().take(TAB_TITLE_CHARS - 1).collect();
    format!("{cut}…")
}

/// The empty part of the row of tabs. When the tabs are the title bar it
/// moves the window, as a title bar does: Windows takes it for one (drag,
/// double click, right click), macOS is told to start the move.
fn window_handle(title_bar: TitleBar) -> gpui::Stateful<gpui::Div> {
    div().id("title-bar").flex_1().h_full().when(title_bar == TitleBar::Tabs, |handle| {
        handle
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
    })
}

/// The window's three buttons on Windows, where UnifyTerm draws them when
/// the tabs are the title bar. Windows itself acts on a click: each button
/// only says which one it is.
fn window_buttons(window: &Window, theme: &theme::Theme) -> gpui::Div {
    let (foreground, dim, lit) = (theme.foreground, theme.muted(), theme.well());
    let button = |name: &'static str, glyph: &'static str, area: WindowControlArea| {
        div()
            .id(name)
            .h_full()
            .w(px(WINDOW_BUTTON_WIDTH))
            .flex()
            .items_center()
            .justify_center()
            .font_family(WINDOW_GLYPHS)
            .text_size(px(10.))
            .text_color(rgb(dim.hex()))
            .window_control_area(area)
            .child(glyph)
    };
    // Windows' own glyphs: minimize, maximize or restore, close.
    let middle = if window.is_maximized() { "\u{e923}" } else { "\u{e922}" };
    let quiet = move |button: gpui::StyleRefinement| button.bg(rgb(lit.hex())).text_color(rgb(foreground.hex()));
    div()
        .flex()
        .flex_none()
        .h_full()
        .child(button("minimize", "\u{e921}", WindowControlArea::Min).hover(quiet))
        .child(button("maximize", middle, WindowControlArea::Max).hover(quiet))
        .child(
            button("close", "\u{e8bb}", WindowControlArea::Close)
                .hover(|button| button.bg(rgb(CLOSE_RED)).text_color(rgb(CLOSE_WHITE))),
        )
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        // The system is told when the settings begin or stop asking for a window that is seen through.
        let behind = Behind::of(&self.settings.theme);
        if behind != self.behind {
            window.set_background_appearance(behind.appearance());
            self.behind = behind;
        }
        // macOS: the system's three buttons are in the row of tabs when it is the title bar. They
        // go away with a row that keeps out of the way, and come back with it; in full screen the
        // system hides them itself.
        let own_row = self.title_bar == TitleBar::Tabs && !window.is_fullscreen();
        let lights = if own_row && self.bar_keeps_away() && !self.bar.shown { Lights::Hidden } else { Lights::Shown };
        if lights != self.lights {
            lights::set(window, lights);
            self.lights = lights;
        }
        // And of the window's corners, when the look names them (or stops naming them).
        let corners = self.settings.theme.corners;
        if self.corners_told != CornersTold::These(corners) {
            corners::set(window, corners);
            self.corners_told = CornersTold::These(corners);
        }
        // A row that keeps out of the way lies over the text when it shows: the text keeps its place and size.
        let keeps_away = self.bar_keeps_away();
        let in_its_place = (!keeps_away).then(|| self.tab_bar(BarPlace::InItsRow, window, cx));
        let over_the_text = (keeps_away && self.bar.shown).then(|| self.tab_bar(BarPlace::OverTheText, window, cx));
        // The wallpaper, under everything: the color behind the text first (the tabs do not draw
        // it then), and the picture over it as large as the window, what goes past the window's
        // sides cut off, showing as much as the look says.
        let theme = &self.settings.theme;
        let wallpaper = self.wallpaper.clone().map(|picture| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .overflow_hidden()
                .bg(seen_through(theme.background, theme.opacity))
                .child(
                    gpui::img(picture)
                        .absolute()
                        .size_full()
                        .object_fit(gpui::ObjectFit::Cover)
                        .opacity(theme.wallpaper_opacity),
                )
        });
        if std::mem::take(&mut self.keys_to_terminal)
            && let Some(tab) = self.tabs.get(self.active)
        {
            let focus = tab.view.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        let shown: Option<gpui::AnyView> = match (self.in_place, &self.plugin_view) {
            (InPlace::Plugin, Some(one)) => Some(one.view.clone().into()),
            (InPlace::Mail, _) => Some(self.mail.view.clone().into()),
            (InPlace::Plugins, _) => Some(self.panel.clone().into()),
            (InPlace::Terminal | InPlace::Plugin, _) => self.tabs.get(self.active).map(|tab| tab.view.clone().into()),
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .children(wallpaper)
            .text_size(px(13.))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| this.open(None, window, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close(this.active, window, cx)))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step(Step::Next, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| this.step(Step::Previous, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleAgents, _, cx| this.toggle_agents(cx)))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|this, _: &ToggleTabBar, _, cx| this.toggle_tab_bar(cx)))
            .on_action(cx.listener(|this, _: &ToggleMail, window, cx| this.toggle_mail(window, cx)))
            .on_action(cx.listener(|this, _: &AddMail, window, cx| this.add_mail(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSide, window, cx| this.toggle_side(window, cx)))
            .on_action(cx.listener(|this, asked: &ShowPlugin, window, cx| {
                this.plugin_key(&asked.name, asked.view.as_deref(), window, cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePanel, window, cx| this.toggle_panel(window, cx)))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.pointer_moved(event.position, window, cx);
            }))
            .children(in_its_place)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children(shown.map(|view| div().flex_1().min_w_0().h_full().child(view)))
                    .when(self.side_shown, |area| area.child(self.side.clone()))
                    .when(self.sidebar.shown, |area| area.child(self.sidebar(window, cx))),
            )
            .children(self.note_at_foot(cx))
            .children(over_the_text)
    }
}

/// The keys for the window's own commands, as the settings' `[keys]` give
/// them (their defaults are `unifyterm_config::DEFAULT_KEYS`). A command
/// with no key is done by none.
fn key_bindings(keys: &config::KeysConfig, cx: &App) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    for (name, chords) in keys.all() {
        for chord in chords {
            let action: Box<dyn gpui::Action> = match name {
                "new_tab" => Box::new(NewTab),
                "close_tab" => Box::new(CloseTab),
                "next_tab" => Box::new(NextTab),
                "previous_tab" => Box::new(PreviousTab),
                "copy" => Box::new(Copy),
                "paste" => Box::new(Paste),
                "agents" => Box::new(ToggleAgents),
                "select_all" => Box::new(SelectAll),
                "tab_bar" => Box::new(ToggleTabBar),
                "full_screen" => Box::new(ToggleFullScreen),
                "explain" => Box::new(Explain),
                "mail" => Box::new(ToggleMail),
                "mail_add" => Box::new(AddMail),
                "side" => Box::new(ToggleSide),
                "plugins" => Box::new(TogglePanel),
                _ => continue,
            };
            // The settings checked the key; GPUI reads it once more its own way, and a key it
            // cannot read must not end the program.
            match bound(chord, action, cx) {
                Some(binding) => bindings.push(binding),
                None => log::warn!("keys.{name}: \"{chord}\" is not a key this window can take: left out"),
            }
        }
    }
    bindings
}

/// `chord` doing `action`, read as GPUI reads keys on this system; none for a key it cannot read.
fn bound(chord: &str, action: Box<dyn gpui::Action>, cx: &App) -> Option<KeyBinding> {
    KeyBinding::load(chord, action, None, false, None, cx).ok()
}

/// The plugins' keys: `[plugins.NAME] keys` show the plugin; the keys of its views given
/// (`shared`, from [`Config::view_keys`]) show that view.
fn plugin_bindings(
    plugins: &std::collections::BTreeMap<String, unifyterm_config::Plugin>,
    shared: &[unifyterm_config::ViewKey],
    cx: &App,
) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    let whole = plugins.iter().flat_map(|(name, plugin)| plugin.keys.iter().map(move |chord| (name, None, chord)));
    let views = shared.iter().filter(|one| one.given()).map(|one| (&one.plugin, Some(one.view.clone()), &one.key));
    for (name, view, chord) in whole.chain(views) {
        match bound(chord, Box::new(ShowPlugin { name: name.clone(), view }), cx) {
            Some(binding) => bindings.push(binding),
            None => log::warn!("plugins.{name}: \"{chord}\" is not a key this window can take: left out"),
        }
    }
    bindings
}

/// All of the window's keys, with the keys of the plugins' views given (`shared`).
pub(crate) fn window_bindings(config: &Config, shared: &[unifyterm_config::ViewKey], cx: &App) -> Vec<KeyBinding> {
    let mut bindings = key_bindings(&config.keys, cx);
    bindings.extend(plugin_bindings(&config.plugins, shared, cx));
    bindings
}

/// The plugins of `config`, the ones that start with the window started; `text` finds whether
/// the settings' font draws Nerd Font icons.
fn start_plugins(config: &Config, text: &gpui::TextSystem) -> plugins::Plugins {
    let data = unifyterm_history::data_directory().inspect_err(|error| log::warn!("plugins: {error:#}")).ok();
    let given = plugins::Given::of(config, nerd_font(text, &config.font));
    plugins::Plugins::start(&config.plugins, &given, data.as_deref(), env!("CARGO_PKG_VERSION"))
}

/// Whether a font draws Nerd Font icons, as the window finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NerdFont {
    Drawn,
    NotDrawn,
}

/// Two of the Nerd Font icons (a folder, a file): a font that has both draws them.
const NERD_ICONS: [char; 2] = ['\u{f07b}', '\u{f15b}'];
/// A character no font has (the last of a private plane): what a font draws for a glyph it lacks.
const NO_GLYPH: char = '\u{10fffd}';

/// Whether `font.family`, or one of `font.fallbacks`, has the Nerd Font icons' glyphs: the glyphs
/// are looked for, not the font's name ("Maple Mono NF CN" has them, "Maple Mono CN" has not; a
/// plain font with "Symbols Nerd Font Mono" among its fallbacks draws them too). A family the
/// system does not have is passed over (names as the system matches them, case aside): GPUI would
/// draw another font in its place.
pub(crate) fn nerd_font(text: &gpui::TextSystem, font: &unifyterm_config::FontConfig) -> NerdFont {
    let installed = text.all_font_names();
    let families = std::iter::once(&font.family).chain(&font.fallbacks);
    let drawn =
        families.filter(|family| installed.iter().any(|name| name.eq_ignore_ascii_case(family))).any(|family| {
            let id = text.resolve_font(&gpui::font(SharedString::from(family.clone())));
            // A glyph the font lacks is an error on macOS and Linux; on Windows GPUI gives the font's
            // ".notdef" box for it (glyph 0) as if found, so the icon must not be drawn as that box is.
            let lacking = text.typographic_bounds(id, px(16.), NO_GLYPH).ok();
            NERD_ICONS
                .iter()
                .all(|icon| text.typographic_bounds(id, px(16.), *icon).is_ok_and(|drawn| Some(drawn) != lacking))
        });
    if drawn { NerdFont::Drawn } else { NerdFont::NotDrawn }
}

/// Lets a release build print to the console it was started from. It is a
/// window program there (so that no console opens with it), which starts
/// with no console of its own: without this, `--help` in a terminal would
/// print nothing. Output that is redirected to a file or a pipe is not
/// affected.
#[cfg(all(windows, not(debug_assertions)))]
fn use_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    /// The process that started this one.
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: AttachConsole takes a process id by value and has no other
    // preconditions; when there is no parent console it fails and changes nothing.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn use_parent_console() {}

/// Prints to stdout. A reader that has gone away (a closed pipe) is not an
/// error worth a panic, which is what `print!` makes of it: the text is
/// dropped.
fn say(text: &str) {
    use std::io::Write as _;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

/// Prints to stderr, with the same care as [`say`].
fn complain(text: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr().lock(), "{APP_NAME}: {text}");
}

/// The settings file: the one `--config` names, else the default one; with it, the file as the
/// tabs' programs name it, whatever directory they are in.
///
/// The programs the window starts (plugins, agents) read it too, as its tabs do (`FILE_VARIABLE`
/// where a tab's program starts): a `ut md` a plugin runs takes the Markdown theme of these
/// settings. Not named: the default file, whatever this process was given.
fn settings_file(named: Option<PathBuf>) -> (Option<PathBuf>, Option<SettingsFile>) {
    let asked = if named.is_some() { Asked::WithConfig } else { Asked::Default };
    let path = named.or_else(Config::default_path);
    let file = path
        .as_deref()
        .map(|path| SettingsFile { path: std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()), asked });
    let given = file.as_ref().filter(|file| file.asked == Asked::WithConfig).map(|file| file.path.clone().into());
    if unifyterm_process::give_children(vec![(unifyterm_config::FILE_VARIABLE.into(), given)]).is_err() {
        log::warn!("the programs the window starts were given their settings file before");
    }
    (path, file)
}

fn main() {
    use_parent_console();
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(Early::Print(text)) => {
            say(&format!("{text}\n"));
            return;
        }
        Err(Early::Usage(problem)) => {
            complain(&format!("{problem}\n{USAGE}"));
            std::process::exit(2);
        }
    };
    if let Some(file) = &args.replay {
        match replay(file, args.size.unwrap_or(REPLAY_SIZE)) {
            Ok(text) => say(&text),
            Err(error) => {
                complain(&format!("{error:#}"));
                std::process::exit(1);
            }
        }
        return;
    }
    // The person's PATH, asked of their login shell once, away from the window: the programs the
    // window starts (plugins, agents, mail.on_new) all run with it.
    std::thread::spawn(|| drop(unifyterm_process::person_path()));
    let directory = match tab_directory(args.cwd.as_deref(), dirs::home_dir()) {
        Ok(directory) => directory,
        Err(problem) => {
            complain(&format!("{problem}\n{USAGE}"));
            std::process::exit(2);
        }
    };
    logging::init();
    // A settings file with a mistake does not keep the terminal from
    // opening: it opens with the defaults and says what is wrong.
    let (path, file) = settings_file(args.config);
    let (config, mut notices) = match path.as_deref().map(Config::load) {
        // The file is not touched: put right, it is used again (your mailboxes are in it).
        Some(Err(error)) => {
            (Config::default(), vec![format!("settings not used (the file is kept as it is): {error:#}")])
        }
        Some(Ok(config)) => {
            let said = config.keys_given_way.clone();
            (config, said)
        }
        None => (Config::default(), Vec::new()),
    };
    let themes = file.as_ref().map(|file| unifyterm_config::themes::directory(&file.path));
    let config::Made { theme, pictures, prompt, effects } =
        config::theme(&config, themes.as_deref()).unwrap_or_else(|error| {
            notices.push(format!("theme not used: {error:#}"));
            config::own(&config)
        });
    let (commands, told) = Commands::prepare(&config.commands);
    notices.extend(told);
    // The commands, and the prompt, in every shell as the settings say (`commands.everywhere`).
    shell::everywhere(&config.commands, path);
    // The history and the hooks that feed it go together: one without the other is no use.
    let (recorder, hooks) = if config.history.enabled {
        let opened = unifyterm_history::default_path().and_then(|path| recorder::Recorder::start(&path));
        match opened.and_then(|recorder| Ok((recorder, Hooks::prepare()?))) {
            Ok((recorder, hooks)) => (Some(recorder), Some(hooks)),
            Err(error) => {
                notices.push(format!("the command history is not in use: {error:#}"));
                (None, None)
            }
        }
    } else {
        (None, None)
    };
    let ut = commands.as_ref().and_then(|commands| Some((Commands::program().ok()?, commands.names().to_vec())));
    let (helper, told) = helper::Helper::new(&config.ai, ut, commands.as_ref().map(Commands::directory));
    notices.extend(told);
    // What is behind the text is settled when the window opens: it reads the wallpaper then.
    let settings = Arc::new(Settings { config, theme, backdrop: Backdrop::Color, prompt, effects });
    let helper = Arc::new(helper);
    let start = Start {
        settings,
        pictures,
        commands,
        recorder,
        hooks,
        directory,
        file,
        helper,
        command: args.command,
        notices,
    };

    gpui_platform::application().run(move |cx: &mut App| open(start, cx));
}

/// Opens the window for `start`, with its keys; the program ends with the window.
fn open(start: Start, cx: &mut App) {
    inbox::page::install(cx);
    // GPUI's own motion (an element's animation) stops with UnifyTerm's: off, or the system asks for less.
    cx.set_reduce_motion(!start.settings.effects.any());
    let bindings = window_bindings(&start.settings.config, &start.settings.config.view_keys(&|_| None), cx);
    cx.bind_keys(bindings);
    let bounds = Bounds::centered(None, size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)), cx);
    let own_bar = TitleBar::choose(&start.settings.config.window) == TitleBar::Tabs;
    let options = WindowOptions {
        window_background: Behind::of(&start.settings.theme).appearance(),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: own_bar,
            traffic_light_position: own_bar.then(|| point(px(TRAFFIC_LIGHTS_AT.0), px(TRAFFIC_LIGHTS_AT.1))),
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| cx.new(|cx| Workspace::new(start, window, cx)));
    // A window that cannot be opened leaves nothing to do: the program ends, saying why.
    cx.spawn(async move |cx| {
        if let Err(error) = opening.await {
            log::error!("open the window: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    cx.activate(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This system, as GPUI names it, for keys written as on it.
    pub(crate) const OS: gpui::OperatingSystem = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else if cfg!(windows) {
        gpui::OperatingSystem::Windows
    } else {
        gpui::OperatingSystem::Linux
    };

    /// What `key_bindings` makes of `keys`, in an App of GPUI's own for tests.
    fn bound_keys(keys: &config::KeysConfig) -> Vec<KeyBinding> {
        gpui::TestAppContext::single().update(|cx| key_bindings(keys, cx))
    }

    #[test]
    fn the_window_tells_of_what_agents_sent_after_it_opened_once_each() {
        let folder = tempfile::tempdir().expect("a folder");
        let journal = folder.path().join(unifyterm_plugin::sent::FILE);
        let line = |at: i64, what: &str| {
            format!("{{\"atMs\":{at},\"owner\":\"mail:me@example.com\",\"by\":\"claude\",\"what\":\"{what}\"}}\n")
        };
        let write = |text: &str, nudge: u64| {
            let mut all = std::fs::read_to_string(&journal).unwrap_or_default();
            all.push_str(text);
            std::fs::write(&journal, all).expect("written");
            // A change the file's time shows, however coarse the disk's clock.
            let file = std::fs::File::options().write(true).open(&journal).expect("open");
            file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(nudge)).expect("its time");
        };
        write(&line(1, "before the window"), 0);
        let mut sent = AgentsSent::from_now(Some(folder.path()));
        assert_eq!(sent.newer(), None, "what was sent before is not told");
        let now = unifyterm_history::now_ms();
        write(&line(now + 10, "first"), 5);
        write(&line(now + 20, "second"), 10);
        assert_eq!(sent.newer().map(|told| told.what), Some("second".into()), "the newest is told");
        assert_eq!(sent.newer(), None, "once");
        write(&line(now + 15, "late, from a slower clock"), 12);
        assert_eq!(
            sent.newer(),
            None,
            "the file changed, nothing newer than what was told: the newest is not told again"
        );
        write(&line(now + 30, "third"), 15);
        assert_eq!(sent.newer().map(|told| told.what), Some("third".into()));
        assert_eq!(AgentsSent::from_now(None).newer(), None, "no data directory: nothing");
    }

    /// The keys bound to `action` in `bindings`, as GPUI writes them.
    fn keys_of(bindings: &[KeyBinding], action: &dyn gpui::Action) -> Vec<String> {
        bindings
            .iter()
            .filter(|binding| binding.action().partial_eq(action))
            .map(|binding| binding.keystrokes().iter().map(|keystroke| keystroke.unparse(OS)).collect())
            .collect()
    }

    #[test]
    fn full_screen_has_its_keys() {
        let bindings = bound_keys(&config::KeysConfig::default());
        let wanted: &[&str] =
            if cfg!(target_os = "macos") { &["cmd-enter", "ctrl-cmd-f"] } else { &["f11", "alt-enter"] };
        assert_eq!(keys_of(&bindings, &ToggleFullScreen), wanted);
    }

    #[test]
    fn a_pointer_calls_or_keeps_the_row_of_tabs_only_from_inside_the_window() {
        let window = size(px(960.), px(620.));
        let at = |x: f32, y: f32| Pointer::at(point(px(x), px(y)), window);
        assert_eq!(at(300., 0.), Pointer::AtTheEdge);
        assert_eq!(at(300., 10.), Pointer::AtTheEdge);
        assert_eq!(at(300., 11.), Pointer::OnTheRow);
        assert_eq!(at(300., 58.), Pointer::OnTheRow, "the row and 12 pixels under it");
        assert_eq!(at(300., 59.), Pointer::Elsewhere);
        assert_eq!(at(300., 400.), Pointer::Elsewhere);
        // Outside the window, above it too: the row is neither called nor kept.
        for (x, y) in [(300., -1.), (300., -400.), (-5., 5.), (960., 5.), (300., 620.), (2000., 30.)] {
            assert_eq!(at(x, y), Pointer::Elsewhere, "({x}, {y})");
        }
    }

    #[test]
    fn every_default_key_of_every_system_is_one_the_window_takes() {
        // Each command of the settings has an action here, on both tables of defaults.
        for (name, elsewhere, mac) in unifyterm_config::DEFAULT_KEYS {
            for chord in elsewhere.iter().chain(mac) {
                assert!(gpui::Keystroke::parse(chord).is_ok(), "keys.{name}: {chord}");
            }
        }
        let defaults = config::KeysConfig::default();
        let bound = bound_keys(&defaults);
        let given: usize = defaults.all().iter().map(|(_, chords)| chords.len()).sum();
        assert_eq!(bound.len(), given, "a key table entry for every key the settings give");
    }

    #[test]
    fn the_settings_keys_are_the_windows_keys() {
        let settings = Config::parse("[keys]\nagents = [\"ctrl-alt-g\", \"f9\"]\nexplain = []\ntab_bar = [\"ctrl--\"]")
            .expect("settings");
        let bound = bound_keys(&settings.keys);
        assert_eq!(keys_of(&bound, &ToggleAgents), ["ctrl-alt-g", "f9"], "the settings' keys, not the default one");
        assert!(keys_of(&bound, &Explain).is_empty(), "no key: no key does it");
        assert_eq!(keys_of(&bound, &ToggleTabBar), ["ctrl--"], "the minus key");
        assert!(!keys_of(&bound, &NewTab).is_empty(), "the others keep theirs");
        // Every form the settings keep a key in is one GPUI reads.
        for typed in ["ctrl-alt-escape", "cmd-shift-pagedown", "alt-[", "ctrl-+", "ctrl-shift-space", "f35", "ctrl-1"] {
            let kept = unifyterm_config::chord::chord(typed).expect(typed);
            assert!(gpui::Keystroke::parse_with_os(&kept, OS).is_ok(), "{kept}");
        }
    }

    #[test]
    fn the_version_names_the_commit() {
        let line = version();
        let commit = line
            .strip_prefix(&format!("{APP_NAME} {} (", env!("CARGO_PKG_VERSION")))
            .and_then(|rest| rest.strip_suffix(')'))
            .expect(&line);
        assert!(commit == "unknown" || (commit.len() == 7 && commit.chars().all(|c| c.is_ascii_hexdigit())), "{line}");
    }
    fn args(list: &[&str]) -> Result<Args, Early> {
        parse_args(list.iter().map(ToString::to_string))
    }

    #[test]
    fn no_arguments_is_the_shell_and_the_default_settings() {
        assert_eq!(args(&[]), Ok(Args::default()));
    }

    #[test]
    fn everything_after_e_is_the_programs() {
        let parsed = args(&["--config", "c.toml", "-e", "nvim", "--config", "-e", "x"]).unwrap();
        assert_eq!(parsed.config, Some("c.toml".into()));
        assert_eq!(parsed.command, Some(("nvim".into(), vec!["--config".into(), "-e".into(), "x".into()])));
    }

    #[test]
    fn the_tabs_start_at_home_unless_a_directory_is_asked_for() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let at_home = Some(home.path().to_path_buf());
        // Whatever directory the program itself was started in (the tests': the crate's) is not used.
        assert_eq!(tab_directory(None, at_home.clone()), Ok(home.path().to_path_buf()));
        assert_ne!(tab_directory(None, at_home.clone()).ok(), std::env::current_dir().ok());
        assert_eq!(tab_directory(Some(other.path()), at_home.clone()), Ok(other.path().to_path_buf()));
        let relative = tab_directory(Some(std::path::Path::new(".")), at_home.clone()).unwrap();
        assert!(relative.is_absolute(), "a relative one is taken from where the command was typed: {relative:?}");
        let missing = other.path().join("not-there");
        let refused = tab_directory(Some(&missing), at_home).unwrap_err();
        assert!(refused.starts_with("--cwd ") && refused.ends_with(": not a directory"), "{refused}");
        // An account whose home directory is gone still gets a tab: where the program was started.
        assert_eq!(tab_directory(None, Some(missing)).ok(), std::env::current_dir().ok());
        assert_eq!(tab_directory(None, None).ok(), std::env::current_dir().ok());

        assert_eq!(args(&["--cwd", "work", "-e", "sh"]).unwrap().cwd, Some("work".into()));
        assert_eq!(args(&["--cwd"]), Err(Early::Usage("--cwd needs a directory".into())));
        assert_eq!(args(&["-e", "sh", "--cwd", "x"]).unwrap().cwd, None, "after -e it is the program's");
    }

    #[test]
    fn mistakes_and_questions_do_not_open_a_window() {
        assert_eq!(args(&["--config"]), Err(Early::Usage("--config needs a file".into())));
        assert_eq!(args(&["-e"]), Err(Early::Usage("-e needs a program".into())));
        assert_eq!(args(&["--nope"]), Err(Early::Usage("unknown argument: --nope".into())));
        assert_eq!(args(&["--help"]), Err(Early::Print(USAGE.into())));
        assert!(matches!(args(&["-V"]), Err(Early::Print(text)) if text.starts_with("UnifyTerm ")));
    }

    #[test]
    fn a_replay_prints_the_screen_the_bytes_draw() {
        assert_eq!(parse_size("100x30"), Some((100, 30)));
        assert_eq!(parse_size("0x30"), None);
        assert_eq!(parse_size("100"), None);
        assert_eq!(parse_size("ax3"), None);
        let parsed = args(&["--replay", "out.bin", "--size", "20x3"]).unwrap();
        assert_eq!((parsed.replay, parsed.size), (Some("out.bin".into()), Some((20, 3))));
        assert!(matches!(args(&["--size", "big"]), Err(Early::Usage(text)) if text.contains("big")));

        let file = std::env::temp_dir().join(format!("unifyterm-replay-test-{}.bin", std::process::id()));
        std::fs::write(&file, "one\r\n\x1b[31mtwo\x1b[0m  \r\n\x1b[1;1HONE").unwrap();
        assert_eq!(replay(&file, (20, 3)).unwrap(), "ONE\ntwo\n\n");
        std::fs::remove_file(&file).unwrap();
        assert!(replay(&file, (20, 3)).is_err(), "the file is gone");
    }

    #[test]
    fn a_tab_is_named_after_its_program() {
        assert_eq!(tab_name(r"C:\Program Files\PowerShell\7\pwsh.exe"), "pwsh");
        assert_eq!(tab_name("/bin/zsh"), "zsh");
        assert_eq!(tab_name(r"C:\Program Files\Neovim\bin\nvim.EXE"), "nvim", "whatever the letters' case");
        assert_eq!(tab_name("notes.exe.txt"), "notes.exe.txt", "only a last .exe is the program's");
        assert!(names_a_program(r"C:\Windows\System32\cmd.exe") && names_a_program("nvim.EXE"));
        assert!(!names_a_program("vim README.md") && !names_a_program("pwsh"));
        assert_eq!(tab_name("nvim"), "nvim");
    }

    #[test]
    fn a_long_title_is_cut() {
        assert_eq!(tab_title("short"), "short");
        let cut = tab_title(&"长".repeat(40));
        assert_eq!(cut.chars().count(), TAB_TITLE_CHARS);
        assert!(cut.ends_with('…'));
    }
}

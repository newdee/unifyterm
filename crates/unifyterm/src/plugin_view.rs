//! A plugin's view, in place of the terminal as the mail is (`docs/plan-plugins.md`): an inbox
//! whose items, conversations, files and actions come from the plugin. The side has its views and
//! filters; the list, the conversation and the keys are the mail's ([`crate::inbox`]). What is
//! asked goes to the plugin's thread and the answer comes back to the view; nothing waits for it.
//!
//! Opening a conversation is reading it: whether the plugin marks it read is its own (it then says
//! the new count). An action that sends anything is asked first.
//!
//! A view of the kind `agenda` is drawn as a calendar instead ([`agenda`]): the side has the small
//! month under the views, the rest the day or the week. An action whose input is a form opens it
//! over the view ([`form`]).

mod agenda;
pub(crate) mod chart;
mod form;
mod log;
mod preview;
mod sources;
mod stats;
pub(crate) mod table;
mod threads;
mod timeline;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, ListAlignment, ListScrollEvent,
    ListState, MouseButton, ScrollHandle, ScrollStrategy, SharedString, UniformListScrollHandle, WeakEntity, Window,
    div, prelude::*, px, uniform_list,
};
use unifyterm_plugin::manifest::Input;
use unifyterm_plugin::manifest::{Action, Manifest, Scope, View, ViewKind};
use unifyterm_plugin::runtime::{Answer, Ask, Request};
use unifyterm_plugin::types::{
    ActionRunParams, Compose, EventsListParams, FileGetParams, Item, ItemsListParams, Level, LogCloseParams,
    LogOpenParams, Message, RowGetParams, SeriesListParams, TabOpen, Thread, ThreadGetParams, Waiting,
};

use crate::inbox::body::{Body, Open};
use crate::inbox::keys::{self as inbox, Direction, Facts, Key, Mode, Outcome, Shape, Side, Step, Use, Zone, Zones};
use crate::inbox::look::{self, Colors, Widths};
use crate::plugins::{Shown, State};
use crate::terminal::{Backdrop, Settings};
use crate::{seen_through, solid};

/// No rules: a plugin's views before it says hello, or a plugin with none (0.26).
static NO_RULES: std::collections::BTreeMap<String, unifyterm_plugin::manifest::Rule> =
    std::collections::BTreeMap::new();

/// Scrolls a list of lines `height` high the least that brings line `at` into sight: up to it
/// when it is above what shows, down to it when below, not at all when it shows.
fn reveal(scroll: &UniformListScrollHandle, at: usize, height: f32) {
    let top = -scroll.0.borrow().base_handle.offset().y;
    let strategy = if px(height) * at < top { ScrollStrategy::Top } else { ScrollStrategy::Bottom };
    scroll.scroll_to_item(at, strategy);
}

/// The longest the view waits for an answer before it says there is none: longer than the plugin
/// is given, so that what the plugin's thread says of it (stuck, maybe done) is what is shown.
const ANSWER_MOST: Duration = Duration::from_secs(30);
const ACTION_ANSWER_MOST: Duration = Duration::from_secs(unifyterm_plugin::runtime::ACTION_WAIT.as_secs() + 15);

/// The share of a table's height its chart takes, and the least it takes (0.23).
/// How high the log's volume is drawn (0.26).
const VOLUME_HEIGHT: f32 = 48.;
/// The tallest a file the details of a row show is drawn (0.38), in pixels.
const DETAILS_TALLEST: f32 = 600.;
/// How tall a picture in the details may be for each point of their width (0.40): a page of a
/// book is about 1.3 times as tall as wide.
const DETAILS_TALL_SHARE: f32 = 1.5;
/// The steps of width the details' file is drawn at, in pixels (0.40); and the least, which is
/// what it was always drawn at before (300 points, two pixels each).
const DETAILS_PIXELS_STEP: f32 = 200.;
const DETAILS_PIXELS_LEAST: u32 = 600;
/// The size of a row's details in a format (Markdown, HTML, JSON, a diff), in pixels.
const DETAILS_WORDS: f32 = 12.5;
const CHART_SHARE: f32 = 1. / 3.;
const CHART_LEAST: f32 = 140.;

/// The lines a log view keeps unless the settings say otherwise.
pub(crate) const LOG_KEEP_DEFAULT: usize = log::KEEP_DEFAULT;

/// What the view tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PluginEvent {
    /// q: the terminal again.
    Leave,
    /// A command to run in a new tab: an action's answer asked for it, and the person said yes.
    OpenTab { title: String, command: Vec<String> },
}

/// Whether the window shows the view now: a log's stream is read only while it is seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    Yes,
    No,
}

/// When what follows the row at the cursor (its details, the chart below) is asked for: only when it
/// is another row than the one shown (the cursor moved), or again (the rows were read again, the
/// details shown again: what they say may have changed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowRead {
    OfAnother,
    Again,
}

impl RowRead {
    /// Whether what follows `row` is asked for, `had` being the row of what shows (none: nothing shows).
    fn asks(self, had: Option<&str>, row: &str) -> bool {
        self == Self::Again || had != Some(row)
    }
}

/// What a confirmation does on `y`: runs the plugin's action as it was when asked (on what was
/// chosen then, with what was written), or opens the tab an action's answer asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pending {
    Run(ActionRunParams),
    Tab(TabOpen),
    /// An entry of a sources view removed, and the secrets its fields named.
    Remove {
        view: String,
        id: String,
        secrets: Vec<String>,
    },
}

/// How long the question before a tab is shown before `y` answers it: a key pressed as it came
/// up was meant for what was there before.
const TAB_ASK_LEAST: Duration = Duration::from_millis(400);

/// What is being written: the words, and where they go, taken when the writing began (the
/// plugin's action, on the view and the item chosen then; its title, and what is asked before it
/// is sent). It goes there, asked so, whatever is chosen or running when it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Writing {
    to: ActionRunParams,
    title: String,
    ask: String,
    body: String,
}

impl Writing {
    /// Whether it stays while `chosen` shows: an answer belongs to its item, something new to
    /// nothing chosen (as the mail's answer and new mail).
    fn stays_with(&self, chosen: Option<&str>) -> bool {
        self.to.item.is_none() || self.to.item.as_deref() == chosen
    }

    /// Whether it is still what `sent` sent: the same place and the same words.
    fn is(&self, sent: &ActionRunParams) -> bool {
        let words = sent.compose.as_ref().map(|compose| compose.body.as_str());
        ActionRunParams { compose: None, ..sent.clone() } == self.to && words == Some(self.body.as_str())
    }
}

/// Which part of a table with a chart under it is drawn: both, or the one `z` was pressed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zoom {
    Both,
    Rows,
    Chart,
}

/// Whether a note is good news.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Fine,
    Wrong,
}

/// What the view reads of the plugin: each answers with its own kind of answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Items,
    Thread,
    Rows,
    Details,
    Stats,
    Series,
    Spans,
    Sources,
    Week,
    Log,
}

impl Read {
    /// Whether `answer` is the kind this read asks for.
    const fn answered_by(self, answer: &Answer) -> bool {
        matches!(
            (self, answer),
            (Self::Items, Answer::List(_))
                | (Self::Thread, Answer::Thread(_))
                | (Self::Rows, Answer::Rows(_))
                | (Self::Details, Answer::Row(_))
                | (Self::Stats, Answer::Stats(_))
                | (Self::Series, Answer::Series(_))
                | (Self::Spans, Answer::Spans(_))
                | (Self::Sources, Answer::Sources(_))
                | (Self::Week, Answer::Events(_))
                | (Self::Log, Answer::LogOpened(_))
        )
    }
}

/// What `read` got: the answer, when it is of the kind asked; else what the note says of it.
fn answer_of(read: Read, got: Result<Answer, String>) -> Result<Answer, String> {
    let said = match got {
        Ok(answer) if read.answered_by(&answer) => return Ok(answer),
        Ok(_) => "the plugin answered something else".to_owned(),
        Err(why) => why,
    };
    // The line of numbers is read beside the view's own list: its failure says whose it is.
    Err(if read == Read::Stats { format!("stats: {said}") } else { said })
}

/// What the view says under it, and whether it is good news.
type Note = (String, Tone);
/// A read that failed, and what the note said of it.
type Failed = (Read, String);

/// The note, and the failed read it says, after `read` went well: that read's failure taken back
/// while the note still says it; a note said since (an action's) kept.
fn note_after_read(note: Option<Note>, failed: Option<Failed>, read: Read) -> (Option<Note>, Option<Failed>) {
    match failed {
        Some((of, said)) if of == read => {
            let note = note.filter(|(text, _)| *text != said);
            (note, None)
        }
        failed => (note, failed),
    }
}

/// A plugin's view.
pub(crate) struct PluginView {
    pub(crate) focus: FocusHandle,
    settings: Arc<Settings>,
    /// The plugin's name in the settings, and its mark and title as its button shows them.
    name: String,
    mark: String,
    title: String,
    /// Where what is asked goes, while the plugin is started.
    asks: Option<Sender<Request>>,
    /// The plugin's own folder: a file it hands over is opened only from there.
    folder: Option<PathBuf>,
    manifest: Option<Manifest>,
    /// How the plugin is, while it is not up: why the view is empty.
    status: String,
    /// The view shown, of the plugin's, and its filter.
    view: usize,
    filter: usize,
    items: Vec<Item>,
    chosen: Option<String>,
    thread: Option<Thread>,
    /// The conversations read: one chosen again shows at once while it is read anew.
    kept: threads::Kept,
    /// The messages whose quoted part shows.
    quotes_open: HashSet<String>,
    /// The messages' words as read into blocks, and the images they name.
    bodies: crate::inbox::body::Bodies,
    pictures: crate::pictures::Pictures,
    nav: inbox::Nav<Pending>,
    /// What is being written, and what an input method is still composing.
    writing: Option<Writing>,
    composing: String,
    /// Where what is typed goes, as last laid out: an input method shows its list there.
    input_bounds: Option<gpui::Bounds<gpui::Pixels>>,
    /// What was written is on its way: it is not sent again till the plugin answers.
    sending: bool,
    note: Option<Note>,
    /// The read that failed last and what the note said of it: that read going well takes it back.
    failed_read: Option<Failed>,
    /// How many lists, and conversations, have been asked for: an answer to one asked before the
    /// last is of what no longer shows (another view, another item), and is let go.
    lists_asked: u64,
    /// Whose rows the view shown lists (0.41): the `of` of the action's `open` that brought the
    /// person here, asked for with each of its lists and numbers; none once another view is shown.
    of: Option<String>,
    threads_asked: u64,
    /// The last conversation asked that the plugin answered: below the asked, one is being read.
    threads_answered: u64,
    stream: ScrollHandle,
    list_scroll: ScrollHandle,
    overlay_scroll: ScrollHandle,
    widths: Widths,
    /// The calendar, when the view shown is an agenda.
    agenda: agenda::Agenda,
    /// The form being filled, over the view.
    filling: Option<form::Filling>,
    /// The table, when the view shown is one (a sources view's entries too), and its rows' scroll.
    table: table::Table,
    /// A sources view's entries as the plugin last listed them; how many saves were asked.
    sources: Vec<unifyterm_plugin::types::Source>,
    /// The agents' proposals it last listed, waiting for the person.
    proposals: Vec<unifyterm_plugin::types::Proposal>,
    entries_asked: u64,
    /// Where a table's or a timeline's rows are scrolled to: one of them shows at a time.
    rows_scroll: UniformListScrollHandle,
    /// The log, when the view shown is one; the numbers of the lines its list shows (fixed while
    /// it is stopped), and the list, which keeps to the newest line while it follows.
    log: log::Log,
    log_rows: Vec<u64>,
    log_list: ListState,
    /// The chart, when the view shown is one (or a table with one under it), and its values' scroll.
    chart: chart::Chart,
    /// The line of numbers over the view (0.25).
    stats: stats::Stats,
    /// The timeline, when the view shown is one (0.26).
    timeline: timeline::Timeline,
    /// Each tree's view laid flat or as a tree with `t`, by its id: kept while the window is open.
    shapes: HashMap<String, table::Shape>,
    /// The share of the room each table's details take, as the person moved the line between them
    /// (0.40: `<` `>`, or dragging it), by the view's id: kept while the window is open.
    details_shares: HashMap<String, f64>,
    /// The window's pixels to a point, as last drawn: what a picture in the details is drawn at.
    scale: f32,
    /// The window's height, as last drawn, in points: the room a preview has.
    room_height: f32,
    /// The file an action asked to show whole in place of the view (0.40), while it shows; how
    /// many have been shown (each its number); where its text is scrolled to.
    preview: Option<preview::Preview>,
    previews: u64,
    preview_scroll: ScrollHandle,
    /// A video's frames no longer shown: let go of by the window when it draws next.
    frames_gone: Vec<Arc<gpui::RenderImage>>,
    /// Which part of a table with a chart under it fills the view (`z`), if one does.
    zoom: Zoom,
    chart_scroll: ScrollHandle,
    /// The place after the last of the log's lines in sight (as the list last said, scrolled).
    log_seen_end: usize,
    seen: Seen,
    /// The width other columns take beside the view (the plugins' column, the agents'): its
    /// layout is of what is left.
    beside: f32,
    /// When the question before a tab was first drawn: `y` counts only a while after it could be seen.
    tab_drawn_at: Option<std::time::Instant>,
    /// Which run of the plugin the view knows: another run has none of the streams of the one before.
    run: u64,
    /// The calendar's day and week, and a form's fields, keep the one chosen in sight.
    day_follow: agenda::Follows,
    week_follow: agenda::Follows,
    form_follow: crate::follow::Follow<usize>,
}

impl EventEmitter<PluginEvent> for PluginView {}

impl PluginView {
    pub(crate) fn new(name: &str, settings: Arc<Settings>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            settings,
            name: name.to_owned(),
            mark: String::new(),
            title: name.to_owned(),
            asks: None,
            folder: None,
            manifest: None,
            status: "starting…".to_owned(),
            view: 0,
            filter: 0,
            items: Vec::new(),
            chosen: None,
            thread: None,
            kept: threads::Kept::default(),
            quotes_open: HashSet::new(),
            bodies: crate::inbox::body::Bodies::default(),
            pictures: crate::pictures::Pictures::default(),
            nav: inbox::Nav::default(),
            writing: None,
            composing: String::new(),
            input_bounds: None,
            sending: false,
            note: None,
            failed_read: None,
            lists_asked: 0,
            of: None,
            threads_asked: 0,
            threads_answered: 0,
            stream: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            overlay_scroll: ScrollHandle::new(),
            widths: Widths::initial(),
            agenda: agenda::Agenda::new(chrono::Local::now().date_naive()),
            filling: None,
            table: table::Table::default(),
            sources: Vec::new(),
            proposals: Vec::new(),
            entries_asked: 0,
            rows_scroll: UniformListScrollHandle::new(),
            log: log::Log::default(),
            log_rows: Vec::new(),
            log_list: Self::log_list(cx),
            chart: chart::Chart::default(),
            stats: stats::Stats::default(),
            timeline: timeline::Timeline::default(),
            shapes: HashMap::new(),
            details_shares: HashMap::new(),
            scale: 1.,
            room_height: 0.,
            preview: None,
            previews: 0,
            preview_scroll: ScrollHandle::new(),
            frames_gone: Vec::new(),
            zoom: Zoom::Both,
            chart_scroll: ScrollHandle::new(),
            log_seen_end: 0,
            seen: Seen::No,
            beside: 0.,
            tab_drawn_at: None,
            run: 0,
            day_follow: agenda::Follows::default(),
            week_follow: agenda::Follows::default(),
            form_follow: crate::follow::Follow::default(),
        }
    }

    /// The log's list: drawn from the newest line up; scrolled up by the person, the log stops.
    fn log_list(cx: &mut Context<'_, Self>) -> ListState {
        let list = ListState::new(0, ListAlignment::Bottom, px(600.));
        let view = cx.entity().downgrade();
        list.set_scroll_handler(move |scrolled: &ListScrollEvent, _, cx| {
            let _ = view.update(cx, |this, cx| {
                this.log_seen_end = scrolled.visible_range.end;
                if scrolled.is_scrolled
                    && scrolled.visible_range.end < scrolled.count
                    && this.log.follow == log::Follow::On
                {
                    this.log.stop();
                    cx.notify();
                }
            });
        });
        list
    }

    /// The plugin's name in the settings.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn use_settings(&mut self, settings: Arc<Settings>, cx: &mut Context<'_, Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// How the plugin is now: up with what it offers (the list is read when that is new), or not.
    pub(crate) fn use_plugin(
        &mut self,
        shown: &Shown,
        asks: Option<Sender<Request>>,
        folder: Option<PathBuf>,
        cx: &mut Context<'_, Self>,
    ) {
        // Told four times a second: drawn again only when what shows changed.
        let up = shown.state == State::Up;
        let status = if up { String::new() } else { shown.status(std::time::Instant::now()) };
        let manifest = if up { shown.manifest.clone() } else { None };
        let changed = status != self.status
            || manifest != self.manifest
            || (shown.icon.as_str(), shown.title.as_str()) != (self.mark.as_str(), self.title.as_str())
            || asks.is_some() != self.asks.is_some();
        (self.asks, self.folder) = (asks, folder);
        (self.mark, self.title, self.status) = (shown.icon.clone(), shown.title.clone(), status);
        // Started again, saying the same hello: another run all the same.
        let again = up && shown.run != self.run;
        if up {
            self.run = shown.run;
        }
        if manifest != self.manifest && !again && self.manifest.is_some() && manifest.is_some() {
            // The same run said it offers otherwise now (`manifest/changed`): what is shown stays.
            self.manifest_changed(manifest, cx);
        } else if manifest != self.manifest || again {
            let first = self.manifest.is_none();
            // Another run of the plugin (or none): a stream of the run before is gone with it.
            if !matches!(self.log.stream, log::Stream::Ended(_)) {
                self.log.stream = log::Stream::Closed;
            }
            // Nor is what it gave kept: this run may give otherwise.
            self.kept.clear();
            self.manifest = manifest;
            if self.manifest.is_some() {
                // First, the first view opened directly (one of one item has no item yet).
                if first || self.view >= self.views().len() {
                    let directly = self.views().iter().position(View::listed).unwrap_or(0);
                    (self.view, self.filter) = (directly, 0);
                }
                self.read_list(cx);
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// What the plugin offers changed while it runs: the view shown stays (by its id), with the
    /// filter chosen (by its name) and the item chosen, and is read again (a log's stream goes on);
    /// a filter gone, the first; the view gone, the first opened directly.
    fn manifest_changed(&mut self, manifest: Option<Manifest>, cx: &mut Context<'_, Self>) {
        let before = self.views().to_vec();
        self.manifest = manifest;
        match stay_at(&before, self.views(), self.view, self.filter) {
            Some((view, Some(filter))) => {
                (self.view, self.filter) = (view, filter);
                if !self.is_log() {
                    self.read_list(cx);
                }
            }
            Some((view, None)) => {
                self.view = view;
                self.set_filter(0, cx);
            }
            None => {
                let directly = self.views().iter().position(View::listed).unwrap_or(0);
                self.reset_view(directly, cx);
                self.read_list(cx);
            }
        }
    }

    /// The view `view` shown (its key, or the plugins' panel, opened it); one the plugin does not
    /// have, or one opened only from a row (it would have no item), changes nothing.
    pub(crate) fn open_view(&mut self, view: &str, cx: &mut Context<'_, Self>) {
        let Some(at) = self.views().iter().position(|shown| shown.id == view && shown.listed()) else { return };
        if at != self.view {
            self.switch_view(at, cx);
            self.nav.zone = Zone::List;
            self.read_list(cx);
            cx.notify();
        }
    }

    /// The id of the view shown, once the plugin has said hello.
    pub(crate) fn shown_view(&self) -> Option<String> {
        self.current_view().map(|view| view.id.clone())
    }

    /// The view `view` shown, at its item `item` (the plugins' column opened it there).
    pub(crate) fn open_at(&mut self, view: &str, item: String, cx: &mut Context<'_, Self>) {
        let Some(at) = self.views().iter().position(|shown| shown.id == view) else { return };
        self.switch_view(at, cx);
        self.nav.zone = Zone::List;
        if self.is_log() {
            self.log_of(Some(item), cx);
        } else if self.is_chart() {
            self.chart_of(Some(item), cx);
        } else if self.is_timeline() {
            self.timeline_of(Some(item), cx);
        } else {
            self.read_list(cx);
            self.choose(item, cx);
        }
        cx.notify();
    }

    /// The plugin said `view`'s items changed (`items`; none: any): when it is the one shown its list
    /// is read again, and the conversation open when it is among them (a new message, a draft an
    /// agent wrote), the cursor kept on the message it was on.
    pub(crate) fn view_changed(&mut self, view: &str, items: Option<&[String]>, cx: &mut Context<'_, Self>) {
        if self.current_view().is_none_or(|shown| shown.id != view) {
            return;
        }
        self.read_list(cx);
        if let Some(open) = self.chosen.clone()
            && opened_changed(&open, items)
            && !self.is_agenda()
        {
            self.read_thread_again(open, cx);
        }
    }

    /// Reads the conversation `id` again in place: the message at the cursor stays the one it was.
    fn read_thread_again(&mut self, id: String, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        self.threads_asked += 1;
        let asked = self.threads_asked;
        self.ask(Ask::Thread(ThreadGetParams { view: view.clone(), id }), cx, move |this, got, _| {
            this.thread_answered(&view, asked, got, threads::Cursor::Kept);
        });
    }

    fn views(&self) -> &[View] {
        self.manifest.as_ref().map_or(&[], |manifest| manifest.views.as_slice())
    }

    /// The views listed at the side, as places among the views: those opened directly, and the one
    /// shown when it is opened only from a row (it goes from the list when another is shown).
    fn listed_views(&self) -> Vec<usize> {
        listed_at(self.views(), self.view)
    }

    /// The zones the view has: [4] only where the plugin takes something written in it (an action
    /// of the view whose input is `compose`: an answer, something new); a feed's articles are read.
    fn zones(&self) -> Zones {
        self.current_view().map_or(Zones::Three, |view| zones_of(self.manifest.as_ref(), &view.id))
    }

    /// The views as the keys of [1] see them: a row of pills, the one shown pressed.
    fn side_facts(&self) -> Side {
        let listed = self.listed_views();
        let shown = listed.iter().position(|at| *at == self.view).unwrap_or(0);
        Side { count: listed.len(), first: 0, shown, shape: Shape::Row }
    }

    /// What a view is called at the side: a view of one item says which.
    fn view_label(&self, at: usize) -> String {
        let Some(view) = self.views().get(at) else { return String::new() };
        let item = if view.listed() || at != self.view {
            None
        } else {
            // The item a log or a chart is of (a table opened at a row has the row chosen, not an item).
            match view.kind {
                // The log's own title (the container's name) once it came, else the item.
                ViewKind::Log => self
                    .log
                    .item
                    .clone()
                    .map(|item| if self.log.title.is_empty() { item } else { self.log.title.clone() }),
                ViewKind::Chart => self.chart.item.as_deref().map(|item| self.item_name(item)),
                ViewKind::Timeline => self.timeline.item.as_deref().map(|item| self.item_name(item)),
                ViewKind::Inbox | ViewKind::Agenda | ViewKind::Table | ViewKind::Sources | ViewKind::Unknown => None,
            }
        };
        item.map_or_else(|| view.title.clone(), |item| format!("{} · {item}", view.title))
    }

    fn current_view(&self) -> Option<&View> {
        self.views().get(self.view)
    }

    /// Whether the view shown is a calendar.
    fn is_agenda(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Agenda)
    }

    fn colors(&self) -> Colors {
        Colors::of(&self.settings.theme)
    }

    /// Asks the plugin `ask`; `then` takes the answer (or why there is none) when it comes.
    fn ask(
        &mut self,
        ask: Ask,
        cx: &mut Context<'_, Self>,
        then: impl FnOnce(&mut Self, Result<Answer, String>, &mut Context<'_, Self>) + 'static,
    ) {
        // Every ask has its answer, `then`: one that cannot be asked is answered why at once.
        let Some(asks) = self.asks.clone() else {
            let why = format!("{} is not started", self.name);
            return then(self, Err(why), cx);
        };
        // An entry saved or removed waits as an action does (the plugin may read the feed first).
        let slow = matches!(ask, Ask::Action(_) | Ask::SourceSave(_) | Ask::SourceRemove { .. });
        let wait = if slow { ACTION_ANSWER_MOST } else { ANSWER_MOST };
        let (reply, answer) = std::sync::mpsc::channel();
        if asks.send(Request { ask, reply }).is_err() {
            let why = format!("{} has ended", self.name);
            return then(self, Err(why), cx);
        }
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_spawn(async move {
                    answer.recv_timeout(wait).unwrap_or_else(|_| Err("no answer came".to_owned()))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                then(this, got, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks for the line of numbers, when the view has one: of the whole view, or of the row at the
    /// cursor when it follows the row (no row: none asked, the numbers of the row before go).
    fn read_stats(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view() else { return };
        let Some(follows) = view.stats() else { return };
        let item = match follows {
            unifyterm_plugin::manifest::Follows::Row => {
                let row = self.table.current(&self.table_shown()).map(|row| row.id.clone());
                if row.is_none() {
                    // An answer still coming for the row before is let go too.
                    self.stats.asked += 1;
                    self.stats.read(Vec::new(), None);
                    return;
                }
                row
            }
            unifyterm_plugin::manifest::Follows::View | unifyterm_plugin::manifest::Follows::Unknown => None,
        };
        let Some(view) = self.current_view() else { return };
        let params = unifyterm_plugin::types::StatsGetParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            item: item.clone(),
            of: self.of.clone(),
        };
        self.stats.asked += 1;
        self.stats.asked_at = Some(std::time::Instant::now());
        // Asked for this row: moving on it does not ask again while the answer comes.
        self.stats.item.clone_from(&item);
        let asked = self.stats.asked;
        self.ask(Ask::Stats(params), cx, move |this, got, _| {
            if asked != this.stats.asked {
                return;
            }
            // Numbers that could not be read are not drawn: none rather than those of before.
            let stats = match this.read_said(Read::Stats, got) {
                Ok(Answer::Stats(list)) => list.stats,
                _ => Vec::new(),
            };
            this.stats.read(stats, item);
        });
    }

    /// What `read` got, when it is of the kind asked; its failure said in the note otherwise. Gone
    /// well, a failure of the same read said before is taken back (a list read again every few
    /// seconds that failed once does not say so for ever).
    fn read_said(&mut self, read: Read, got: Result<Answer, String>) -> Result<Answer, String> {
        let answer = answer_of(read, got);
        match &answer {
            Ok(_) => (self.note, self.failed_read) = note_after_read(self.note.take(), self.failed_read.take(), read),
            Err(said) => {
                self.failed_read = Some((read, said.clone()));
                self.note = Some((said.clone(), Tone::Wrong));
            }
        }
        answer
    }

    /// The numbers drawn: those of the row at the cursor only, when they follow the row.
    fn stats_shown(&self) -> &[unifyterm_plugin::types::Stat] {
        let follows = self.current_view().and_then(View::stats);
        let current = self.table.current(&self.table_shown()).map(|row| row.id.as_str());
        self.stats.shown(follows, current)
    }

    /// The numbers of the row at the cursor read, when they follow the row and it is another.
    fn read_stats_of_row(&mut self, cx: &mut Context<'_, Self>) {
        if self.current_view().and_then(View::stats) != Some(unifyterm_plugin::manifest::Follows::Row) {
            return;
        }
        let row = self.table.current(&self.table_shown()).map(|row| row.id.clone());
        if row != self.stats.item || self.stats.asked_at.is_none() {
            self.read_stats(cx);
        }
    }

    /// Reads the list of the view and filter shown, with the search; a calendar's week.
    fn read_list(&mut self, cx: &mut Context<'_, Self>) {
        // The line of numbers read again with the list: of the row at the cursor now, when it follows
        // the row (a row read later, another, asks again: `read_stats_of_row`).
        self.read_stats(cx);
        if self.is_agenda() {
            return self.read_week(cx);
        }
        if self.is_table() {
            self.read_rows(table::Page::First, cx);
            if self.chart_below() == Some(unifyterm_plugin::manifest::Follows::View) {
                self.read_series(cx);
            }
            return;
        }
        if self.is_sources() {
            return self.read_sources(cx);
        }
        if self.is_log() {
            return self.open_log(cx);
        }
        if self.is_chart() {
            return self.read_series(cx);
        }
        if self.is_timeline() {
            return self.read_spans(cx);
        }
        let Some(view) = self.current_view() else { return };
        let params = ItemsListParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            query: self.nav.searching.clone().filter(|query| !query.is_empty()),
            cursor: None,
            of: self.of.clone(),
        };
        self.lists_asked += 1;
        let asked = self.lists_asked;
        self.ask(Ask::List(params), cx, move |this, got, _| {
            // A conversation chosen that the list no longer has stays shown; no key acts on it.
            if asked == this.lists_asked
                && let Ok(Answer::List(page)) = this.read_said(Read::Items, got)
            {
                this.items = page.items;
            }
        });
    }

    /// Whether the view shown is a table.
    fn is_table(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Table)
    }

    /// Whether the view shown is a sources view: the person's own entries.
    fn is_sources(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Sources)
    }

    /// The fields of the sources view shown, and those that may be changed.
    fn source_fields(&self) -> (Vec<unifyterm_plugin::manifest::Field>, Vec<String>) {
        self.current_view()
            .and_then(View::sources)
            .map_or_default(|(fields, editable)| (fields.to_vec(), editable.to_vec()))
    }

    /// The columns of the table shown: a table's own, a sources view's made of its fields.
    fn table_columns(&self) -> Vec<unifyterm_plugin::manifest::Column> {
        if self.is_sources() {
            return sources::columns(&self.source_fields().0);
        }
        self.current_view().map_or_default(|view| view.columns.clone())
    }

    /// Whether the view shown is a log.
    fn is_log(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Log)
    }

    /// The chart the view shown draws, when it is a chart or a table with a chart under it.
    fn chart_spec(&self) -> Option<&unifyterm_plugin::manifest::Chart> {
        self.current_view()
            .filter(|view| view.kind == ViewKind::Chart || view.chart_below().is_some())
            .and_then(|view| view.chart.as_ref())
    }

    /// Whether the view shown is a chart (not a table with a chart under it).
    fn is_chart(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Chart) && self.chart_spec().is_some()
    }

    /// What the chart under the table shown is of, when it has one (0.23).
    fn chart_below(&self) -> Option<unifyterm_plugin::manifest::Follows> {
        self.current_view().and_then(View::chart_below).filter(|_| self.chart_spec().is_some())
    }

    /// The chart under the table read: of the row at the cursor when it follows the row (of the same
    /// row: only [`RowRead::Again`], in place, what shows staying until the series come), else of the
    /// whole view.
    fn read_chart_below(&mut self, when: RowRead, cx: &mut Context<'_, Self>) {
        match self.chart_below() {
            Some(unifyterm_plugin::manifest::Follows::Row) => {
                let Some(row) = self.table.current(&self.table_shown()).map(|row| row.id.clone()) else { return };
                if self.chart.item.as_ref() != Some(&row) || self.chart.series.is_empty() {
                    self.chart_of(Some(row), cx);
                } else if when.asks(self.chart.item.as_deref(), &row) {
                    self.read_series(cx);
                }
            }
            Some(_) => self.read_series(cx),
            None => {}
        }
    }

    /// The chart's series shown, and the x places the cursor goes through.
    fn chart_now(&self) -> (Vec<usize>, Vec<f64>) {
        let Some(spec) = self.chart_spec() else { return (Vec::new(), Vec::new()) };
        let shown = self.chart.shown(&self.query());
        let places = self.chart.places(spec.x.kind, &shown);
        (shown, places)
    }

    /// The x a time chart's range begins at now (none: no range chosen).
    fn chart_since(&self) -> Option<f64> {
        let spec = self.chart_spec()?;
        if spec.x.kind != unifyterm_plugin::manifest::XKind::Time {
            return None;
        }
        let range = unifyterm_plugin::manifest::range_of(spec.ranges.get(self.chart.range)?)?;
        let since = unifyterm_history::now_ms().saturating_sub(i64::try_from(range.as_millis()).unwrap_or(i64::MAX));
        Some(chart::from_millis(since))
    }

    /// Asks for the chart's series: of its filter, what it is of, and the range chosen.
    fn read_series(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view() else { return };
        let since = self.chart_since();
        let params = SeriesListParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            item: self.chart.item.clone(),
            from: since.map(chart::millis),
            to: since.map(|_| unifyterm_history::now_ms()),
        };
        self.chart.asked += 1;
        self.chart.asked_at = Some(std::time::Instant::now());
        let asked = self.chart.asked;
        self.ask(Ask::Series(params), cx, move |this, got, _| {
            if asked == this.chart.asked
                && let Ok(Answer::Series(list)) = this.read_said(Read::Series, got)
            {
                this.chart.read(list);
            }
        });
    }

    /// The chart of `item` shown (an action's `open`, the side column): read anew.
    fn chart_of(&mut self, item: Option<String>, cx: &mut Context<'_, Self>) {
        self.chart = self.chart.other_series(item);
        self.read_series(cx);
    }

    /// A key on the chart: the cursor, a series shown or hidden, the range, the table, a copy, Tab,
    /// or one of the plugin's keys; whether it was one.
    fn chart_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(spec) = self.chart_spec().cloned() else { return false };
        let below = self.chart_below().is_some();
        let Some(asked) = chart::asked_of(key) else {
            if key.name == "tab" {
                self.nav.zone = Zone::Side;
                return true;
            }
            if below && key.typed == Some('z') {
                self.zoom = if self.zoom == Zoom::Chart { Zoom::Both } else { Zoom::Chart };
                return true;
            }
            // Under a table, the chart runs only the view's actions (an item's are the rows').
            let (zone, hands) = if below {
                (Zone::Side, below_hand_over(ViewKind::Chart, key))
            } else {
                (Zone::List, rows_hand_over(ViewKind::Chart, key))
            };
            return hands && self.action_key(zone, key, cx);
        };
        let (shown, places) = self.chart_now();
        let listed: Vec<usize> = (0..self.chart.series.len()).collect();
        let range_was = self.chart.range;
        self.chart.take(asked, &places, &listed, spec.ranges.len());
        match asked {
            chart::Asked::Range(_) if self.chart.range != range_was => {
                let range = spec.ranges.get(self.chart.range).cloned().unwrap_or_default();
                self.note = Some((format!("the last {range}"), Tone::Fine));
                self.read_series(cx);
            }
            chart::Asked::Copy => {
                if let Some(x) = self.chart.at(&places).and_then(|at| places.get(at)) {
                    let text =
                        chart::copied(&self.chart, &shown, *x, (spec.x.kind, spec.y.kind), chart::least_step(&places));
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.note = Some(("copied the values at the cursor".into(), Tone::Fine));
                }
            }
            _ => {}
        }
        true
    }

    /// Whether the view shown is a timeline (0.26).
    fn is_timeline(&self) -> bool {
        self.current_view().is_some_and(|view| view.kind == ViewKind::Timeline)
    }

    /// The rule whose states color the timeline shown; none: every state faint.
    fn timeline_states(&self) -> Option<&unifyterm_plugin::manifest::Rule> {
        let name = self.current_view()?.timeline_states()?;
        self.manifest.as_ref()?.rules.get(name)
    }

    /// The timeline's rows shown now, as places among the rows read.
    fn timeline_shown(&self) -> Vec<usize> {
        self.timeline.shown(&self.query())
    }

    /// Asks for the timeline's rows: of its filter, and what it is of.
    fn read_spans(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view() else { return };
        let params = unifyterm_plugin::types::SpansListParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            item: self.timeline.item.clone(),
        };
        self.timeline.asked += 1;
        self.timeline.asked_at = Some(std::time::Instant::now());
        let asked = self.timeline.asked;
        self.ask(Ask::Spans(params), cx, move |this, got, _| {
            if asked == this.timeline.asked
                && let Ok(Answer::Spans(list)) = this.read_said(Read::Spans, got)
            {
                this.timeline.read(list);
            }
        });
    }

    /// The timeline of `item` shown (an action's `open`, the side column): read anew.
    fn timeline_of(&mut self, item: Option<String>, cx: &mut Context<'_, Self>) {
        self.timeline = self.timeline.other_rows(item);
        self.read_spans(cx);
    }

    /// A key on the timeline: the cursor, folding, the cursor of time, Tab, or one of the plugin's
    /// keys; whether it was one.
    fn timeline_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(asked) = timeline::asked_of(key, self.timeline.time) else {
            if key.name == "tab" {
                self.nav.zone = Zone::Side;
                return true;
            }
            return rows_hand_over(ViewKind::Timeline, key) && self.action_key(Zone::List, key, cx);
        };
        let shown = self.timeline_shown();
        let now = unifyterm_history::now_ms();
        let span = timeline::span_of(&self.timeline.drawn(self.timeline_states(), now), now);
        self.timeline.take(asked, &shown, span);
        // The cursor kept in sight: a fold may have changed which rows show.
        let at = self.timeline.at(&self.timeline_shown());
        reveal(&self.rows_scroll, at, timeline::ROW_HEIGHT);
        true
    }

    /// What is searched for now (nothing: "").
    fn query(&self) -> String {
        self.nav.searching.clone().unwrap_or_default()
    }

    /// The table's rows shown now, as places among the rows read.
    fn table_shown(&self) -> Vec<usize> {
        self.table.shown(&self.table_columns(), &self.query(), unifyterm_history::now_ms(), self.table_rows())
    }

    /// How the view shown says its table's rows are: flat, a tree, or a tree opened flat (0.25).
    fn table_rows(&self) -> table::Rows {
        match self.current_view() {
            Some(view) if view.opens_flat() => table::Rows::TreeOpenedFlat,
            Some(view) if view.tree() => table::Rows::Tree,
            _ => table::Rows::Flat,
        }
    }

    /// The view `at` shown in place of the one shown, with its first filter and nothing chosen; a
    /// log that was shown is no longer read, a table starts afresh.
    fn switch_view(&mut self, at: usize, cx: &mut Context<'_, Self>) {
        if at != self.view {
            self.reset_view(at, cx);
        }
    }

    /// The view `at` shown afresh, as [`Self::switch_view`] shows another, even at the place of the
    /// one shown (another view may be there now: the plugin's views changed).
    fn reset_view(&mut self, at: usize, cx: &mut Context<'_, Self>) {
        self.close_log(cx);
        // A file shown whole was of the view before (a video stops).
        self.close_preview();
        (self.view, self.filter, self.chosen, self.thread, self.of) = (at, 0, None, None, None);
        // What was said of the view before is not of this one.
        (self.note, self.failed_read) = (None, None);
        // Nothing of the view before stays; what was asked of it is still counted, so its answers
        // are let go.
        self.table = self.table.fresh();
        // A tree as `t` last left it while the window is open; never laid flat or made one: as
        // the view says.
        self.table.shape = self.current_view().and_then(|view| self.shapes.get(&view.id)).copied();
        self.sources.clear();
        self.proposals.clear();
        self.log = self.log.fresh();
        self.chart = self.chart.fresh();
        self.stats = self.stats.fresh();
        self.timeline = self.timeline.fresh();
        self.zoom = Zoom::Both;
        self.log_rows.clear();
        self.log_list.reset(0);
        self.keep_writing_if_it_stays();
    }

    /// The filter `at` of the view shown: its list read again; a log's stream, another stream,
    /// begins anew (no lines of the filter before), still of what it was of.
    fn set_filter(&mut self, at: usize, cx: &mut Context<'_, Self>) {
        self.filter = at;
        self.stats.other_filter();
        if self.is_log() {
            self.close_log(cx);
            let item = self.log.item.clone();
            self.log = self.log.fresh();
            self.log.item = item;
            self.sync_log();
            self.open_log(cx);
        } else {
            // What was read was of the filter before: it goes before the new is asked for, so that
            // it never shows under the new filter (for good, when the plugin does not answer).
            if self.is_table() || self.is_sources() {
                self.table = self.table.other_rows();
            } else if self.is_chart() {
                self.chart = self.chart.other_series(self.chart.item.clone());
            } else if self.is_timeline() {
                self.timeline = self.timeline.other_rows(self.timeline.item.clone());
            } else if self.is_agenda() {
                self.agenda.events.clear();
            } else {
                self.items.clear();
            }
            self.read_list(cx);
        }
    }

    /// The width other columns take beside the view now.
    pub(crate) fn set_beside(&mut self, beside: f32, cx: &mut Context<'_, Self>) {
        if (beside - self.beside).abs() > f32::EPSILON {
            self.beside = beside;
            cx.notify();
        }
    }

    /// The view is let go (another plugin's view takes its place): its log's stream is closed.
    pub(crate) fn leave(&mut self, cx: &mut Context<'_, Self>) {
        self.close_log(cx);
    }

    /// Asks for a page of the table's rows: the first (the rows read again), or the next.
    fn read_rows(&mut self, page: table::Page, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view() else { return };
        let params = ItemsListParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            query: self.nav.searching.clone().filter(|query| !query.is_empty()),
            cursor: if page == table::Page::More { self.table.next.clone() } else { None },
            of: self.of.clone(),
        };
        if page == table::Page::More && params.cursor.is_none() {
            return;
        }
        self.table.asked += 1;
        self.table.asked_at = Some(std::time::Instant::now());
        let asked = self.table.asked;
        self.ask(Ask::Rows(params), cx, move |this, got, cx| {
            if asked != this.table.asked {
                return;
            }
            if let Ok(Answer::Rows(rows)) = this.read_said(Read::Rows, got) {
                // The cursor stays on its row; that row gone, at the place it was at.
                let before = this.table.at(&this.table_shown());
                this.table.read(rows, page);
                let shown = this.table_shown();
                let at = this.table.cursor_place(&shown).unwrap_or(before);
                this.table.put(&shown, at);
                reveal(&this.rows_scroll, at, table::ROW_HEIGHT);
                this.read_details(RowRead::Again, cx);
                if this.chart_below() == Some(unifyterm_plugin::manifest::Follows::Row) {
                    this.read_chart_below(RowRead::Again, cx);
                }
                this.read_stats_of_row(cx);
            }
        });
    }

    /// Reads the entries of the sources view shown; the cursor stays on its entry.
    fn read_sources(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        self.table.asked += 1;
        let asked = self.table.asked;
        let params = unifyterm_plugin::types::SourcesListParams { view };
        self.ask(Ask::Sources(params), cx, move |this, got, _| {
            if asked != this.table.asked {
                return;
            }
            if let Ok(Answer::Sources(list)) = this.read_said(Read::Sources, got) {
                let before = this.table.at(&this.table_shown());
                let rows = sources::rows(&list.sources, &list.proposals, &this.source_fields().0);
                this.table.read(rows, table::Page::First);
                (this.sources, this.proposals) = (list.sources, list.proposals);
                let shown = this.table_shown();
                let at = this.table.cursor_place(&shown).unwrap_or(before);
                this.table.put(&shown, at);
                reveal(&this.rows_scroll, at, table::ROW_HEIGHT);
            }
        });
    }

    /// The entry at the cursor, as the plugin last listed it.
    fn source_at_cursor(&self) -> Option<&unifyterm_plugin::types::Source> {
        let id = self.table.current(&self.table_shown())?.id.clone();
        self.sources.iter().find(|source| source.id == id)
    }

    /// The agent's proposal at the cursor, when the row there is one.
    fn proposal_at_cursor(&self) -> Option<&unifyterm_plugin::types::Proposal> {
        let row = self.table.current(&self.table_shown())?;
        let id = sources::proposal_of(&row.id)?;
        self.proposals.iter().find(|proposal| proposal.id == id)
    }

    /// A key on an agent's proposal: `y` opens the form that adds it, holding what it proposed;
    /// `n` declines it; adding and moving are as anywhere; the rest says what it takes.
    fn proposal_key(
        &mut self,
        asked: sources::Asked,
        proposal: unifyterm_plugin::types::Proposal,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(view) = self.current_view().cloned() else { return };
        match asked {
            sources::Asked::Take => {
                let (fields, _) = self.source_fields();
                let form = sources::take_form(&fields, &proposal, &view.title);
                self.open_entry_form(form, view.id, (None, Some(proposal.id)));
            }
            sources::Asked::Decline => {
                self.note = Some(("declining…".into(), Tone::Fine));
                let params = unifyterm_plugin::types::SourceDeclineParams { view: view.id, id: proposal.id };
                self.ask(Ask::SourceDecline(params), cx, move |this, got, cx| match got {
                    Ok(Answer::SourceDeclined(done)) => {
                        this.note = Some((done.note.unwrap_or_else(|| "declined".into()), Tone::Fine));
                        this.read_list(cx);
                    }
                    Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
                    Err(why) => this.note = Some((why, Tone::Wrong)),
                });
            }
            _ => {
                self.note =
                    Some(("an agent's proposal: y adds it (you see it first), n declines it".into(), Tone::Fine));
            }
        }
    }

    /// A key on a sources view's entries: a move, add, change, remove, a proposal taken or declined,
    /// Tab, or one of the plugin's keys; whether it was one.
    fn sources_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(view) = self.current_view().cloned() else { return false };
        let shown = self.table_shown();
        let asked = sources::asked_of(key);
        if let Some(asked) = asked.filter(|asked| !matches!(asked, sources::Asked::Move(_) | sources::Asked::Add))
            && let Some(proposal) = self.proposal_at_cursor().cloned()
        {
            self.proposal_key(asked, proposal, cx);
            return true;
        }
        match asked {
            Some(sources::Asked::Take | sources::Asked::Decline) => {
                self.note = Some(("y and n take or decline an agent's proposal; this is an entry".into(), Tone::Fine));
            }
            Some(sources::Asked::Move(step)) => {
                self.table.step(step, &shown);
                let at = self.table.at(&shown);
                reveal(&self.rows_scroll, at, table::ROW_HEIGHT);
            }
            Some(sources::Asked::Add) => {
                let (fields, _) = self.source_fields();
                self.open_entry_form(sources::add_form(&fields, &view.title), view.id, (None, None));
            }
            Some(asked @ (sources::Asked::Change | sources::Asked::Remove)) => {
                let Some(source) = self.source_at_cursor().cloned() else {
                    self.note = Some(("no entry chosen: j or k chooses one".into(), Tone::Wrong));
                    return true;
                };
                if sources::read_only(&source) {
                    let why = "this one is in the settings: change or remove it there";
                    self.note = Some((why.into(), Tone::Fine));
                    return true;
                }
                if asked == sources::Asked::Remove {
                    let (secrets, id) = (sources::secrets_of(&source), source.id.clone());
                    let name = self.row_names(std::slice::from_ref(&id)).pop().unwrap_or_else(|| id.clone());
                    let text = format!("Remove {name}?");
                    self.nav.overlay =
                        Some(inbox::Overlay::Confirm { text, then: Pending::Remove { view: view.id, id, secrets } });
                    return true;
                }
                let (fields, editable) = self.source_fields();
                if let Some(form) = sources::change_form(&fields, &editable, &source, &view.title) {
                    self.open_entry_form(form, view.id, (Some(source), None));
                } else {
                    let why = "nothing of an entry here may be changed: remove it and add it again";
                    self.note = Some((why.into(), Tone::Fine));
                }
            }
            None if key.name == "tab" => self.nav.zone = Zone::Side,
            None if !rows_hand_over(ViewKind::Sources, key) => return false,
            None => return self.action_key(Zone::List, key, cx),
        }
        true
    }

    /// A form over the view that adds an entry (the source none), taking an agent's proposal or not,
    /// or changes the source.
    fn open_entry_form(
        &mut self,
        form: unifyterm_plugin::manifest::Form,
        view: String,
        (source, proposal): (Option<unifyterm_plugin::types::Source>, Option<String>),
    ) {
        let to = ActionRunParams { view: view.clone(), ..ActionRunParams::default() };
        let mut filling = form::Filling::new(form, to, None, chrono::Local::now().date_naive());
        filling.entry = Some(Box::new(sources::Entry { view, source, asked: 0, proposal }));
        self.filling = Some(filling);
        self.note = None;
    }

    /// Gives the plugin the entry its form holds (`values`); taken, the form closes and the entries
    /// are read again; not, the form stays with the plugin's reason.
    fn save_entry(
        &mut self,
        values: &std::collections::BTreeMap<String, unifyterm_plugin::types::FormValue>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(filling) = &mut self.filling else { return };
        let Some(entry) = filling.entry.as_deref_mut() else { return };
        if filling.waiting {
            return;
        }
        self.entries_asked += 1;
        entry.asked = self.entries_asked;
        let asked = self.entries_asked;
        let fields = sources::entered(&filling.form.fields, values, entry.source.as_ref());
        let edit = unifyterm_plugin::entries::Edit {
            view: entry.view.clone(),
            id: entry.source.as_ref().map(|source| source.id.clone()),
            fields,
            proposal: entry.proposal.clone(),
        };
        (filling.waiting, filling.said) = (true, None);
        self.ask(Ask::SourceSave(edit), cx, move |this, got, cx| {
            let ours = this
                .filling
                .as_ref()
                .and_then(|filling| filling.entry.as_ref())
                .is_some_and(|entry| entry.asked == asked);
            match got {
                Ok(Answer::SourceSaved(saved)) => {
                    let note = match saved {
                        unifyterm_plugin::entries::Saved::Added(added) => added.note.unwrap_or_else(|| "added".into()),
                        unifyterm_plugin::entries::Saved::Changed(done) => {
                            done.note.unwrap_or_else(|| "changed".into())
                        }
                    };
                    if ours {
                        this.filling = None;
                        this.nav.mode = Mode::Normal;
                    }
                    this.note = Some((note, Tone::Fine));
                    this.read_list(cx);
                }
                other => {
                    let why = match other {
                        Err(why) => why,
                        Ok(_) => "the plugin answered something else".to_owned(),
                    };
                    match this.filling.as_mut().filter(|_| ours) {
                        Some(filling) => (filling.waiting, filling.said) = (false, Some(why)),
                        None => this.note = Some((why, Tone::Wrong)),
                    }
                }
            }
        });
    }

    /// Removes the entry `id` of `view`; then the secrets its fields named go too.
    fn remove_entry(&mut self, (view, id): (String, String), secrets: Vec<String>, cx: &mut Context<'_, Self>) {
        self.note = Some(("removing…".into(), Tone::Fine));
        self.ask(Ask::SourceRemove { view, id, secrets }, cx, move |this, got, cx| match got {
            Ok(Answer::SourceRemoved(done)) => {
                this.note = Some((done.note.unwrap_or_else(|| "removed".into()), Tone::Fine));
                this.read_list(cx);
            }
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
        });
    }

    /// Asks for the details of the row at the cursor, when the view has them and they show: of
    /// another row only ([`RowRead::OfAnother`], the cursor moved), or again ([`RowRead::Again`], the
    /// rows were read again: the row may have changed). Details that came the same as those shown
    /// change nothing (their file is not read again).
    fn read_details(&mut self, when: RowRead, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view().filter(|view| view.details).map(|view| view.id.clone()) else { return };
        if self.table.open == table::Open::Hidden {
            return;
        }
        let shown = self.table_shown();
        let Some(id) = self.table.current(&shown).map(|row| row.id.clone()) else { return };
        if !when.asks(self.table.details.as_ref().map(|(had, _)| had.as_str()), &id) {
            return;
        }
        self.table.details_asked += 1;
        let asked = self.table.details_asked;
        self.ask(Ask::Row(RowGetParams { view, id: id.clone() }), cx, move |this, got, cx| {
            if asked == this.table.details_asked
                && let Ok(Answer::Row(details)) = this.read_said(Read::Details, got)
            {
                let came = Some((id, details));
                if this.table.details != came {
                    this.table.details = came;
                    this.show_details_file(cx);
                }
            }
        });
    }

    /// The file the details of the row shown name (0.38), read in the background to be shown in
    /// place of their text: kept by its path and when it last changed, so a file changed since the
    /// details were last read is read anew. Nothing of it is asked on the window's thread.
    fn show_details_file(&mut self, cx: &mut Context<'_, Self>) {
        self.table.details_file = None;
        let Some(path) = self.table.details.as_ref().and_then(|(_, details)| details.file.clone()) else {
            return;
        };
        if !std::path::Path::new(&path).is_absolute() {
            // Never read against wherever the window was started from.
            let key = crate::pictures::file_key(&path);
            self.table.details_file = Some(key.clone());
            if self.pictures.begin(&key) {
                self.pictures.end(&key, Err("not a full path".to_owned()));
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            let changed = crate::pictures::file_changed_apart(path.clone()).await;
            let _ = this.update(cx, |this, cx| this.read_details_file(path, changed, cx));
        })
        .detach();
    }

    /// The file of [`Self::show_details_file`], when it last changed known: read, unless the row
    /// shown has moved on to other details meanwhile, or it was read already.
    fn read_details_file(&mut self, path: String, changed: u128, cx: &mut Context<'_, Self>) {
        let still = self.table.details.as_ref().is_some_and(|(_, details)| details.file.as_ref() == Some(&path));
        if !still {
            return;
        }
        // Drawn as wide as the details are, in the window's pixels (0.40: they may be wide).
        let pixels = self.details_pixels();
        let key = crate::pictures::file_key(&format!("{changed}:{pixels}:{path}"));
        self.table.details_file = Some(key.clone());
        self.table.details_pixels = pixels;
        cx.notify();
        if !self.pictures.begin(&key) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let got = crate::pictures::load_file_apart(path, pixels).await;
            let _ = this.update(cx, |this, cx| {
                this.pictures.end(&key, got);
                cx.notify();
            });
        })
        .detach();
    }

    /// How many pixels wide the details' file is drawn: as wide as what they draw is in the window
    /// now, in steps of [`DETAILS_PIXELS_STEP`] up (so that moving the line does not draw it at each
    /// pixel), never less than it was drawn before 0.40.
    fn details_pixels(&self) -> u32 {
        let wide = table::details_inside(self.details_width()) * self.scale.max(1.);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::as_conversions,
            reason = "a width in pixels, a few thousand at most"
        )]
        let steps = (wide / DETAILS_PIXELS_STEP).ceil().max(0.) as u32;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::as_conversions, reason = "200")]
        let step = DETAILS_PIXELS_STEP as u32;
        (steps * step).max(DETAILS_PIXELS_LEAST)
    }

    /// The details' file drawn again when the details are now wider or narrower than it was drawn
    /// for, past a step: read anew at their width (a picture as it is; a page drawn so wide).
    fn fit_details_file(&mut self, cx: &mut Context<'_, Self>) {
        let shown = self.table.details_file.is_some() && self.table.open == table::Open::Shown;
        if shown && self.table.details_pixels != 0 && self.table.details_pixels != self.details_pixels() {
            self.show_details_file(cx);
        }
    }

    /// The room beside a table for it and its details: the window, less the column of a chart's
    /// series at the left when a chart is under the table.
    fn table_room(&self) -> f32 {
        let side = if self.chart_below().is_some() { self.widths.side() } else { 0. };
        (self.widths.window - side).max(0.)
    }

    /// The share of the room the details of the view shown take (0.40): as the person moved the
    /// line, else as the view says; none: 300 px, as before.
    fn details_share(&self) -> Option<f64> {
        let view = self.current_view()?;
        self.details_shares.get(&view.id).copied().or(view.details_share)
    }

    /// How wide the details of the view shown are, when they show.
    fn details_width(&self) -> f32 {
        table::details_width(self.table_room(), self.details_share())
    }

    /// The line between the table and its details moved to `share` of the room: kept for the view.
    fn move_details_line(&mut self, share: f64, cx: &mut Context<'_, Self>) {
        let Some(id) = self.current_view().map(|view| view.id.clone()) else { return };
        self.details_shares.insert(id, share);
        self.fit_details_file(cx);
        cx.notify();
    }

    /// What the details of the row shown draw in place of their text: the file they name, when it
    /// is shown; their text as its format says (plain text as it always was, in the terminal's font).
    fn details_body(
        &self,
        details: &unifyterm_plugin::types::RowDetails,
        id: &str,
        cx: &mut Context<'_, Self>,
    ) -> Option<gpui::AnyElement> {
        let theme = &self.settings.theme;
        let colors = crate::inbox::look::Colors::of(theme);
        let widest = table::details_inside(self.details_width());
        let mut said = None;
        if let (Some(path), Some(key)) = (&details.file, &self.table.details_file) {
            match self.pictures.look(key) {
                crate::pictures::Picture::Ready(got) => {
                    // A wide pane's page is not made small to fit the height a narrow one was given.
                    let tallest = DETAILS_TALLEST.max(widest * DETAILS_TALL_SHARE);
                    let (width, height) = crate::pictures::fitted(got.width, got.height, widest, tallest);
                    return Some(gpui::img(got.image).w(px(width)).h(px(height)).into_any_element());
                }
                crate::pictures::Picture::Failed(why) => said = Some(format!("{path}: not shown: {why}")),
                crate::pictures::Picture::Wait | crate::pictures::Picture::Loading => {
                    said = Some(format!("Reading {path}…"));
                }
            }
        }
        let note = said.map(|said| div().text_size(px(11.5)).text_color(colors.muted).child(SharedString::from(said)));
        let text = (!details.text.is_empty()).then(|| match details.format() {
            Ok(unifyterm_rich::Format::Text) | Err(_) => div()
                .p_2()
                .rounded(px(6.))
                .bg(colors.well)
                .text_size(px(11.5))
                .font_family(SharedString::from(self.settings.config.font.family.clone()))
                .text_color(colors.muted)
                .child(SharedString::from(details.text.clone()))
                .into_any_element(),
            Ok(format) => {
                let parts = ["details", id, details.text.as_str(), details.format.as_deref().unwrap_or_default()];
                let body = self.bodies.get(&parts, || {
                    let read = unifyterm_rich::read(format, &details.text, None, unifyterm_rich::Quotes::Keep);
                    Body::of(read.doc, unifyterm_rich::Doc::default())
                });
                let picture = |src: &str| self.pictures.look(src);
                let fetch = |src: String| -> crate::inbox::body::OnClick {
                    Box::new(cx.listener(move |this, _, _, cx| this.fetch_picture(src.clone(), cx)))
                };
                let media = crate::inbox::body::Media {
                    mono: SharedString::from(self.settings.config.font.family.clone()),
                    picture: &picture,
                    fetch: &fetch,
                };
                // With a Markdown theme, on a sheet of its page.
                let page = crate::inbox::page::Look::of(theme, DETAILS_WORDS);
                let widest = widest - page.sheet_margins();
                let how = crate::inbox::body::Draw {
                    theme,
                    media: &media,
                    key: usize::MAX,
                    selected: None,
                    widest,
                    size: DETAILS_WORDS,
                };
                div()
                    .text_size(px(DETAILS_WORDS))
                    .child(page.sheet(div()).child(crate::inbox::body::draw(body.shown(Open::No), &how)))
                    .into_any_element()
            }
        });
        if note.is_none() && text.is_none() {
            return None;
        }
        Some(div().mt_1().flex().flex_col().gap_1().children(note).children(text).into_any_element())
    }

    /// The window shows the view, or no longer: a log's stream is opened (going on from its newest
    /// line) or closed; a table is read again when it shows. `keep` is how many lines a log keeps.
    pub(crate) fn seen(&mut self, seen: Seen, keep: usize, cx: &mut Context<'_, Self>) {
        if keep != self.log.keep {
            // Fewer lines kept now (the settings changed): the oldest go at once, not when more come.
            self.log.keep = keep;
            self.log.push(Vec::new());
            if self.log.follow == log::Follow::On {
                self.sync_log();
            }
        }
        let was = self.seen;
        self.seen = seen;
        match (was, seen) {
            (Seen::No, Seen::Yes) => {
                self.read_stats(cx);
                if self.is_log() {
                    self.open_log(cx);
                } else if self.is_table() {
                    self.read_rows(table::Page::First, cx);
                    if self.chart_below() == Some(unifyterm_plugin::manifest::Follows::View) {
                        self.read_series(cx);
                    }
                } else if self.is_chart() {
                    self.read_series(cx);
                } else if self.is_timeline() {
                    self.read_spans(cx);
                }
            }
            (Seen::Yes, Seen::No) => self.close_log(cx),
            _ => {
                let refresh = self.current_view().and_then(|view| view.refresh);
                if seen == Seen::Yes && self.is_table() && self.table.due(refresh, std::time::Instant::now()) {
                    self.read_rows(table::Page::Again, cx);
                }
                if seen == Seen::Yes
                    && self.chart_spec().is_some()
                    && self.chart.due(refresh, std::time::Instant::now())
                {
                    self.read_series(cx);
                }
                if seen == Seen::Yes && self.stats.due(refresh, std::time::Instant::now()) {
                    self.read_stats(cx);
                }
                if seen == Seen::Yes && self.is_timeline() {
                    if self.timeline.due(refresh, std::time::Instant::now()) {
                        self.read_spans(cx);
                    }
                    // A segment going on grows each second.
                    let second = unifyterm_history::now_ms() / 1000;
                    if self.timeline.going_on() && second != self.timeline.second {
                        self.timeline.second = second;
                        cx.notify();
                    }
                }
            }
        }
    }

    /// Opens the log's stream, when the view is a log, seen, and its plugin up, and none is open.
    fn open_log(&mut self, cx: &mut Context<'_, Self>) {
        if !self.is_log() || self.seen == Seen::No || self.asks.is_none() {
            return;
        }
        if matches!(self.log.stream, log::Stream::Open { .. } | log::Stream::Opening(_)) {
            return;
        }
        let Some(view) = self.current_view() else { return };
        let params = LogOpenParams {
            view: view.id.clone(),
            item: self.log.item.clone(),
            filter: view.filters.get(self.filter).cloned(),
            since: self.log.since(),
        };
        self.log.asked += 1;
        let asked = self.log.asked;
        self.log.stream = log::Stream::Opening(asked);
        // Lines kept for an open that was let go are of no stream this one may be.
        self.log.early.clear();
        self.ask(Ask::LogOpen(params), cx, move |this, got, cx| match this.read_said(Read::Log, got) {
            Ok(Answer::LogOpened(opened)) if this.log.stream == log::Stream::Opening(asked) => {
                // Lines the plugin sent before its answer came are its stream's first.
                let early = std::mem::take(&mut this.log.early);
                for lines in early.into_iter().filter(|lines| lines.stream == opened.stream) {
                    this.log.push(lines.lines);
                }
                this.log.stream = log::Stream::Open { id: opened.stream };
                (this.log.title, this.log.sources) = (opened.title, opened.sources);
                this.sync_log();
            }
            // Opened after it was no longer wanted (hidden, another item): closed again at once.
            Ok(Answer::LogOpened(opened)) => this.send_close(opened.stream, cx),
            // Another kind of answer cannot be: `read_said` lets only this one through.
            Ok(_) => {}
            Err(why) => {
                if this.log.stream == log::Stream::Opening(asked) {
                    this.log.stream = log::Stream::Ended(why);
                    this.log.early.clear();
                }
            }
        });
    }

    /// The log's stream is no longer read: the plugin is told (an open still awaited is let go).
    fn close_log(&mut self, cx: &mut Context<'_, Self>) {
        match std::mem::replace(&mut self.log.stream, log::Stream::Closed) {
            log::Stream::Open { id } => self.send_close(id, cx),
            log::Stream::Ended(why) => self.log.stream = log::Stream::Ended(why),
            log::Stream::Closed | log::Stream::Opening(_) => {}
        }
    }

    fn send_close(&mut self, stream: String, cx: &mut Context<'_, Self>) {
        self.ask(Ask::LogClose(LogCloseParams { stream }), cx, |_, _, _| {});
    }

    /// The log of `item` shown (an action's `open`, the side column): its stream opened anew.
    fn log_of(&mut self, item: Option<String>, cx: &mut Context<'_, Self>) {
        if self.log.item != item || !matches!(self.log.stream, log::Stream::Open { .. } | log::Stream::Opening(_)) {
            self.close_log(cx);
            self.log.begin(item);
            self.log.stream = log::Stream::Closed;
            self.sync_log();
            self.open_log(cx);
        }
    }

    /// What the plugin said of a log stream: lines of the open one kept, its end said.
    pub(crate) fn log_notice(&mut self, notice: &crate::plugins::ViewNotice, cx: &mut Context<'_, Self>) {
        match notice {
            crate::plugins::ViewNotice::Lines(lines) if self.log.is_open(&lines.stream) => {
                self.log.push(lines.lines.clone());
                if self.log.follow == log::Follow::On {
                    self.sync_log();
                } else {
                    // Stopped: the lines it stops on that went (more than it keeps came) go from
                    // its top, the others staying where they are.
                    let first = self.log.lines.front().map_or(u64::MAX, |line| line.seq);
                    let gone = self.log_rows.iter().take_while(|seq| **seq < first).count();
                    if gone > 0 {
                        self.log_rows.drain(..gone);
                        self.log_list.splice(0..gone, 0);
                    }
                }
                cx.notify();
            }
            // Lines while the answer to the open is awaited: kept for it (a few messages at most).
            crate::plugins::ViewNotice::Lines(lines) if matches!(self.log.stream, log::Stream::Opening(_)) => {
                if self.log.early.len() < log::EARLY_MOST {
                    self.log.early.push(lines.clone());
                }
            }
            // New points of the chart shown: after its series; those before its range go.
            crate::plugins::ViewNotice::Points(points)
                if self.chart_spec().is_some() && self.current_view().is_some_and(|view| view.id == points.view) =>
            {
                let since = self.chart_since();
                self.chart.push(&points.series, since);
                cx.notify();
            }
            crate::plugins::ViewNotice::Ended(ended) if self.log.is_open(&ended.stream) => {
                self.log.stream =
                    log::Stream::Ended(if ended.why.is_empty() { "it ended".into() } else { ended.why.clone() });
                cx.notify();
            }
            _ => {}
        }
    }

    /// The log's list given the lines shown now; the cursor's line brought into sight.
    fn sync_log(&mut self) {
        let shown = self.log.shown(&self.query());
        self.log_rows = self.log.seqs(&shown);
        self.log_list.reset(self.log_rows.len());
        self.log_seen_end = self.log_rows.len();
        if let Some(at) = self.log.cursor.and_then(|cursor| shown.iter().position(|line| *line == cursor)) {
            self.log_list.scroll_to_reveal_item(at);
        }
    }

    /// A key on the table: a move, the sort, a mark, the details, Tab, or one of the plugin's keys;
    /// whether it was one.
    fn table_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(view) = self.current_view().cloned() else { return false };
        let shown = self.table_shown();
        let was = self.table.current(&shown).map(|row| row.id.clone());
        match table::asked_of(key, self.table.marked.len()) {
            Some(table::Asked::Move(step)) => {
                self.table.step(step, &shown);
                if self.table.wants_more(&shown) {
                    self.read_rows(table::Page::More, cx);
                }
            }
            Some(table::Asked::Sort) => {
                self.table.sort_next(view.columns.len());
                self.note = Some((sort_word(&self.table, &view), Tone::Fine));
            }
            Some(table::Asked::Reverse) => {
                self.table.reverse();
                self.note = Some((sort_word(&self.table, &view), Tone::Fine));
            }
            Some(table::Asked::Mark) => self.table.mark(&shown),
            Some(table::Asked::Unmark) => {
                self.table.marked.clear();
                self.note = Some(("no row marked".into(), Tone::Fine));
            }
            Some(table::Asked::Details) if view.details => {
                self.table.open =
                    if self.table.open == table::Open::Shown { table::Open::Hidden } else { table::Open::Shown };
                // Shown again: the row at the cursor's details as they are now.
                self.read_details(RowRead::Again, cx);
            }
            Some(table::Asked::Line(by)) if view.details => {
                // The details shown first, where they are hidden: what moves is what is seen.
                if self.table.open == table::Open::Hidden {
                    self.table.open = table::Open::Shown;
                    self.read_details(RowRead::Again, cx);
                }
                let share = table::share_moved(self.details_width(), self.table_room(), by);
                self.move_details_line(share, cx);
                self.note = Some((format!("details: {:.0}% of the width", share * 100.), Tone::Fine));
            }
            Some(table::Asked::Details | table::Asked::Line(_)) => {
                self.note = Some(("this table has no details: its plugin gives none".into(), Tone::Fine));
            }
            // A tree's folding keys, before the plugin's (`keys::taken_at_of`).
            None if let Some(folding) = table::folding_of(key).filter(|_| view.tree()) => match folding {
                table::Folding::Row => self.table.fold(&shown),
                table::Folding::All => self.table.fold_all(&shown),
                table::Folding::Shape => {
                    let shape = match self.table.shape(self.table_rows()) {
                        table::Shape::Tree => table::Shape::Flat,
                        table::Shape::Flat => table::Shape::Tree,
                    };
                    self.table.shape = Some(shape);
                    self.shapes.insert(view.id, shape);
                    let said = if shape == table::Shape::Tree { "a tree" } else { "the rows flat" };
                    self.note = Some((said.into(), Tone::Fine));
                }
            },
            None if key.name == "tab" => {
                // A chart under the table is the next part.
                let below = self.chart_below().is_some() && self.zoom != Zoom::Rows;
                self.nav.zone = if below { Zone::Conversation } else { Zone::Side };
                return true;
            }
            None if self.chart_below().is_some() && key.typed == Some('z') => {
                self.zoom = if self.zoom == Zoom::Rows { Zoom::Both } else { Zoom::Rows };
                return true;
            }
            // UnifyTerm's own keys come before a plugin's (the help says which of its keys are not given).
            None if self.chart_below().is_some() && !below_hand_over(ViewKind::Table, key) => return false,
            None if !rows_hand_over(ViewKind::Table, key) => return false,
            None => return self.action_key(Zone::List, key, cx),
        }
        // The cursor's place after a sort or a move: kept in sight, its details read.
        let shown = self.table_shown();
        let at = self.table.at(&shown);
        self.table.put(&shown, at);
        reveal(&self.rows_scroll, at, table::ROW_HEIGHT);
        if self.table.current(&shown).map(|row| row.id.clone()) != was {
            self.read_details(RowRead::OfAnother, cx);
            self.read_chart_below(RowRead::OfAnother, cx);
            self.read_stats_of_row(cx);
        }
        true
    }

    /// A key on the log: following, the cursor, a search's hits, what shows, Tab, or one of the
    /// plugin's keys; whether it was one.
    fn log_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        // A log with its volume: H and L choose a bar, and go to its first line.
        if let Some(by) = log::bar_of(key).filter(|_| self.current_view().is_some_and(View::log_volume)) {
            let shown = self.log.shown(&self.query());
            self.log.choose_bar(&shown, by);
            self.sync_log();
            return true;
        }
        let Some(asked) = log::asked_of(key) else {
            if key.name == "tab" {
                self.nav.zone = Zone::Side;
                return true;
            }
            return rows_hand_over(ViewKind::Log, key) && self.action_key(Zone::List, key, cx);
        };
        let query = self.query();
        let shown = self.log.shown(&query);
        // Stopped by scrolling, with no cursor: the last line in sight is the one copied.
        let in_sight = (asked == log::Asked::Copy && self.log.cursor.is_none() && self.log.follow != log::Follow::On)
            .then(|| self.log_seen_end.checked_sub(1).and_then(|at| self.log_rows.get(at)).copied())
            .flatten()
            .and_then(|seq| self.log.by_seq(seq).map(|line| line.plain.clone()));
        let taken = match in_sight {
            Some(text) => log::Taken::Copy(text),
            None => self.log.take(asked, &shown, &query),
        };
        match taken {
            log::Taken::Done => {}
            log::Taken::Said(text) => self.note = Some((text, Tone::Fine)),
            log::Taken::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                self.note = Some((format!("copied {} characters", text.chars().count()), Tone::Fine));
            }
            log::Taken::Reopen => {
                if matches!(self.log.stream, log::Stream::Ended(_) | log::Stream::Closed) {
                    self.log.stream = log::Stream::Closed;
                    self.open_log(cx);
                } else {
                    self.note = Some(("the log is open".into(), Tone::Fine));
                }
            }
        }
        // Stopping keeps the lines in sight; anything else shows the lines as they are now.
        if asked != log::Asked::Pause || self.log.follow == log::Follow::On {
            self.sync_log();
        }
        true
    }

    /// The id of what an action of an item acts on now: the item chosen, the event chosen, the
    /// row at the cursor, what the log is of.
    fn chosen_now(&self) -> Option<String> {
        if self.is_agenda() {
            return self.agenda.chosen().map(|event| event.id.clone());
        }
        if self.is_table() || self.is_sources() {
            return self.table.current(&self.table_shown()).map(|row| row.id.clone());
        }
        if self.is_log() {
            return self.log.item.clone();
        }
        if self.is_timeline() {
            return self.timeline.current(&self.timeline_shown()).map(str::to_owned);
        }
        if let Some(spec) = self.chart_spec() {
            // The place at the cursor: a category's name, a moment in milliseconds, a number.
            let (_, places) = self.chart_now();
            let x = self.chart.at(&places).and_then(|at| places.get(at)).copied()?;
            return Some(match spec.x.kind {
                unifyterm_plugin::manifest::XKind::Category => {
                    chart::x_text(spec.x.kind, x, &self.chart.categories, f64::INFINITY)
                }
                unifyterm_plugin::manifest::XKind::Time => chart::millis(x).to_string(),
                unifyterm_plugin::manifest::XKind::Number | unifyterm_plugin::manifest::XKind::Unknown => x.to_string(),
            });
        }
        self.chosen.clone().filter(|id| self.items.iter().any(|item| item.id == *id))
    }

    /// The rows `ids` by their first cells, as the table shows them (a row without one, by its id).
    fn row_names(&self, ids: &[String]) -> Vec<String> {
        let columns = self.table_columns();
        let Some(first) = columns.first() else { return ids.to_vec() };
        let now = unifyterm_history::now_ms();
        ids.iter()
            .map(|id| {
                self.table
                    .rows
                    .iter()
                    .find(|row| row.id == *id)
                    .map(|row| {
                        table::cell_text(first.kind, row.cells.get(&first.id).unwrap_or(&serde_json::Value::Null), now)
                    })
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| id.clone())
            })
            .collect()
    }

    /// The row `id` by its first cell, as the table shows it (not in the table: by its id).
    fn item_name(&self, id: &str) -> String {
        self.row_names(&[id.to_owned()]).into_iter().next().unwrap_or_else(|| id.to_owned())
    }

    /// The rows marked, in the order shown (those the search hides after them).
    fn marked_in_order(&self) -> Vec<String> {
        let shown = self.table_shown();
        let mut marked: Vec<String> = shown
            .iter()
            .map(|at| self.table.rows[*at].id.clone())
            .filter(|id| self.table.marked.contains(id))
            .collect();
        marked.extend(self.table.marked.iter().filter(|id| !marked.contains(id)).cloned().collect::<Vec<_>>());
        marked
    }

    /// The form of the plugin's action `action` opens over the view, for what is chosen now.
    fn open_form(&mut self, action: &Action, form: unifyterm_plugin::manifest::Form) {
        let Some(to) = self.params_for(action) else { return };
        let ask = asked_first(action);
        let day = if self.is_agenda() { self.agenda.day } else { chrono::Local::now().date_naive() };
        self.filling = Some(form::Filling::new(form, to, ask, day));
        self.note = None;
    }

    /// A key while a form is open.
    fn form_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) {
        let Some(filling) = &mut self.filling else { return };
        let asked = if key.ctrl && key.name == "v" && filling.editing {
            let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
            Some(filling.typed(&text))
        } else {
            filling.key(key)
        };
        self.nav.mode = if filling.editing { Mode::Insert } else { Mode::Normal };
        if let Some(asked) = asked {
            self.form_asked(asked, cx);
        }
    }

    /// Does what the form asked.
    fn form_asked(&mut self, asked: form::Asked, cx: &mut Context<'_, Self>) {
        match asked {
            form::Asked::Done => {}
            form::Asked::Close => {
                self.filling = None;
                self.nav.mode = Mode::Normal;
            }
            form::Asked::Suggest(query) => {
                let Some(filling) = &mut self.filling else { return };
                filling.asked += 1;
                let asked = filling.asked;
                let params = unifyterm_plugin::types::PeopleSuggestParams { query: query.clone() };
                self.ask(Ask::People(params), cx, move |this, got, _| {
                    if let (Ok(Answer::People(found)), Some(filling)) = (got, &mut this.filling)
                        && filling.asked == asked
                    {
                        filling.offer(&query, found.people);
                    }
                });
            }
            form::Asked::Submit(run) if self.filling.as_ref().is_some_and(|filling| filling.entry.is_some()) => {
                self.save_entry(&run.form.unwrap_or_default(), cx);
            }
            form::Asked::Submit(run) => {
                let ask = self.filling.as_ref().and_then(|filling| filling.ask.clone());
                match ask {
                    Some(text) => self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending::Run(*run) }),
                    None => self.run_action(*run, cx),
                }
            }
        }
    }

    /// Reads the events of the week of the day shown, with the filter (the calendars).
    fn read_week(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view() else { return };
        let monday = agenda::monday(self.agenda.day);
        let next = monday.checked_add_days(chrono::Days::new(7)).unwrap_or(monday);
        let params = EventsListParams {
            view: view.id.clone(),
            from: agenda::start_ms(monday),
            to: agenda::start_ms(next),
            filter: view.filters.get(self.filter).cloned(),
        };
        self.agenda.asked += 1;
        let asked = self.agenda.asked;
        self.ask(Ask::Events(params), cx, move |this, got, _| {
            if asked == this.agenda.asked
                && let Ok(Answer::Events(list)) = this.read_said(Read::Week, got)
            {
                this.agenda.read(monday, list.events);
            }
        });
    }

    /// A key on a calendar's events: a move, Tab, or one of the plugin's keys; whether it was one.
    fn agenda_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        if let Some(step) = agenda::move_of(key) {
            self.agenda.step(step, chrono::Local::now().date_naive());
            if self.agenda.wanted().is_some() {
                self.read_week(cx);
            }
            return true;
        }
        if key.name == "tab" {
            self.nav.zone = Zone::Side;
            return true;
        }
        if key.typed == Some('/') {
            self.note =
                Some(("a calendar is not searched: h l j k go through the days, n N the events".into(), Tone::Fine));
            return true;
        }
        // UnifyTerm's own keys come before a plugin's, as on a table's rows.
        rows_hand_over(ViewKind::Agenda, key) && self.action_key(Zone::List, key, cx)
    }

    /// Opens the item `id`: its conversation is read from the plugin (that is reading it). In a
    /// calendar, the event `id` of the day shown is chosen.
    fn choose(&mut self, id: String, cx: &mut Context<'_, Self>) {
        if self.is_agenda() {
            self.agenda.choose(&id);
            return;
        }
        if self.is_table() {
            self.table.aim(id);
            self.read_details(RowRead::OfAnother, cx);
            return;
        }
        if self.is_log() {
            return self.log_of(Some(id), cx);
        }
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        if self.chosen.as_ref() != Some(&id) {
            self.quotes_open.clear();
            self.nav.visual = None;
            // What was read of it last shows at once while it is read anew; else nothing shows
            // till it is read, not the conversation chosen before.
            self.thread = self.kept.get(&view, &id).cloned();
            self.nav.message_at = self.thread.as_ref().map_or(0, |thread| thread.messages.len().saturating_sub(1));
        }
        self.chosen = Some(id.clone());
        self.keep_writing_if_it_stays();
        self.list_scroll.scroll_to_item(self.items.iter().position(|item| item.id == id).unwrap_or(0));
        self.threads_asked += 1;
        let asked = self.threads_asked;
        self.ask(Ask::Thread(ThreadGetParams { view: view.clone(), id }), cx, move |this, got, _| {
            this.thread_answered(&view, asked, got, threads::Cursor::FollowsLast);
        });
    }

    /// The plugin's answer for a conversation of `view`, asked as the `asked`th. A conversation is
    /// kept (one asked before the last too); it shows when it is of the last asked, the cursor
    /// placed as `cursor` says. What else it answered is said, of the last asked only.
    fn thread_answered(&mut self, view: &str, asked: u64, got: Result<Answer, String>, cursor: threads::Cursor) {
        if let Ok(Answer::Thread(thread)) = &got {
            self.kept.keep(view, thread.clone());
        }
        if asked != self.threads_asked {
            return;
        }
        self.threads_answered = asked;
        if let Ok(Answer::Thread(thread)) = self.read_said(Read::Thread, got) {
            self.nav.message_at = threads::cursor_after(self.thread.as_ref(), self.nav.message_at, &thread, cursor);
            self.thread = Some(thread);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let key = Key::of(&event.keystroke);
        // A form takes every key while it is open (a confirmation over it first), but a key that
        // types text into a field: that one goes on, so that its text comes, as text.
        if self.nav.overlay.is_none()
            && let Some(filling) = &self.filling
        {
            if inbox::types_text(&event.keystroke) && filling.lets_text_through(&key) {
                return;
            }
            self.form_key(&key, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // A file shown whole takes the keys (0.40): its own, `q` closing it as the page is left,
        // and the window's with Ctrl; any other does nothing while it shows.
        if self.nav.overlay.is_none() && self.preview.is_some() {
            if self.preview_key(&key, cx) {
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if key.typed == Some('q') {
                self.close_preview();
            } else if !key.ctrl {
                cx.stop_propagation();
                return;
            }
        }
        // A calendar's events have keys of their own; the rest are the inbox's (the views, help,
        // a confirmation, leaving).
        if self.is_agenda()
            && self.nav.overlay.is_none()
            && self.nav.zone != Zone::Side
            && self.nav.mode == Mode::Normal
            && self.agenda_key(&key, cx)
        {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // A table's rows and a log's lines have keys of their own too.
        let own_keys = self.nav.overlay.is_none() && self.nav.zone != Zone::Side && self.nav.mode == Mode::Normal;
        let on_chart = self.chart_below().is_some() && self.nav.zone == Zone::Conversation;
        if own_keys
            && ((on_chart && self.chart_key(&key, cx))
                || (self.is_table() && !on_chart && self.table_key(&key, cx))
                || (self.is_sources() && self.sources_key(&key, cx))
                || (self.is_log() && self.log_key(&key, cx))
                || (self.is_chart() && self.chart_key(&key, cx))
                || (self.is_timeline() && self.timeline_key(&key, cx)))
        {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let listed: Vec<String> = self.items.iter().map(|item| item.id.clone()).collect();
        let texts: Vec<String> = self.thread.as_ref().map_or_default(|thread| {
            thread
                .messages
                .iter()
                .map(|message| {
                    let open = if self.quotes_open.contains(&message.id) { Open::Yes } else { Open::No };
                    self.body_of(message).shown(open).text.clone()
                })
                .collect()
        });
        let messages: Vec<&str> = texts.iter().map(String::as_str).collect();
        let files = self.current_message().map_or(0, |message| message.files.len());
        let chosen = self.chosen.clone();
        let facts = Facts {
            side: self.side_facts(),
            listed: &listed,
            chosen: chosen.as_ref(),
            messages: &messages,
            files,
            zones: self.zones(),
        };
        let taken = match inbox::take(&mut self.nav, &key, &facts) {
            Outcome::NotMine => false,
            Outcome::Done => true,
            Outcome::Do(step) => self.run_step(step, window, cx),
        };
        // A calendar, a table, a log and a chart have two zones: the views, and what the view shows.
        // A table with a chart under it has three: the chart is the third (none while the rows fill the view).
        let chart_zone = self.chart_below().is_some() && self.zoom != Zoom::Rows;
        if (self.is_agenda()
            || self.is_table()
            || self.is_sources()
            || self.is_log()
            || self.is_chart()
            || self.is_timeline())
            && (self.nav.zone == Zone::Compose || (self.nav.zone == Zone::Conversation && !chart_zone))
        {
            self.nav.zone = Zone::List;
        }
        if self.chart_below().is_some() && self.zoom == Zoom::Chart && self.nav.zone == Zone::List {
            self.nav.zone = Zone::Conversation;
        }
        if taken {
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn current_message(&self) -> Option<&unifyterm_plugin::types::Message> {
        self.thread.as_ref().and_then(|thread| thread.messages.get(self.nav.message_at))
    }

    /// Does what a key said; whether the key was the view's.
    fn run_step(&mut self, step: Step<String, Pending>, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        match step {
            Step::Leave => cx.emit(PluginEvent::Leave),
            Step::Searched if self.is_log() => self.sync_log(),
            // A chart's search picks among its series: nothing to read again.
            Step::Searched if self.is_chart() => {}
            // A timeline's search picks among the rows read.
            Step::Searched if self.is_timeline() => {}
            Step::Searched => self.read_list(cx),
            Step::Choose(id) => self.choose(id, cx),
            Step::Open(id) => {
                self.choose(id, cx);
                self.nav.zone = Zone::Conversation;
            }
            Step::Scrolled(at) => self.stream.scroll_to_item(at),
            Step::HalfPage(way) => self.half_page(way),
            Step::Filter(by) => {
                let count = self.current_view().map_or(0, |view| view.filters.len());
                if let Some(next) = next_filter(self.filter, count, by) {
                    self.set_filter(next, cx);
                    let label = self.current_view().and_then(|view| view.filters.get(self.filter)).cloned();
                    self.note = Some((format!("showing: {}", label.unwrap_or_default()), Tone::Fine));
                }
            }
            Step::New => self.write_new(),
            Step::Write => {
                if self.writing.is_none() && !self.start_answer() {
                    self.nav.mode = Mode::Normal;
                }
            }
            Step::Quote(text) => self.quote(&text),
            Step::Compose(key) => return self.compose_key(&key, cx),
            Step::Copy(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                self.note = Some((format!("copied {} characters", text.chars().count()), Tone::Fine));
            }
            Step::ToggleQuoted(at) => {
                if let Some(id) = self.thread.as_ref().and_then(|thread| thread.messages.get(at)).map(|m| m.id.clone())
                    && !self.quotes_open.remove(&id)
                {
                    self.quotes_open.insert(id);
                }
            }
            Step::NoFiles => self.note = Some(("this message has no files".into(), Tone::Fine)),
            Step::File(index, then) => self.file(index, then, cx),
            Step::FileAt(at) => self.overlay_scroll.scroll_to_item(if at == 0 { 0 } else { at + 1 }),
            Step::CardBy(lines) => look::scroll_card(&self.overlay_scroll, lines),
            Step::Confirmed(Pending::Run(run)) => self.run_action(run, cx),
            Step::Confirmed(Pending::Remove { view, id, secrets }) => self.remove_entry((view, id), secrets, cx),
            // A "y" pressed as the question came up was meant for something else: nothing runs.
            // A "y" handled before the question could be seen a while (pressed as it came up, or
            // waiting while the window was busy) was meant for something else: nothing runs.
            Step::Confirmed(Pending::Tab(..)) if self.tab_drawn_at.is_none_or(|at| at.elapsed() < TAB_ASK_LEAST) => {
                self.note = Some((
                    "the tab was not opened: y came as the question showed; run the action again".into(),
                    Tone::Wrong,
                ));
            }
            Step::Confirmed(Pending::Tab(tab)) => {
                let title = if tab.title.trim().is_empty() {
                    self.name.clone()
                } else {
                    format!("{} {}", self.name, tab.title)
                };
                cx.emit(PluginEvent::OpenTab { title, command: tab.command });
            }
            Step::NotDone => self.note = Some(("not done".into(), Tone::Fine)),
            Step::SideEnter(place) => {
                // A place in the list, the view at it.
                if let Some(at) = self.listed_views().get(place).copied()
                    && at != self.view
                {
                    self.switch_view(at, cx);
                    self.read_list(cx);
                }
            }
            Step::Source(zone, key) => return self.action_key(zone, &key, cx),
        }
        let _ = window;
        true
    }

    /// Writing for the plugin's action `action` begins (words begun for it before stay).
    fn start_writing(&mut self, action: &Action) {
        let Some(to) = self.params_for(action) else { return };
        if self.writing.as_ref().is_none_or(|writing| writing.to != to) {
            let ask = send_question(action);
            self.writing = Some(Writing { to, title: action.title.clone(), ask, body: String::new() });
        }
        // An answer begins with the draft waiting in its conversation (an agent's, the plugin's),
        // whichever key began it.
        let draft = self.thread.as_ref().filter(|_| action.on == Scope::Thread).and_then(|thread| thread.draft.clone());
        if let (Some(writing), Some(draft)) = (&mut self.writing, draft) {
            begin_with_draft(writing, &draft);
        }
        self.nav.zone = Zone::Compose;
        self.nav.mode = Mode::Insert;
    }

    /// What is written for another item than the one chosen now goes (an answer belongs to its
    /// conversation); what is new stays.
    fn keep_writing_if_it_stays(&mut self) {
        if self.writing.as_ref().is_some_and(|writing| !writing.stays_with(self.chosen.as_deref())) {
            self.writing = None;
            self.composing.clear();
            if self.nav.zone == Zone::Compose {
                self.nav.mode = Mode::Normal;
            }
        }
    }

    /// What the plugin is asked to run `action` with now: on the view shown, the item chosen, the
    /// message at the cursor, as the action is of one.
    fn params_for(&self, action: &Action) -> Option<ActionRunParams> {
        let view = self.current_view()?.id.clone();
        if self.is_agenda() || self.is_table() || self.is_log() {
            return Some(action_params(action, &view, self.chosen_now().as_deref(), None));
        }
        let message = self.current_message().map(|message| message.id.clone());
        Some(action_params(action, &view, self.chosen.as_deref(), message.as_deref()))
    }

    /// An answer to the conversation shown begins: the first of the plugin's actions of a
    /// conversation that takes what is written. Whether there was one.
    fn start_answer(&mut self) -> bool {
        let answer = self
            .actions_in(Zone::Conversation)
            .into_iter()
            .find(|action| action.input == Some(Input::Compose) && action.on == Scope::Thread)
            .cloned();
        match (answer, &self.thread) {
            (Some(action), Some(_)) => {
                self.start_writing(&action);
                true
            }
            (Some(_), None) => {
                self.note = Some(("nothing to answer: open a conversation first".into(), Tone::Fine));
                false
            }
            (None, _) => {
                self.note = Some(("this plugin takes nothing written here".into(), Tone::Fine));
                false
            }
        }
    }

    /// `c`: something new is written, with the plugin's action of the view that takes it.
    fn write_new(&mut self) {
        let new = self.actions_in(Zone::Side).into_iter().find(|action| action.input == Some(Input::Compose)).cloned();
        if let Some(action) = new {
            self.start_writing(&action);
        } else {
            self.nav.mode = Mode::Normal;
            self.note = Some(("nothing new is written in this view".into(), Tone::Fine));
        }
    }

    /// `text` quoted (each line after "> ") at the head of what is written, an answer begun when
    /// nothing is.
    fn quote(&mut self, text: &str) {
        if self.writing.is_none() && !self.start_answer() {
            return;
        }
        if let Some(writing) = &mut self.writing {
            writing.body = quoted_into(text, &writing.body);
        }
        self.nav.zone = Zone::Compose;
        self.nav.mode = Mode::Insert;
        self.note = Some(("quoted into what is written".into(), Tone::Fine));
    }

    /// A key while writing; whether it was one.
    fn compose_key(&mut self, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(writing) = &mut self.writing else {
            self.nav.mode = Mode::Normal;
            return true;
        };
        match key.name.as_str() {
            "escape" => {
                self.nav.mode = Mode::Normal;
                self.composing.clear();
            }
            "enter" if key.ctrl => self.ask_send(),
            "enter" => writing.body.push('\n'),
            "backspace" => {
                writing.body.pop();
            }
            "v" if key.ctrl => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    writing.body.push_str(&text);
                }
            }
            _ => return false,
        }
        true
    }

    /// Asks before what is written is sent, as the plugin says to ask; nothing written, nothing
    /// to send.
    fn ask_send(&mut self) {
        let Some(writing) = &self.writing else { return };
        if self.sending {
            self.note = Some(("sending…".into(), Tone::Fine));
            return;
        }
        if writing.body.trim().is_empty() {
            self.note = Some(("nothing written yet".into(), Tone::Fine));
            return;
        }
        let text = writing.ask.clone();
        let compose = Compose { body: writing.body.clone(), ..Compose::default() };
        let run = ActionRunParams { compose: Some(compose), ..writing.to.clone() };
        self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending::Run(run) });
    }

    /// Half a page of the conversation; the keys are then on the message at the top.
    fn half_page(&mut self, way: Direction) {
        let at = self.stream.offset();
        let view = f32::from(self.stream.bounds().size.height);
        let most = f32::from(self.stream.max_offset().y);
        let y = inbox::half_page(f32::from(at.y), view, most, way);
        self.stream.set_offset(gpui::point(at.x, px(y)));
        let count = self.thread.as_ref().map_or(0, |thread| thread.messages.len());
        self.nav.message_at = self.stream.top_item().min(count.saturating_sub(1));
    }

    /// The keys UnifyTerm takes first in the part the keys are in ([`unifyterm_plugin::keys`]).
    fn taken_here(&self) -> Vec<unifyterm_plugin::keys::Taken> {
        use unifyterm_plugin::keys::Part;
        let Some(view) = self.current_view() else { return Vec::new() };
        let part = match self.nav.zone {
            Zone::Side => Part::Views,
            Zone::List if view.kind == ViewKind::Sources => Part::Sources,
            Zone::List => Part::Rows,
            Zone::Conversation if view.chart_below().is_some() => Part::Chart,
            Zone::Conversation => Part::Conversation,
            Zone::Compose => return Vec::new(),
        };
        unifyterm_plugin::keys::taken_at_of(view, part)
    }

    /// The plugin's actions that the keys of `zone` may run in the view shown: in a calendar's
    /// events, those of an event and those of the view.
    fn actions_in(&self, zone: Zone) -> Vec<&Action> {
        let Some(view) = self.current_view() else { return Vec::new() };
        actions_pressed(self.manifest.as_ref(), &view.id, zone)
    }

    /// A key of the plugin's own: the action it names in `zone`; whether there was one.
    fn action_key(&mut self, zone: Zone, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(typed) = key.typed else { return false };
        let found = self.actions_in(zone).into_iter().find(|action| action.runs_on(&typed.to_string()));
        let Some(action) = found.cloned() else { return false };
        if action.on != Scope::View && self.chosen_now().is_none() {
            let why = if self.is_agenda() {
                "no event chosen: j or k chooses one"
            } else if self.is_table() || self.is_timeline() {
                "no row chosen: j or k chooses one"
            } else if self.is_sources() {
                "no entry chosen: j or k chooses one"
            } else if self.is_log() {
                "this log is of nothing chosen: open it from a row"
            } else {
                "nothing chosen in the list: j or Enter chooses one"
            };
            self.note = Some((why.into(), Tone::Wrong));
            return true;
        }
        if action.input == Some(Input::Compose) {
            self.start_writing(&action);
            return true;
        }
        if let Some(Input::Form(form)) = &action.input {
            self.open_form(&action, form.clone());
            return true;
        }
        let Some(mut run) = self.params_for(&action) else { return true };
        let mut ask = asked_first(&action);
        if self.is_table() && action.on == Scope::Item && !self.table.marked.is_empty() {
            if action.many {
                // Every row marked, each named in the question asked first.
                let marked = self.marked_in_order();
                ask = Some(many_question(&action, &self.row_names(&marked)));
                run.items = Some(marked);
            } else {
                let why = format!("{} acts on the row at the cursor only, not on the rows marked", action.title);
                self.note = Some((why, Tone::Fine));
            }
        }
        match ask {
            Some(text) => self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending::Run(run) }),
            None => self.run_action(run, cx),
        }
        true
    }

    /// Runs the plugin's action as `run` says; its word is the note, and what it opens is chosen.
    /// The list and the conversation are read again.
    fn run_action(&mut self, run: ActionRunParams, cx: &mut Context<'_, Self>) {
        let writes = run.compose.is_some() || run.form.is_some();
        if writes {
            if self.sending {
                return;
            }
            self.sending = true;
            self.note = Some(("sending…".into(), Tone::Fine));
        }
        let sent = run.clone();
        self.ask(Ask::Action(run), cx, move |this, got, cx| {
            if writes {
                this.sending = false;
            }
            this.answered(&sent, got, cx);
        });
    }

    /// The plugin answered the action `sent`: its word is the note, what was written went with it,
    /// and what it opens is chosen; else why not, and what was written stays.
    fn answered(&mut self, sent: &ActionRunParams, got: Result<Answer, String>, cx: &mut Context<'_, Self>) {
        match got {
            Ok(Answer::Action(done)) => {
                // What it opens, or the tab it asks for, says what came of it; else its word, or "done".
                let noted = done.note.is_some();
                self.note = match done.note {
                    Some(note) => Some((note, Tone::Fine)),
                    None if done.open.is_some() || done.tab.is_some() || done.preview.is_some() => None,
                    None => Some(("done".into(), Tone::Fine)),
                };
                // Words to copy (0.41): on this machine's clipboard, said when the plugin said nothing.
                if let Some(text) = done.copy {
                    if !noted {
                        self.note = Some((format!("copied {} characters", text.chars().count()), Tone::Fine));
                    }
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
                // A form went: closed (a newer one, of another action, stays).
                if sent.form.is_some() && self.filling.as_ref().is_some_and(|filling| filling.to.action == sent.action)
                {
                    self.filling = None;
                    self.nav.mode = Mode::Normal;
                }
                // What was written went with it: written no longer, unless more was written since.
                if self.writing.as_ref().is_some_and(|writing| writing.is(sent)) {
                    self.writing = None;
                    self.composing.clear();
                    if self.nav.zone == Zone::Compose {
                        self.nav.mode = Mode::Normal;
                    }
                }
                // A command to run in a new tab: asked first, the command in full.
                if let Some(tab) =
                    done.tab.filter(|tab| tab.command.first().is_some_and(|program| !program.trim().is_empty()))
                {
                    // It comes later than the key that asked: it does not take the place of another
                    // question, nor come up while something is typed.
                    if self.nav.overlay.is_some() || self.nav.mode != Mode::Normal || self.filling.is_some() {
                        let why = "the plugin asked to open a tab while something else was asked or typed: run the action again";
                        self.note = Some((why.into(), Tone::Wrong));
                    } else {
                        let text = format!("Open a tab running: {}?", command_words(&tab.command));
                        let then = Pending::Tab(tab);
                        self.nav.overlay = Some(inbox::Overlay::Confirm { text, then });
                    }
                }
                // A file to show whole (0.40): in place of the view, which is as it was beneath.
                if let Some(path) = done.preview {
                    self.open_preview(path, cx);
                    return;
                }
                // What it opens may be in another view: that view first, then its list.
                let open = done
                    .open
                    .map(|open| (self.views().iter().position(|view| view.id == open.view), open.item, open.of));
                if let Some((Some(at), _, of)) = &open {
                    self.switch_view(*at, cx);
                    // Whose rows the view lists (0.41), until another `open` says otherwise.
                    self.of.clone_from(of);
                }
                if self.is_log() {
                    if let Some((_, item, _)) = open {
                        self.log_of(item, cx);
                    }
                    return;
                }
                if self.is_chart() {
                    match open {
                        Some((_, item, _)) => self.chart_of(item, cx),
                        None => self.read_series(cx),
                    }
                    return;
                }
                if self.is_timeline() {
                    match open {
                        Some((_, item, _)) => self.timeline_of(item, cx),
                        None => self.read_spans(cx),
                    }
                    return;
                }
                self.read_list(cx);
                if let Some(id) = open.and_then(|(_, item, _)| item).or_else(|| self.chosen.clone()) {
                    self.choose(id, cx);
                }
            }
            Ok(_) => self.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => self.note = Some((why, Tone::Wrong)),
        }
    }

    /// The file `index` of the message at the cursor: asked of the plugin, opened only from its
    /// own folder, then opened, saved to Downloads, or shown.
    fn file(&mut self, index: usize, then: Use, cx: &mut Context<'_, Self>) {
        let (Some(view), Some(item), Some(message)) = (
            self.current_view().map(|view| view.id.clone()),
            self.chosen.clone(),
            self.current_message()
                .map(|message| (message.id.clone(), message.files.get(index).map(|f| f.name.clone()))),
        ) else {
            return;
        };
        let (message, name) = (message.0, message.1.unwrap_or_default());
        let params = FileGetParams { view, item, message, index: u32::try_from(index).unwrap_or(u32::MAX) };
        self.note = Some((format!("fetching {name}…"), Tone::Fine));
        self.ask(Ask::File(params), cx, move |this, got, cx| {
            let path = match got {
                Ok(Answer::File(got)) => match &this.folder {
                    Some(folder) => got.within(folder).map_err(|error| format!("{error:#}")),
                    None => Err("no folder for the plugin's files".to_owned()),
                },
                Ok(_) => Err("the plugin answered something else".to_owned()),
                Err(why) => Err(why),
            };
            match (path, then) {
                (Err(why), _) => this.note = Some((why, Tone::Wrong)),
                (Ok(path), Use::Open) => {
                    cx.open_with_system(&path);
                    this.note = Some((format!("opened {name}"), Tone::Fine));
                }
                (Ok(path), Use::Save) => {
                    this.note = Some(match crate::inbox::files::save_to_downloads(&path, &name) {
                        Ok(said) => (said, Tone::Fine),
                        Err(said) => (said, Tone::Wrong),
                    });
                }
                (Ok(path), Use::Preview) => {
                    this.note = None;
                    let size = image::image_dimensions(&path).ok();
                    this.nav.overlay = Some(inbox::Overlay::Preview { name, path, size, cursor: index });
                }
            }
        });
    }
}

/// The plugin's actions that the keys of `zone` may run in the view `view`: of the view at the
/// side, of an item in the list, of the conversation or a message in it; one named for some views
/// only in those.
/// The plugin's actions a key in `zone` of the view `view` may run, in order: the zone's own (an
/// item's on the list, a thread's or a message's in the conversation), then, on the list and in the
/// conversation, the view's own, which are pressed in every part of it (R refreshes from the
/// articles as from the list of views). What UnifyTerm takes in the zone comes before all of them.
fn actions_pressed<'a>(manifest: Option<&'a Manifest>, view: &str, zone: Zone) -> Vec<&'a Action> {
    let mut actions = actions_for(manifest, view, zone);
    if matches!(zone, Zone::List | Zone::Conversation) {
        actions.extend(actions_for(manifest, view, Zone::Side));
    }
    actions
}
fn actions_for<'a>(manifest: Option<&'a Manifest>, view: &str, zone: Zone) -> Vec<&'a Action> {
    let scopes: &[Scope] = match zone {
        Zone::Side => &[Scope::View],
        Zone::List => &[Scope::Item],
        Zone::Conversation => &[Scope::Thread, Scope::Message],
        Zone::Compose => &[],
    };
    manifest
        .iter()
        .flat_map(|manifest| &manifest.actions)
        .filter(|action| scopes.contains(&action.on))
        .filter(|action| action.views.is_empty() || action.views.iter().any(|named| named == view))
        .collect()
}

/// What the plugin is asked to run `action` with: the item chosen unless it is of the view, the
/// message at the cursor only when it is of a message.
fn action_params(action: &Action, view: &str, chosen: Option<&str>, message: Option<&str>) -> ActionRunParams {
    ActionRunParams {
        action: action.id.clone(),
        view: view.to_owned(),
        item: chosen.filter(|_| action.on != Scope::View).map(str::to_owned),
        message: message.filter(|_| action.on == Scope::Message).map(str::to_owned),
        compose: None,
        form: None,
        items: None,
    }
}

/// An answer begun with nothing written begins with the conversation's draft; one with words
/// written keeps them.
fn begin_with_draft(writing: &mut Writing, draft: &str) {
    if writing.body.trim().is_empty() {
        draft.trim_end().clone_into(&mut writing.body);
    }
}

/// Whether the conversation `open` is among the items a `view/changed` names (none named: any).
fn opened_changed(open: &str, items: Option<&[String]>) -> bool {
    items.is_none_or(|items| items.iter().any(|item| item == open))
}

/// `text` quoted (each line after "> ") at the head of `body`, a line between.
fn quoted_into(text: &str, body: &str) -> String {
    let quoted = text.lines().fold(String::new(), |mut quoted, line| {
        quoted.push_str("> ");
        quoted.push_str(line);
        quoted.push('\n');
        quoted
    });
    format!("{quoted}\n{body}")
}

/// What is asked before `action` runs: the plugin's own words, else its title as a question.
fn send_question(action: &Action) -> String {
    action.confirm.clone().unwrap_or_else(|| format!("{}?", action.title))
}

/// The question asked before `action` runs, when one is: an action that sends, or that gives its
/// own question (a restart, a removal), asks first.
fn asked_first(action: &Action) -> Option<String> {
    (action.sends || action.confirm.is_some()).then(|| send_question(action))
}

/// The question asked before `action` runs on every row of `names` (the rows marked, by their
/// first cells): each named.
fn many_question(action: &Action, names: &[String]) -> String {
    format!("{} ({} rows: {})", send_question(action), names.len(), names.join(", "))
}

/// A command as it would be typed: a word with a space or a quote in it quoted.
fn command_words(command: &[String]) -> String {
    command
        .iter()
        .map(|word| {
            // A line break, a control or a direction mark could hide what follows it: written out.
            let word: String = word
                .chars()
                .map(|c| {
                    if c.is_control() || is_direction_mark(c) { c.escape_unicode().to_string() } else { c.to_string() }
                })
                .collect();
            if word.is_empty() || word.contains([' ', '"', '\'']) {
                format!("\"{}\"", word.replace('"', "\\\""))
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The keys of `actions` that run them, each with its action's title: not one UnifyTerm takes
/// first there (`taken`), which pressed does UnifyTerm's (0.37: the foot and a calendar's event).
fn keys_given(actions: &[&Action], taken: &[unifyterm_plugin::keys::Taken]) -> Vec<(String, String)> {
    actions
        .iter()
        .flat_map(|action| action.every_key().map(|key| (key.to_owned(), action.title.clone())))
        .filter(|(key, _)| !taken.iter().any(|taken| key_is(key, taken.key)))
        .collect()
}

/// Whether an action's `key` (as its manifest writes it) is the character `c`.
fn key_is(key: &str, c: char) -> bool {
    let mut chars = key.chars();
    chars.next() == Some(c) && chars.next().is_none()
}

/// A character that turns the direction of the text after it (it can make a command read otherwise).
fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Whether a key on a table's rows, a log's lines, a chart or a calendar's events is UnifyTerm's,
/// before any plugin's: leaving, help, the search, the filters, the zones
/// ([`unifyterm_plugin::keys::EVERYWHERE`]). Not `h`: these are the list, with nothing to its left.
fn host_takes(key: &Key) -> bool {
    matches!(key.name.as_str(), "escape" | "enter" | "tab")
        || key.typed.is_some_and(|c| unifyterm_plugin::keys::EVERYWHERE.iter().any(|taken| taken.key == c))
}

/// The zones of the view `view`: [4] only where one of its actions takes something written (`input:
/// compose`, whatever it is on).
fn zones_of(manifest: Option<&Manifest>, view: &str) -> Zones {
    // A view that names its components has writing where it names a composer.
    let named =
        manifest.and_then(|manifest| manifest.views.iter().find(|shown| shown.id == view)).and_then(View::composer);
    if let Some(composer) = named {
        return if composer { Zones::Four } else { Zones::Three };
    }
    let writes = manifest
        .iter()
        .flat_map(|manifest| &manifest.actions)
        .filter(|action| action.views.is_empty() || action.views.iter().any(|named| named == view))
        .any(|action| action.input == Some(Input::Compose));
    if writes { Zones::Four } else { Zones::Three }
}
/// Where the person stays when the plugin's views change from `before` to `after`, with the view
/// `view` of `before` shown at its filter `filter`: the place of that view in `after` (by its id)
/// and of that filter in it (by its name; none, gone). None: the view is gone.
fn stay_at(before: &[View], after: &[View], view: usize, filter: usize) -> Option<(usize, Option<usize>)> {
    let shown = before.get(view)?;
    // Of another kind now, it is another view, drawn and read otherwise.
    let at = after.iter().position(|kept| kept.id == shown.id && kept.kind == shown.kind)?;
    let filter = match shown.filters.get(filter) {
        Some(name) => after[at].filters.iter().position(|kept| kept == name),
        // It had none: kept while it has none still; filters it has now begin at the first.
        None => after[at].filters.is_empty().then_some(0),
    };
    Some((at, filter))
}

/// The keys of every part, as `?` lists them first.
const EVERYWHERE_HELP: [(&str, &str); 7] = [
    ("1 2 3 4, Tab, h l", "zones"),
    ("j k, g G", "move"),
    ("f F", "filter"),
    ("[ ]", "view before, next view"),
    ("/", "search"),
    ("q", "the terminal"),
    ("?", "these keys"),
];

/// A group of keys as `?` lists it: a key and what it does, each.
type HelpKeys = &'static [(&'static str, &'static str)];

/// The keys of what a view of each kind shows, as `?` lists them where the plugin has one.
const KIND_HELP: [(ViewKind, &str, HelpKeys); 6] = [
    (
        ViewKind::Agenda,
        "[2] Calendar",
        &[
            ("n N", "next, previous event"),
            ("h l, j k", "day, week (as in the small month); H L a week too"),
            ("w", "the week, or the day"),
            ("t", "today"),
            ("g G", "first, last event"),
        ],
    ),
    (
        ViewKind::Table,
        "[2] Table",
        &[
            ("j k, g G", "row, first, last"),
            ("s, S", "sort by the next column, the other way"),
            ("/", "search in every cell"),
            ("Space, Esc", "mark the row, no marks"),
            ("Enter", "the row's details"),
        ],
    ),
    (
        ViewKind::Sources,
        "[2] Entries",
        &[
            ("j k, g G", "entry, first, last"),
            ("a", "add one"),
            ("e", "change the one at the cursor"),
            ("x", "remove it (asks first)"),
            ("y, n", "an agent's proposal: add it (its form first), decline it"),
            ("/", "search in every cell"),
        ],
    ),
    (
        ViewKind::Log,
        "[2] Log",
        &[
            ("Space", "stop where it is, or follow"),
            ("G, g", "the newest (following), the oldest"),
            ("j k", "a line (stopping)"),
            ("/, n N", "search, next and last hit"),
            ("&", "only the lines with it"),
            ("v", "the least level"),
            ("t, w", "times, wrapping"),
            ("y", "copy the line"),
            ("o", "open it again (it ended)"),
        ],
    ),
    (
        ViewKind::Chart,
        "[2] Chart",
        &[
            ("h l, H L", "the cursor: one place, ten"),
            ("g G", "the first, the newest (following)"),
            ("n N, Space", "choose a series, show or hide it"),
            ("- +", "a shorter or longer time"),
            ("t", "the values as a table"),
            ("y", "copy the values at the cursor"),
            ("/", "the series by name"),
        ],
    ),
    (
        ViewKind::Timeline,
        "[2] Timeline",
        &[
            ("j k, g G", "row, first, last"),
            ("o, O", "fold or open the row, every row"),
            ("h l, H L", "the cursor of time: a step, ten"),
            ("Esc", "no cursor of time"),
            ("/", "the rows by name"),
        ],
    ),
];

/// The keys of the views, a row of pills.
const VIEWS_HELP: [(&str, &str); 2] =
    [("h l, g G", "the one beside, the first, the last"), ("j, Enter", "down to the list")];

/// The plugin's keys as `?` lists them, each with what it runs, whether it asks first, and the
/// first view where UnifyTerm takes it first and for what.
fn plugin_key_lines(manifest: &Manifest) -> Vec<(String, String)> {
    let clashes = unifyterm_plugin::keys::taken_in(manifest);
    manifest
        .actions
        .iter()
        .filter_map(|action| {
            let keys: Vec<&str> = action.every_key().collect();
            if keys.is_empty() {
                return None;
            }
            let key = keys.join(" ");
            let asks = if asked_first(action).is_some() { " (asks first)" } else { "" };
            let taken = clashes
                .iter()
                .find(|clash| clash.action == action.id)
                .and_then(|clash| {
                    let view = manifest.views.iter().find(|view| view.id == clash.view)?;
                    // A view's action still runs in the view's other parts: the part is said.
                    let part = if clash.everywhere { String::new() } else { format!(", {}", clash.part.words()) };
                    Some(format!(" (not in {}{part}: UnifyTerm's {} there)", view.title, clash.does))
                })
                .unwrap_or_default();
            Some((key, format!("{}{asks}{taken}", action.title)))
        })
        .collect()
}

/// Whether a table's rows, a log's lines, a chart or a calendar's events hand `key` to the
/// plugin's actions: not a key of their own, Tab, or UnifyTerm's. Their keys are listed in
/// [`unifyterm_plugin::keys`], and tested against this.
fn rows_hand_over(kind: ViewKind, key: &Key) -> bool {
    let own = match kind {
        // Esc with rows marked unmarks them: Esc is UnifyTerm's either way.
        ViewKind::Table => table::asked_of(key, 0).is_some(),
        ViewKind::Log => log::asked_of(key).is_some(),
        ViewKind::Chart => chart::asked_of(key).is_some(),
        ViewKind::Agenda => agenda::move_of(key).is_some() || key.typed == Some('/'),
        ViewKind::Sources => sources::asked_of(key).is_some(),
        ViewKind::Timeline => timeline::asked_of(key, None).is_some(),
        ViewKind::Inbox | ViewKind::Unknown => return false,
    };
    !own && key.name != "tab" && !host_takes(key)
}

/// Whether the rows, or the chart, of a table with a chart under it hand `key` to the plugin's
/// actions: as a table's rows or a chart do, and `z` is UnifyTerm's ([`unifyterm_plugin::keys`]).
fn below_hand_over(kind: ViewKind, key: &Key) -> bool {
    key.typed != Some('z') && rows_hand_over(kind, key)
}

/// The sort as said after `s` or `S`: the column and the way, or the plugin's order.
fn sort_word(table: &table::Table, view: &View) -> String {
    match table.sort.and_then(|(column, order)| Some((view.columns.get(column)?, order))) {
        Some((column, table::Order::Up)) => format!("sorted by {}, up", column.title),
        Some((column, table::Order::Down)) => format!("sorted by {}, down", column.title),
        None => "in the plugin's order".to_owned(),
    }
}

/// The filter after `at` (`by` 1) or before it (-1), round, of `count`; none when there are none.
fn next_filter(at: usize, count: usize, by: isize) -> Option<usize> {
    (count > 0).then(|| (at.cast_signed() + by).rem_euclid(count.cast_signed()).cast_unsigned())
}

/// The color of a log's source `at` among its sources: the theme's, in turn.
fn source_color(at: usize, theme: &crate::theme::Theme) -> Hsla {
    use unifyterm_plugin::types::Color;
    const TURN: [Color; 6] = [Color::Cyan, Color::Magenta, Color::Yellow, Color::Green, Color::Blue, Color::Red];
    crate::accent_of(Some(TURN[at % TURN.len()]), theme).unwrap_or_else(|| solid(theme.muted()))
}

/// A time of day as a log shows it: `14:03:07.250`, here; none, nothing.
fn clock(time: i64) -> String {
    use chrono::TimeZone as _;
    if time <= 0 {
        return String::new();
    }
    chrono::Local.timestamp_millis_opt(time).single().map_or_default(|at| at.format("%H:%M:%S%.3f").to_string())
}

/// How a log line's words are drawn, piece by piece and none over another: its ANSI colors as the
/// theme's, bold, and the hits of `query` (case aside) on `hit`.
fn log_runs(
    line: &log::Line,
    query: &str,
    theme: &crate::theme::Theme,
    hit: Hsla,
) -> Vec<(std::ops::Range<usize>, gpui::HighlightStyle)> {
    // Where each piece of color ends, and where each hit begins and ends: cut at all of them.
    let mut cuts: Vec<usize> = vec![0, line.plain.len()];
    let mut end = 0;
    for span in &line.spans {
        end += span.text.len();
        cuts.push(end);
    }
    let query = query.trim().to_lowercase();
    let lower = line.plain.to_lowercase();
    // A hit is marked only where lowering kept the words' places (it does for most text).
    let hits: Vec<std::ops::Range<usize>> = if query.is_empty() || lower.len() != line.plain.len() {
        Vec::new()
    } else {
        lower.match_indices(&query).map(|(at, found)| at..at + found.len()).collect()
    };
    for found in &hits {
        cuts.extend([found.start, found.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let span_at = |at: usize| {
        let mut end = 0;
        line.spans.iter().find(|span| {
            end += span.text.len();
            at < end
        })
    };
    cuts.windows(2)
        .filter(|pair| {
            pair[0] < pair[1] && line.plain.is_char_boundary(pair[0]) && line.plain.is_char_boundary(pair[1])
        })
        .filter_map(|pair| {
            let span = span_at(pair[0]);
            let color = span.and_then(|span| span.color).map(|ansi| solid(theme.ansi[usize::from(ansi)]));
            let bold = span.is_some_and(|span| span.bold).then_some(FontWeight::BOLD);
            let marked = hits.iter().any(|found| found.start <= pair[0] && pair[1] <= found.end).then_some(hit);
            (color.is_some() || bold.is_some() || marked.is_some()).then(|| {
                (
                    pair[0]..pair[1],
                    gpui::HighlightStyle { color, font_weight: bold, background_color: marked, ..Default::default() },
                )
            })
        })
        .collect()
}

/// A tag's color: the theme's of its name; none, the muted one.
fn tag_color(color: Option<unifyterm_plugin::types::Color>, theme: &crate::theme::Theme) -> Hsla {
    crate::accent_of(color, theme).unwrap_or_else(|| solid(theme.muted()))
}

impl PluginView {
    /// The plugin's mark and title.
    fn side_name(&self) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let accent =
            self.manifest.as_ref().and_then(|manifest| crate::accent_of(manifest.accent, theme)).unwrap_or(colors.ink);
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div().font_weight(FontWeight::SEMIBOLD).text_color(accent).child(SharedString::from(self.mark.clone())),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(self.title.clone())))
    }

    /// The view's filters, the one in use on; each with how many rows it keeps when the table's
    /// plugin said (0.32).
    fn side_filters(&self) -> Vec<look::Filter> {
        let counts = if self.is_table() { Some(&self.table.counts) } else { None };
        self.current_view().map_or_default(|view| {
            view.filters
                .iter()
                .enumerate()
                .map(|(at, label)| look::Filter {
                    label: label.clone().into(),
                    count: counts.and_then(|counts| counts.get(label)).and_then(|count| usize::try_from(*count).ok()),
                    on: at == self.filter,
                })
                .collect()
        })
    }

    /// What a filter pressed does: that filter in use.
    fn filter_click(cx: &mut Context<'_, Self>) -> impl Fn(usize) -> agenda::Click + 'static {
        let view = cx.entity().downgrade();
        move |at| {
            let view = view.clone();
            Box::new(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.set_filter(at, cx);
                    cx.notify();
                });
            })
        }
    }

    /// A strip over a view with nothing listed under its filters (a table, a sources view, a log, a
    /// timeline; 0.32), in place of the column at its left: the plugin, its views, its filters. A
    /// narrow window wraps it; no filter is cut. How the plugin is never shows here: it is said only
    /// while the plugin is not up, and then there are no views but the column's.
    fn strip(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let filters = self.side_filters();
        let chips = (!filters.is_empty()).then(|| look::filter_chips(theme, &filters, Self::filter_click(cx)));
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_1()
            .px_3()
            .py(px(5.))
            .border_1()
            .border_color(self.zone_edge(Zone::Side))
            .child(self.side_name().flex_none().whitespace_nowrap())
            .child(div().flex().flex_wrap().gap_1().min_w_0().children(self.view_pills(cx)))
            .children(chips);
        div().flex_none().bg(seen_through(theme.bar(), theme.opacity)).border_b_1().border_color(colors.rule).child(row)
    }

    /// `main` under the strip.
    fn under_strip(&self, main: impl IntoElement, cx: &mut Context<'_, Self>) -> gpui::Div {
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.strip(cx))
            .child(div().flex_1().min_w_0().min_h_0().flex().child(main))
    }

    /// The views, each a pill, the one shown pressed, the one at the cursor of [1] edged.
    fn view_pills(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::Stateful<gpui::Div>> {
        let colors = self.colors();
        let cursor_at = (self.nav.zone == Zone::Side).then(|| self.nav.side_at(self.side_facts()));
        self.listed_views()
            .into_iter()
            .enumerate()
            .map(|(place, at)| {
                let on = at == self.view;
                let cursor = cursor_at == Some(place);
                let label = self.view_label(at);
                div()
                    .id(("plugin-view", at))
                    .px_2()
                    .py(px(2.))
                    .rounded_full()
                    .border_1()
                    .border_color(if cursor {
                        colors.accent
                    } else if on {
                        colors.rule
                    } else {
                        gpui::transparent_black()
                    })
                    .when(cursor, gpui::Styled::border_dashed)
                    .when(on, |pill| pill.bg(colors.well))
                    .text_size(px(12.))
                    .text_color(if on { colors.ink } else { colors.muted })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.nav.zone = Zone::Side;
                        this.run_step(Step::SideEnter(place), window, cx);
                        cx.notify();
                    }))
                    .child(SharedString::from(label))
            })
            .collect()
    }

    /// The side, in the column at the left: the plugin and its views (each a pill, the one shown
    /// pressed), how it is, and its view's filters.
    fn side(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let filters = self.side_filters();
        let filters = (!filters.is_empty()).then(|| look::filters(theme, &filters, Self::filter_click(cx)));
        div()
            .flex_none()
            .w(px(self.widths.side()))
            .border_1()
            .border_color(self.zone_edge(Zone::Side))
            .child(self.side_name().px_3().pt_2())
            .child(div().flex().flex_wrap().gap_1().px_2().pt_1().pb(px(6.)).children(self.view_pills(cx)))
            .children((!self.status.is_empty()).then(|| {
                div()
                    .px_4()
                    .pb(px(6.))
                    .text_size(px(11.))
                    .text_color(colors.muted)
                    .child(SharedString::from(self.status.clone()))
            }))
            .children(filters)
    }

    /// The calendar's span as it is shown: the week only in a window wide enough for it.
    fn agenda_span(&self) -> agenda::Span {
        if self.agenda.span == agenda::Span::Week && self.widths.window >= agenda::WEEK_NARROWEST {
            agenda::Span::Week
        } else {
            agenda::Span::Day
        }
    }

    /// A calendar: the side with the small month under it, and the day or the week.
    fn agenda_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let today = chrono::Local::now().date_naive();
        let view = cx.entity().downgrade();
        let day_click = move |day: chrono::NaiveDate| -> agenda::Click {
            let view = view.clone();
            Box::new(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    window.focus(&this.focus, cx);
                    (this.agenda.day, this.agenda.at, this.nav.zone) = (day, 0, Zone::List);
                    if this.agenda.wanted().is_some() {
                        this.read_week(cx);
                    }
                    cx.notify();
                });
            })
        };
        let month = agenda::month(theme, &self.agenda, today, &day_click);
        let side = div()
            .w(px(self.widths.list))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(seen_through(theme.bar(), theme.opacity))
            .border_r_1()
            .border_color(colors.rule)
            .child(self.side(cx))
            .child(month);
        let focus = if self.nav.zone == Zone::List { agenda::Focus::Here } else { agenda::Focus::Elsewhere };
        let main = if self.agenda_span() == agenda::Span::Week {
            let view = cx.entity().downgrade();
            let click = move |day: chrono::NaiveDate, at: usize| -> agenda::Click {
                let view = view.clone();
                Box::new(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        window.focus(&this.focus, cx);
                        (this.agenda.day, this.agenda.at, this.nav.zone) = (day, at, Zone::List);
                        cx.notify();
                    });
                })
            };
            agenda::week(theme, &self.agenda, focus, &click, &self.week_follow)
        } else {
            // The event's keys, but those UnifyTerm takes on the events (as the line at the foot).
            let taken = self
                .current_view()
                .map_or_default(|view| unifyterm_plugin::keys::taken_at_of(view, unifyterm_plugin::keys::Part::Rows));
            let keys = keys_given(&self.actions_in(Zone::List), &taken);
            let note = self
                .note
                .as_ref()
                .map(|(text, tone)| (text.clone(), if *tone == Tone::Wrong { colors.wrong } else { colors.muted }));
            let shown = agenda::DayLook {
                now_ms: unifyterm_history::now_ms(),
                focus,
                keys: &keys,
                note,
                follow: &self.day_follow,
            };
            let view = cx.entity().downgrade();
            let click = move |at: usize| -> agenda::Click {
                let view = view.clone();
                Box::new(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        window.focus(&this.focus, cx);
                        (this.agenda.at, this.nav.zone) = (at, Zone::List);
                        cx.notify();
                    });
                })
            };
            agenda::day(theme, &self.agenda, &shown, &click)
        };
        div().flex_1().min_w_0().min_h_0().flex().child(side).child(main)
    }

    /// The narrow column at the left of a chart, or of a table with a chart under it: the plugin,
    /// its views, the filters, and the chart's series under them.
    fn side_column(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        div()
            .w(px(self.widths.side()))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(seen_through(theme.bar(), theme.opacity))
            .border_r_1()
            .border_color(self.colors().rule)
            .child(self.side(cx))
    }

    /// The manifest's rules (none before the plugin says hello).
    fn rules(&self) -> &std::collections::BTreeMap<String, unifyterm_plugin::manifest::Rule> {
        self.manifest.as_ref().map_or(&NO_RULES, |manifest| &manifest.rules)
    }

    /// What a click on the table's row at `place` does: the keys come to the rows, the cursor to
    /// that row, and what follows the row is read.
    fn row_click(entity: WeakEntity<Self>) -> impl Fn(usize) -> agenda::Click + 'static {
        move |place| {
            let entity = entity.clone();
            Box::new(move |_, window, cx| {
                let _ = entity.update(cx, |this, cx| {
                    window.focus(&this.focus, cx);
                    let shown = this.table_shown();
                    this.table.put(&shown, place);
                    this.nav.zone = Zone::List;
                    this.read_details(RowRead::OfAnother, cx);
                    this.read_chart_below(RowRead::OfAnother, cx);
                    this.read_stats_of_row(cx);
                    cx.notify();
                });
            })
        }
    }

    /// A table's body: the side, the table, and the details of the row at the cursor when the view
    /// has them and they show.
    fn table_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let Some(view) = self.current_view().cloned() else { return div().flex_1() };
        let shown = self.table_shown();
        let with_details = view.details && self.table.open == table::Open::Shown;
        let room = self.table_room();
        let details_width = if with_details { self.details_width() } else { 0. };
        let query = self.query();
        let note = self
            .note
            .as_ref()
            .map(|(text, tone)| (text.clone(), if *tone == Tone::Wrong { colors.wrong } else { colors.muted }));
        let outline = self.table.as_tree(self.table_rows()).then(|| self.table.outline(&shown, &query));
        let current = self.table.current(&shown).map(|row| row.id.clone());
        let frame = Rc::new(table::Frame {
            // A sources view's columns are made of its fields.
            columns: self.table_columns(),
            shown,
            query,
            outline,
            now_ms: unifyterm_history::now_ms(),
            width: room - details_width,
            focused: self.nav.zone == Zone::List,
        });
        let look = frame.look(&self.table.marked, self.rules(), note);
        let entity = cx.entity().downgrade();
        let rows = {
            let frame = Rc::clone(&frame);
            let click = Self::row_click(entity.clone());
            uniform_list("table-rows", table::line_count(&self.table, &look), move |places, _, cx| {
                let Some(view) = entity.upgrade() else { return Vec::new() };
                let this = view.read(cx);
                let look = frame.look(&this.table.marked, this.rules(), None);
                table::lines(&this.settings.theme, &this.table, &look, places, &click)
            })
            .track_scroll(&self.rows_scroll)
        };
        let main = table::table(theme, &self.table, &view.title, &look, rows);
        let body = self
            .table
            .details
            .as_ref()
            .filter(|(id, _)| with_details && Some(id) == current.as_ref())
            .and_then(|(id, details)| self.details_body(details, id, cx));
        let details = with_details.then(|| table::details(theme, &self.table, current.as_deref(), body, details_width));
        // The line between them dragged: the details take the room right of the pointer (0.40).
        let rows = div().flex_1().min_w_0().min_h_0().flex().child(main).children(details).on_drag_move(cx.listener(
            |this, moved: &gpui::DragMoveEvent<table::DetailsLine>, _, cx| {
                let (left, room) = (f32::from(moved.bounds.left()), f32::from(moved.bounds.size.width));
                if let Some(share) = table::share_at(f32::from(moved.event.position.x), left, room) {
                    this.move_details_line(share, cx);
                }
            },
        ));
        let Some(spec) = self.chart_spec().cloned().filter(|_| self.chart_below().is_some()) else {
            return self.under_strip(rows, cx);
        };
        // A chart under the table: about a third of the height, or all of it (`z`).
        let side = self.chart_side(self.side_column(cx), &spec, cx);
        let panel = self.chart_panel(&spec, Zone::Conversation);
        let right = div().flex_1().min_w_0().min_h_0().flex().flex_col();
        let right = match self.zoom {
            Zoom::Rows => right.child(rows),
            Zoom::Chart => right.child(div().flex_1().min_h_0().flex().child(panel)),
            Zoom::Both => right
                .child(rows)
                .child(div().flex_none().h(gpui::relative(CHART_SHARE)).min_h(px(CHART_LEAST)).flex().child(panel)),
        };
        div().flex_1().min_w_0().min_h_0().flex().child(side).child(right)
    }

    /// The chart's series at the side: each its color, its title, its value at the cursor, its key;
    /// a click shows or hides it.
    fn chart_series_rows(
        &self,
        spec: &unifyterm_plugin::manifest::Chart,
        x_now: Option<f64>,
        mono: &str,
        cx: &mut Context<'_, Self>,
    ) -> Vec<gpui::Stateful<gpui::Div>> {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let entity = cx.entity().downgrade();
        self.chart
            .series
            .iter()
            .enumerate()
            .map(|(place, series)| {
                let hidden = self.chart.hidden.contains(&series.id);
                // The series n and N chose: Space shows or hides it (0.37).
                let chosen = self.chart.chosen.as_deref() == Some(series.id.as_str());
                let value = x_now
                    .and_then(|x| chart::value_at(series, x))
                    .map_or_else(String::new, |value| chart::value_text(spec.y.kind, value));
                let entity = entity.clone();
                div()
                    .id(("chart-series", place))
                    .flex()
                    .items_center()
                    .gap_2()
                    .mx_2()
                    .px_2()
                    .py(px(3.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .border_1()
                    .border_color(if chosen { colors.accent.opacity(0.7) } else { gpui::transparent_black() })
                    .when(hidden, |row| row.opacity(0.4))
                    .on_click(move |_, _, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            let listed: Vec<usize> = (0..this.chart.series.len()).collect();
                            this.chart.take(chart::Asked::Toggle(place), &[], &listed, 0);
                            cx.notify();
                        });
                    })
                    .child(div().flex_none().size(px(10.)).rounded(px(3.)).bg(chart::color_of(
                        &self.chart,
                        place,
                        theme,
                    )))
                    .child(div().flex_1().truncate().child(SharedString::from(series.title.clone())))
                    .child(
                        div()
                            .flex_none()
                            .font_family(SharedString::from(mono.to_owned()))
                            .text_color(colors.muted)
                            .child(SharedString::from(value)),
                    )
            })
            .collect()
    }

    /// A chart's body: the side with the series under the views (each its color, its value at the
    /// cursor, shown or hidden), then the chart: its head (the range, following or looking back),
    /// the drawing or the values, and a line of counts.
    fn timeline_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let query = self.query();
        let shown = self.timeline_shown();
        let outline = self.timeline.outline(&shown, &query);
        let now = unifyterm_history::now_ms();
        let drawn = self.timeline.drawn(self.timeline_states(), now);
        let span = timeline::span_of(&drawn, now);
        let title = self.current_view().map_or_default(|view| view.title.clone());
        let note = self
            .note
            .as_ref()
            .map(|(text, tone)| (text.clone(), if *tone == Tone::Wrong { colors.wrong } else { colors.muted }));
        let frame = Rc::new(timeline::Frame { shown, outline, drawn, span, now, focused: self.nav.zone == Zone::List });
        let font = &self.settings.config.font.family;
        let look = frame.look(&self.timeline, self.timeline_states(), (&title, note), font);
        let rows = {
            let frame = Rc::clone(&frame);
            let entity = cx.entity().downgrade();
            uniform_list("timeline-rows", frame.shown.len(), move |places, _, cx| {
                let Some(view) = entity.upgrade() else { return Vec::new() };
                let this = view.read(cx);
                let font = &this.settings.config.font.family;
                let look = frame.look(&this.timeline, this.timeline_states(), ("", None), font);
                timeline::lines(&this.settings.theme, &look, places)
            })
            .track_scroll(&self.rows_scroll)
        };
        let main = timeline::timeline(theme, &look, rows);
        self.under_strip(main, cx)
    }

    fn chart_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let Some(spec) = self.chart_spec().cloned() else { return div().flex_1() };
        let side = self.chart_side(self.side_column(cx), &spec, cx);
        div().flex_1().min_w_0().min_h_0().flex().child(side).child(self.chart_panel(&spec, Zone::List))
    }

    /// `side` with the chart's series under the views.
    fn chart_side(
        &self,
        side: gpui::Div,
        spec: &unifyterm_plugin::manifest::Chart,
        cx: &mut Context<'_, Self>,
    ) -> gpui::Div {
        let colors = self.colors();
        let (_, places) = self.chart_now();
        let x_now = self.chart.at(&places).and_then(|at| places.get(at)).copied();
        let mono = self.settings.config.font.family.clone();
        let series_rows = self.chart_series_rows(spec, x_now, &mono, cx);
        side.child(div().px_3().pt_2().pb_1().text_size(px(11.)).text_color(colors.muted).child("SERIES"))
            .children(series_rows)
    }

    /// The chart itself: its head (the range, following or looking back), the drawing or the values,
    /// and a line of counts; its edge lit while the keys are in `zone`.
    fn chart_panel(&self, spec: &unifyterm_plugin::manifest::Chart, zone: Zone) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let spec = spec.clone();
        let title = self.current_view().map_or_default(|view| view.title.clone());
        let (shown, places) = self.chart_now();
        let at = self.chart.at(&places);
        let span = chart::span_of(&spec, &self.chart, &places, unifyterm_history::now_ms());
        let bounds = chart::y_bounds(&self.chart, &shown, &places, &spec);
        let mono = self.settings.config.font.family.clone();
        let chip = |text: String, color: Hsla, on: bool| {
            div()
                .flex_none()
                .px(px(8.))
                .rounded_full()
                .border_1()
                .border_color(color.opacity(0.5))
                .when(on, |chip| chip.bg(colors.well))
                .text_size(px(11.5))
                .text_color(color)
                .child(SharedString::from(text))
        };
        let live = (spec.x.kind == unifyterm_plugin::manifest::XKind::Time).then(|| {
            if self.chart.cursor.is_none() {
                chip("● newest".to_owned(), colors.fine, false)
            } else {
                chip("looking back · G newest".to_owned(), colors.waiting, false)
            }
        });
        let ranges = spec.ranges.iter().enumerate().map(|(at, range)| {
            let on = at == self.chart.range;
            chip(range.clone(), if on { colors.ink } else { colors.muted }, on)
        });
        let of = self.chart.item.as_deref().map_or_default(|item| format!("of {}", self.item_name(item)));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.rule)
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title)))
            .child(div().min_w_0().truncate().text_size(px(12.)).text_color(colors.muted).child(SharedString::from(of)))
            .child(div().flex_1())
            .children(live)
            .children(ranges);
        let rule = spec.y.rule.as_ref().and_then(|name| self.manifest.as_ref()?.rules.get(name));
        let drawing =
            chart::Drawing { spec: &spec, chart: &self.chart, shown: &shown, places: &places, span, bounds, rule };
        let middle = if self.chart.series.is_empty() {
            div().flex_1().p_4().text_size(px(12.5)).text_color(colors.muted).child("No series yet.").into_any_element()
        } else if self.chart.look == chart::Look::Table {
            chart::values(theme, &drawing, at, &self.chart_scroll, &mono).into_any_element()
        } else {
            chart::plot(theme, &drawing, at, &mono).into_any_element()
        };
        let points: usize = shown.iter().map(|at| self.chart.series[*at].points.len()).sum();
        let mut counts = format!("{} series · {points} points", shown.len());
        if !self.chart.hidden.is_empty() {
            let _ = write!(counts, " · {} hidden", self.chart.hidden.len());
        }
        if !self.chart.marks.is_empty() {
            let _ = write!(counts, " · {} marks", self.chart.marks.len());
        }
        // Under a table, the table's head says the note.
        let note = self.note.as_ref().filter(|_| self.chart_below().is_none()).map(|(text, tone)| {
            div()
                .min_w_0()
                .truncate()
                .text_color(if *tone == Tone::Wrong { colors.wrong } else { colors.muted })
                .child(SharedString::from(text.clone()))
        });
        let foot = div()
            .flex()
            .flex_none()
            .gap_3()
            .px_3()
            .py(px(5.))
            .border_t_1()
            .border_color(colors.rule)
            .text_size(px(12.))
            .text_color(colors.muted)
            .child(div().flex_none().child(SharedString::from(counts)))
            .children(note);
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_1()
            .border_color(self.zone_edge(zone))
            .child(head)
            .child(middle)
            .child(foot)
    }

    /// A log's body: the side, then the stream: its head (what it is of, how it is), its lines, and
    /// a line of counts.
    fn log_body(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let title = if self.log.title.is_empty() {
            self.current_view().map_or_default(|view| view.title.clone())
        } else {
            self.log.title.clone()
        };
        let (state, state_color) = match (&self.log.stream, self.log.follow) {
            (log::Stream::Ended(_), _) => ("ended".to_owned(), colors.wrong),
            (log::Stream::Opening(_), _) => ("opening…".to_owned(), colors.muted),
            (log::Stream::Closed, _) => ("not read".to_owned(), colors.muted),
            (log::Stream::Open { .. }, log::Follow::On) => ("● following".to_owned(), colors.fine),
            (log::Stream::Open { .. }, log::Follow::Paused { .. }) => ("stopped".to_owned(), colors.waiting),
        };
        let chip = |text: String, color: Hsla| {
            div()
                .flex_none()
                .px(px(8.))
                .rounded_full()
                .border_1()
                .border_color(color.opacity(0.5))
                .text_size(px(11.5))
                .text_color(color)
                .child(SharedString::from(text))
        };
        let sources =
            self.log.sources.iter().enumerate().map(|(at, source)| chip(source.clone(), source_color(at, theme)));
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.rule)
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title)))
            .children(sources)
            .child(div().flex_1())
            .child(chip(state, state_color))
            .child(chip(format!("level: {}", self.log.least.word()), colors.muted));
        let entity = cx.entity().downgrade();
        let lines = gpui::list(self.log_list.clone(), move |at, _, cx| {
            entity
                .upgrade()
                .map_or_else(|| div().into_any_element(), |view| view.read(cx).log_row(at).into_any_element())
        })
        .flex_1()
        .min_h_0()
        .py_1();
        let shown = self.log_rows.len();
        let errors = self.log.lines.iter().filter(|line| line.level == Some(Level::Error)).count();
        let warnings = self.log.lines.iter().filter(|line| line.level == Some(Level::Warn)).count();
        let mut counts = format!("{shown} of {} lines · {errors} errors · {warnings} warnings", self.log.lines.len());
        if self.log.dropped {
            let _ = write!(counts, " · older lines dropped (keeps {})", self.log.keep);
        }
        if let log::Follow::Paused { newer } = self.log.follow
            && newer > 0
        {
            let _ = write!(counts, " · {newer} new lines: G follows");
        }
        let ended = match &self.log.stream {
            log::Stream::Ended(why) => Some(format!("{why} · o opens it again")),
            _ => None,
        };
        let note = self.note.as_ref().map(|(text, tone)| {
            div()
                .min_w_0()
                .truncate()
                .text_color(if *tone == Tone::Wrong { colors.wrong } else { colors.muted })
                .child(SharedString::from(text.clone()))
        });
        let foot = div()
            .flex()
            .flex_none()
            .gap_3()
            .px_3()
            .py(px(5.))
            .border_t_1()
            .border_color(colors.rule)
            .text_size(px(12.))
            .text_color(colors.muted)
            .child(div().min_w_0().truncate().child(SharedString::from(counts)))
            .children(ended.map(|why| div().flex_none().text_color(colors.wrong).child(SharedString::from(why))))
            .children(note);
        let stream = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_1()
            .border_color(self.zone_edge(Zone::List))
            .child(head)
            .children(self.current_view().is_some_and(View::log_volume).then(|| self.log_volume()))
            .child(lines)
            .child(foot);
        self.under_strip(stream, cx)
    }

    /// The log's volume: a bar for each stretch of time, errors and warnings in their colors; the
    /// bar chosen lit, and what it holds.
    fn log_volume(&self) -> gpui::Div {
        let colors = self.colors();
        let volume = log::volume_of(&self.log);
        let chosen = self.log.bar.and_then(|moment| volume.place_of(moment));
        let most = volume.bars.iter().map(log::Bar::total).max().unwrap_or(0).max(1);
        let height = |count: usize| -> f32 {
            let part = u16::try_from(count * 100 / most).map_or(1., |part| f32::from(part) / 100.);
            part * VOLUME_HEIGHT
        };
        let bars = volume.bars.iter().enumerate().map(|(place, bar)| {
            let lit = chosen == Some(place);
            let piece = |count: usize, color: Hsla| {
                (count > 0)
                    .then(|| div().flex_none().h(px(height(count))).bg(color.opacity(if lit { 1. } else { 0.7 })))
            };
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .justify_end()
                .when(lit, |bar| bar.bg(colors.well))
                .children(piece(bar.errors, colors.wrong))
                .children(piece(bar.warnings, colors.waiting))
                .children(piece(bar.rest, colors.muted))
        });
        let words = match chosen.and_then(|place| volume.bars.get(place)) {
            Some(bar) => format!(
                "{} · {} lines · {} errors · {} warnings · G follows",
                chart::x_text(unifyterm_plugin::manifest::XKind::Time, chart::from_millis(bar.start), &[], 1000.),
                bar.total(),
                bar.errors,
                bar.warnings
            ),
            None if volume.bars.is_empty() => "no lines with a time".to_owned(),
            None => format!("a bar each {} · H L choose one", log::length_words(volume.length)),
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap_1()
            .px_3()
            .py(px(6.))
            .border_b_1()
            .border_color(colors.rule)
            .child(div().flex().items_end().gap(px(1.)).h(px(VOLUME_HEIGHT)).children(bars))
            .child(div().truncate().text_size(px(11.5)).text_color(colors.muted).child(SharedString::from(words)))
    }

    /// The line `at` of the log's list: its time, its source, its level, its words in their colors
    /// with the search's hits marked; the cursor's line pressed.
    fn log_row(&self, at: usize) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let Some(line) = self.log_rows.get(at).and_then(|seq| self.log.by_seq(*seq)) else {
            return div().px_3().text_size(px(12.)).text_color(colors.muted).child("(a line that went)");
        };
        let chosen =
            self.log.cursor.and_then(|place| self.log.lines.get(place)).is_some_and(|kept| kept.seq == line.seq);
        let level_color = match line.level {
            Some(Level::Error) => colors.wrong,
            Some(Level::Warn) => colors.waiting,
            Some(Level::Info) => {
                crate::accent_of(Some(unifyterm_plugin::types::Color::Blue), theme).unwrap_or(colors.ink)
            }
            _ => colors.muted,
        };
        let level = match line.level {
            Some(Level::Error) => "ERROR",
            Some(Level::Warn) => "WARN",
            Some(Level::Info) => "INFO",
            Some(Level::Debug) => "DEBUG",
            Some(Level::Trace) => "TRACE",
            Some(Level::Unknown) | None => "",
        };
        let query = self.query();
        let runs = log_runs(line, &query, theme, colors.waiting.opacity(0.35));
        let ink = if matches!(line.level, Some(Level::Error)) { colors.wrong } else { colors.ink };
        let text = gpui::StyledText::new(SharedString::from(line.plain.clone())).with_highlights(runs);
        let words = div().flex_1().min_w_0().text_color(ink);
        let words = if self.log.wrap == log::Shown::Yes { words } else { words.whitespace_nowrap().overflow_hidden() };
        // One source: the head names it; several: each line names its own.
        let source = line.source.as_ref().filter(|_| self.log.sources.len() > 1).map(|source| {
            let at = self.log.sources.iter().position(|known| known == source).unwrap_or(0);
            div()
                .flex_none()
                .w(px(110.))
                .truncate()
                .text_color(source_color(at, theme))
                .child(SharedString::from(source.clone()))
        });
        div()
            .w_full()
            .flex()
            .gap_3()
            .px_3()
            .font_family(SharedString::from(self.settings.config.font.family.clone()))
            .text_size(px(12.5))
            .line_height(px(19.))
            .when(chosen, |row| row.bg(colors.well))
            .children(
                (self.log.times == log::Shown::Yes)
                    .then(|| div().flex_none().text_color(colors.muted).child(SharedString::from(clock(line.time)))),
            )
            .children(source)
            .child(
                div()
                    .flex_none()
                    .w(px(44.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(level_color)
                    .child(SharedString::from(level)),
            )
            .child(words.child(text))
    }

    fn zone_edge(&self, zone: Zone) -> Hsla {
        if self.nav.zone == zone { self.colors().accent.opacity(0.5) } else { gpui::transparent_black() }
    }

    /// The list: the side, then the items.
    fn list(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let rows: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .map(|(at, item)| {
                let tag = match item.waiting {
                    Some(Waiting::You) => Some(("↩ waiting for you".to_owned(), colors.waiting)),
                    Some(Waiting::Them) => Some(("↗ waiting for theirs".to_owned(), colors.muted)),
                    None => None,
                };
                let row = look::Row {
                    key: at,
                    title: item.title.clone(),
                    unread: item.unread,
                    at_ms: item.time,
                    badges: item.tags.iter().map(|tag| (tag.text.clone(), tag_color(tag.color, theme))).collect(),
                    line: item.subtitle.clone(),
                    tag,
                    chosen: self.chosen.as_ref() == Some(&item.id),
                };
                let id = item.id.clone();
                look::row(
                    theme,
                    &row,
                    cx.listener(move |this, _, window, cx| {
                        window.focus(&this.focus, cx);
                        this.nav.zone = Zone::List;
                        this.choose(id.clone(), cx);
                    }),
                )
            })
            .collect();
        let empty = (rows.is_empty() && self.manifest.is_some())
            .then(|| div().p_4().text_size(px(12.)).text_color(colors.muted).child("Nothing here."));
        div()
            .w(px(self.widths.list))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(seen_through(theme.bar(), theme.opacity))
            .border_r_1()
            .border_color(colors.rule)
            .child(self.side(cx))
            .child(
                div()
                    .id("items")
                    .track_scroll(&self.list_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .border_1()
                    .border_color(self.zone_edge(Zone::List))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.nav.zone = Zone::List;
                            cx.notify();
                        }),
                    )
                    .children(rows)
                    .children(empty),
            )
    }

    /// The conversation chosen: its head, its messages as bubbles, its draft.
    fn conversation(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let colors = self.colors();
        let Some(thread) = &self.thread else {
            let text = if self.manifest.is_none() {
                self.status.clone()
            } else if self.items.is_empty() {
                "Nothing here yet.".to_owned()
            } else if self.chosen.is_some() && self.threads_answered < self.threads_asked {
                "reading…".to_owned()
            } else if self.chosen.is_some() {
                "This conversation was not read.".to_owned()
            } else {
                "Choose one on the left.".to_owned()
            };
            return look::centered(&colors, text);
        };
        let head = div()
            .flex_none()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(colors.rule)
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(15.))
                    .child(SharedString::from(thread.title.clone())),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(colors.muted)
                    .child(SharedString::from(thread.people.join(" · "))),
            );
        let bubbles = self.bubbles(thread, cx);
        let draft = thread.draft.as_ref().map(|text| self.draft_box(text));
        let note = self.note.as_ref().map(|(text, tone)| {
            div()
                .px_5()
                .pb_1()
                .text_size(px(11.5))
                .text_color(if *tone == Tone::Wrong { colors.wrong } else { colors.muted })
                .child(SharedString::from(text.clone()))
        });
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .id("stream")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.stream)
                    .px_5()
                    .py_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .border_1()
                    .border_color(self.zone_edge(Zone::Conversation))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.nav.zone = Zone::Conversation;
                            cx.notify();
                        }),
                    )
                    .children(bubbles)
                    .children(draft),
            )
            .children(note)
            // Only where something is written (a feed's articles are read): else the conversation takes the height.
            .when(self.zones() == Zones::Four, |conversation| conversation.child(self.compose_box(cx)))
    }

    /// A message's words as blocks, read once while it is the same.
    fn body_of(&self, message: &Message) -> Rc<Body> {
        let parts = [
            message.id.as_str(),
            message.text.as_str(),
            message.format.as_deref().unwrap_or_default(),
            message.base.as_deref().unwrap_or_default(),
            message.quoted.as_deref().unwrap_or_default(),
        ];
        self.bodies.get(&parts, || {
            if let Err(word) = message.format()
                && self.bodies.first_time(word)
            {
                ::log::warn!("{}: a message's format {word:?} is not one this version knows: shown as text", self.name);
            }
            let quoted = message.quoted.as_deref().map_or_default(unifyterm_rich::Doc::text);
            Body::of(message.read().doc, quoted)
        })
    }

    /// Fetches the image at `src` in the background, unless it is had or on its way.
    fn fetch_picture(&mut self, src: String, cx: &mut Context<'_, Self>) {
        if !self.pictures.begin(&src) {
            return;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let got = crate::pictures::fetch_apart(src.clone()).await;
            let _ = this.update(cx, |this, cx| {
                this.pictures.end(&src, got);
                cx.notify();
            });
        })
        .detach();
    }

    /// With `images.plugins = "show"`: fetches the images of the conversation shown (not the
    /// one-pixel ones, which show nothing).
    fn fetch_shown_pictures(&mut self, cx: &mut Context<'_, Self>) {
        if self.settings.config.images.plugins != unifyterm_config::Fetch::Show {
            return;
        }
        let Some(thread) = &self.thread else { return };
        let wanted: Vec<String> = thread
            .messages
            .iter()
            .flat_map(|message| {
                let body = self.body_of(message);
                let open = if self.quotes_open.contains(&message.id) { Open::Yes } else { Open::No };
                body.images(open).filter(|image| !image.pixel).map(|image| image.src.clone()).collect::<Vec<_>>()
            })
            .filter(|src| matches!(self.pictures.look(src), crate::pictures::Picture::Wait))
            .collect();
        for src in wanted {
            self.fetch_picture(src, cx);
        }
    }

    /// The conversation's messages as bubbles.
    fn bubbles(&self, thread: &Thread, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let theme = &self.settings.theme;
        let picture = |src: &str| self.pictures.look(src);
        let fetch = |src: String| -> crate::inbox::body::OnClick {
            Box::new(cx.listener(move |this, _, _, cx| this.fetch_picture(src.clone(), cx)))
        };
        let media = crate::inbox::body::Media {
            mono: SharedString::from(self.settings.config.font.family.clone()),
            picture: &picture,
            fetch: &fetch,
        };
        thread
            .messages
            .iter()
            .enumerate()
            .map(|(at, message)| {
                let open = self.quotes_open.contains(&message.id);
                let body = self.body_of(message);
                let shown = &body.shown(if open { Open::Yes } else { Open::No }).text;
                let marks = look::Marks {
                    cursor: self.nav.zone == Zone::Conversation && at == self.nav.message_at,
                    selected: self
                        .nav
                        .visual
                        .filter(|visual| self.nav.mode == Mode::Visual && visual.message == at)
                        .map(|visual| visual.bytes(shown)),
                };
                let bubble = look::Bubble {
                    key: at,
                    mine: message.mine,
                    author: message.author.clone(),
                    at_ms: message.time,
                    body: Rc::clone(&body),
                    open,
                    files: message.files.iter().map(|file| (file.name.clone(), file.bytes)).collect(),
                };
                let id = message.id.clone();
                look::bubble(
                    theme,
                    self.widths,
                    &bubble,
                    &marks,
                    cx.listener(move |this, _, _, cx| {
                        if !this.quotes_open.remove(&id) {
                            this.quotes_open.insert(id.clone());
                        }
                        cx.notify();
                    }),
                    &media,
                )
            })
            .collect()
    }

    /// The draft waiting in the conversation: a dashed box.
    fn draft_box(&self, text: &str) -> gpui::Div {
        look::draft(&self.settings.theme, self.widths, None, text, None)
    }

    /// What is being written, under the conversation: for which action, the words with a caret
    /// while they are typed, Send for the mouse; with nothing written, how to begin.
    fn compose_box(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let active = self.nav.zone == Zone::Compose
            && self.nav.mode == Mode::Insert
            && self.nav.overlay.is_none()
            && !self.nav.typing_search();
        let (title, text, hint) = match &self.writing {
            Some(writing) if active => (writing.title.as_str(), writing.body.as_str(), String::new()),
            Some(writing) => (writing.title.as_str(), writing.body.as_str(), "i writes · Ctrl+Enter sends".to_owned()),
            None => {
                let keys: Vec<String> = self
                    .actions_in(Zone::Conversation)
                    .into_iter()
                    .chain(self.actions_in(Zone::Side))
                    .filter(|action| action.input == Some(Input::Compose))
                    .filter_map(|action| {
                        let keys: Vec<&str> = action.every_key().collect();
                        (!keys.is_empty()).then(|| format!("{} {}", keys.join(" "), action.title.to_lowercase()))
                    })
                    .collect();
                ("", "", keys.join(" · "))
            }
        };
        let typing = active.then_some(self.composing.as_str());
        let mut field = look::field(
            theme,
            &look::Field { label: "", chips: &[], text, hint: &hint, typing, lines: look::Lines::Many },
        );
        if active {
            field = field.child(look::input_spot(cx.entity(), self.focus.clone(), |view: &mut Self, bounds| {
                view.input_bounds = Some(bounds);
            }));
        }
        let send = self.writing.is_some().then(|| {
            look::button(
                theme,
                "plugin-send",
                if self.sending { "Sending…" } else { "Send" },
                look::Weight::Strong,
                cx.listener(|this, _, _, cx| {
                    this.ask_send();
                    cx.notify();
                }),
            )
        });
        div()
            .flex_none()
            .mx_5()
            .mb_3()
            .flex()
            .flex_col()
            .gap_1()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.writing.is_some() || this.start_answer() {
                        this.nav.zone = Zone::Compose;
                        this.nav.mode = Mode::Insert;
                    }
                    cx.notify();
                }),
            )
            .children((!title.is_empty()).then(|| {
                div().px_1().text_size(px(11.5)).text_color(colors.muted).child(SharedString::from(title.to_owned()))
            }))
            .child(field)
            .children(send.map(|send| div().flex().justify_end().child(send)))
    }

    /// On a log's lines with its volume, its keys among the first hints.
    fn volume_hint(&self, hints: &mut Vec<(SharedString, SharedString)>) {
        let on_lines = self.nav.overlay.is_none() && self.nav.mode == Mode::Normal && self.nav.zone == Zone::List;
        if on_lines && self.filling.is_none() && self.is_log() && self.current_view().is_some_and(View::log_volume) {
            hints.insert(2.min(hints.len()), ("H/L".into(), "bars".into()));
        }
    }

    /// The keys there are where the keys are now: the inbox's and the plugin's actions.
    fn hints(&self) -> Vec<(SharedString, SharedString)> {
        // A file shown whole (0.40): its own keys alone; the actions and `?` wait for the view.
        if let (None, Some(preview)) = (&self.nav.overlay, &self.preview) {
            return preview
                .keys()
                .iter()
                .map(|(key, what)| (SharedString::from(*key), SharedString::from(*what)))
                .collect();
        }
        self.view_hints()
    }

    /// The keys of where the cursor is, in the view.
    fn view_hints(&self) -> Vec<(SharedString, SharedString)> {
        let editing = self.filling.as_ref().map(|filling| filling.editing);
        let fixed: &[(&str, &str)] = match (&self.nav.overlay, self.nav.mode, self.nav.zone) {
            (None, _, _) if editing == Some(true) => {
                &[("Esc", "stop writing"), ("Tab", "next field"), ("Ctrl+Enter", "send")]
            }
            (None, _, _) if editing == Some(false) => {
                &[("j/k Tab", "field"), ("Enter", "write"), ("h/l", "choose"), ("Ctrl+Enter", "send"), ("Esc", "close")]
            }
            (Some(inbox::Overlay::Files { .. }), _, _) => {
                &[("j/k", "choose"), ("Enter", "open"), ("s", "save"), ("p", "preview"), ("Esc", "close")]
            }
            (Some(inbox::Overlay::Confirm { .. }), _, _) => &[("y", "yes"), ("any other", "no")],
            (Some(inbox::Overlay::Help), _, _) => &[("j/k", "scroll"), ("Esc", "close")],
            (Some(_), _, _) => &[("Esc", "close")],
            (None, Mode::Visual, _) => &[("h/l w/b j/k", "select"), ("y", "copy"), ("Esc", "out")],
            (None, Mode::Insert, _) if self.nav.typing_search() => &[("Enter", "done"), ("Esc", "clear")],
            (None, Mode::Insert, _) => &[("Enter", "new line"), ("Ctrl+Enter", "send (asks first)"), ("Esc", "NORMAL")],
            (None, Mode::Normal, Zone::Side) => {
                &[("h/l", "view"), ("j", "to the list"), ("[ ]", "view, anywhere"), ("f", "filter")]
            }
            (None, Mode::Normal, Zone::List) if self.is_agenda() => {
                &[("n/N", "event"), ("h/l j/k", "day, week"), ("w", "week or day"), ("t", "today")]
            }
            (None, Mode::Normal, Zone::List) if self.table_rows().is_tree() && self.chart_below().is_some() => &[
                ("j/k", "row"),
                ("o/O", "fold"),
                ("t", "tree or flat"),
                ("s/S", "sort"),
                ("Tab", "chart"),
                ("z", "rows only, or not"),
            ],
            (None, Mode::Normal, Zone::List) if self.table_rows().is_tree() => {
                &[("j/k", "row"), ("o/O", "fold"), ("t", "tree or flat"), ("s/S", "sort"), ("/", "search")]
            }
            (None, Mode::Normal, Zone::List) if self.chart_below().is_some() => {
                &[("j/k", "row"), ("s/S", "sort"), ("/", "search"), ("Tab", "chart"), ("z", "rows only, or not")]
            }
            (None, Mode::Normal, Zone::Conversation) if self.chart_below().is_some() => &[
                ("h/l H/L", "cursor"),
                ("n/N Space", "series"),
                ("-/+", "range"),
                ("t", "table"),
                ("Tab", "views"),
                ("z", "chart only, or not"),
            ],
            (None, Mode::Normal, Zone::List) if self.is_table() => &[
                ("j/k", "row"),
                ("s/S", "sort"),
                ("/", "search"),
                ("Space", "mark"),
                ("Enter", "details"),
                ("f", "filter"),
            ],
            (None, Mode::Normal, Zone::List) if self.is_sources() => &[
                ("j/k", "entry"),
                ("a", "add"),
                ("e", "change"),
                ("x", "remove"),
                ("y/n", "proposal"),
                ("/", "search"),
            ],
            (None, Mode::Normal, Zone::List) if self.is_chart() => &[
                ("h/l H/L", "cursor"),
                ("n/N Space", "series"),
                ("-/+", "range"),
                ("G", "newest"),
                ("t", "table"),
                ("/", "series by name"),
            ],
            (None, Mode::Normal, Zone::List) if self.is_timeline() => {
                &[("j/k", "row"), ("o O", "fold"), ("h/l H/L Esc", "time"), ("/", "rows by name")]
            }
            (None, Mode::Normal, Zone::List) if self.is_log() => &[
                ("Space", "stop or follow"),
                ("G", "newest"),
                ("/ n N", "search"),
                ("&", "only those"),
                ("v", "level"),
                ("t w", "times, wrap"),
            ],
            (None, Mode::Normal, Zone::List) => &[("j/k", "move"), ("Enter", "open"), ("/", "search"), ("f", "filter")],
            (None, Mode::Normal, Zone::Conversation) => {
                &[("j/k", "message"), ("v", "select"), ("y", "copy"), ("t", "files")]
            }
            (None, Mode::Normal, Zone::Compose) => &[("i", "write")],
        };
        let mut hints: Vec<(SharedString, SharedString)> =
            fixed.iter().map(|(key, what)| (SharedString::from(*key), SharedString::from(*what))).collect();
        self.volume_hint(&mut hints);
        if self.nav.overlay.is_none() && self.nav.mode == Mode::Normal && self.filling.is_none() {
            // Not an action whose key UnifyTerm takes here: pressed, it does UnifyTerm's (`?` says so).
            for (key, title) in keys_given(&self.actions_in(self.nav.zone), &self.taken_here()) {
                hints.push((key.into(), title.to_lowercase().into()));
            }
            hints.push(("?".into(), "keys".into()));
        }
        hints
    }

    /// All the keys, as `?` shows them: the inbox's, then the plugin's actions.
    fn help(&self) -> Vec<look::Group> {
        let group = |title: &str, keys: &[(&str, &str)]| -> look::Group {
            (
                title.to_owned().into(),
                keys.iter().map(|(key, what)| ((*key).to_owned().into(), (*what).to_owned().into())).collect(),
            )
        };
        // The zones by number: no 4 where nothing is written.
        let mut everywhere = EVERYWHERE_HELP.to_vec();
        if self.zones() == Zones::Three {
            everywhere[0] = ("1 2 3, Tab, h l", "zones");
        }
        let mut groups = vec![group("Everywhere (NORMAL)", &everywhere), group("[1] Views", &VIEWS_HELP)];
        // A chart under a table has the chart's keys, though no view is a chart.
        let below = self.views().iter().any(|view| view.chart_below().is_some());
        for (kind, title, keys) in KIND_HELP {
            if self.views().iter().any(|view| view.kind == kind) || (below && kind == ViewKind::Chart) {
                groups.push(group(title, keys));
            }
        }
        if self.views().iter().any(View::log_volume) {
            groups.push(group(
                "[2] A log with its volume",
                &[("H, L", "the bar before, after: its first line (stopping)"), ("G", "following again, no bar")],
            ));
        }
        if self.views().iter().any(View::tree) {
            groups.push(group(
                "[2] A table as a tree",
                &[
                    ("o", "fold or open the row (on a row with none under it: the row above)"),
                    ("O", "fold every row, or open every row"),
                    ("t", "a tree, or the rows flat"),
                ],
            ));
        }
        if below {
            groups.push(group(
                "[2] [3] A table with a chart",
                &[("Tab", "the rows, the chart, the views"), ("z", "the part you are in fills the view, or no longer")],
            ));
        }
        groups.extend([
            group("[2] List", &[("Enter", "open")]),
            group(
                "[3] Conversation",
                &[
                    ("j k", "message by message"),
                    ("o", "quoted part"),
                    ("y", "copy"),
                    ("v V", "select"),
                    ("t", "files"),
                ],
            ),
            group("Files", &[("j k", "choose"), ("Enter", "open"), ("s", "save to Downloads"), ("p", "preview")]),
        ]);
        if self.zones() == Zones::Four {
            groups.push(group(
                "[4] Writing (INSERT)",
                &[
                    ("i, Enter", "write"),
                    (">", "quote into it"),
                    ("c", "something new"),
                    ("Ctrl+Enter", "send (asks first)"),
                    ("Esc", "NORMAL, the words kept"),
                ],
            ));
        }
        groups.extend(self.plugin_keys());
        groups
    }

    /// The plugin's keys, as `?` shows them: what each runs, whether it asks first, and the first
    /// view where a key of UnifyTerm's comes before it.
    fn plugin_keys(&self) -> Option<look::Group> {
        let actions: Vec<(SharedString, SharedString)> = plugin_key_lines(self.manifest.as_ref()?)
            .into_iter()
            .map(|(key, said)| (key.into(), said.into()))
            .collect();
        (!actions.is_empty()).then(|| ("The plugin's".into(), actions))
    }

    fn overlay_card(&self) -> Option<gpui::AnyElement> {
        let overlay = self.nav.overlay.as_ref()?;
        let files: Vec<(String, u64)> = self
            .current_message()
            .map_or_default(|message| message.files.iter().map(|file| (file.name.clone(), file.bytes)).collect());
        let help = self.help();
        let shown = match overlay {
            inbox::Overlay::Help => look::Card::Help(&help),
            inbox::Overlay::Confirm { text, .. } => look::Card::Confirm(text),
            inbox::Overlay::Files { cursor } => look::Card::Files {
                files: &files,
                cursor: *cursor,
                said: "Enter opens with the system's program · s saves to Downloads · p shows it here.",
            },
            inbox::Overlay::Preview { name, path, size, .. } => look::Card::Preview { name, path, size: *size },
        };
        Some(look::card(&self.settings.theme, self.widths.window, &shown, &self.overlay_scroll))
    }

    fn foot_line(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let place = match &self.nav.overlay {
            Some(inbox::Overlay::Help) => "all keys".to_owned(),
            Some(inbox::Overlay::Files { .. }) => "files".to_owned(),
            Some(inbox::Overlay::Preview { name, .. }) => name.clone(),
            Some(inbox::Overlay::Confirm { .. }) => "confirm".to_owned(),
            None if self.filling.is_some() => {
                let label = self
                    .filling
                    .as_ref()
                    .and_then(|filling| filling.form.fields.get(filling.at))
                    .map(|field| field.label.clone());
                format!("[form] {}", label.unwrap_or_default())
            }
            None if self.nav.typing_search() => "search".to_owned(),
            None if self.preview.is_some() => "Preview".to_owned(),
            None => {
                let name = match self.nav.zone {
                    Zone::Side => "Views",
                    Zone::List if self.is_agenda() => "Calendar",
                    Zone::List if self.is_table() => "Table",
                    Zone::List if self.is_log() => "Log",
                    Zone::List if self.is_chart() => "Chart",
                    Zone::List if self.is_timeline() => "Timeline",
                    Zone::List => "List",
                    Zone::Conversation if self.chart_below().is_some() => "Chart",
                    Zone::Conversation => "Conversation",
                    Zone::Compose => "Writing",
                };
                format!("[{}] {name}", self.nav.zone.number())
            }
        };
        let typing = self.nav.typing_search();
        let search = look::search_field(
            &self.colors(),
            self.nav.searching.as_deref(),
            typing.then_some(self.composing.as_str()),
        )
        .map(|field| {
            if !typing {
                return field;
            }
            field.child(look::input_spot(cx.entity(), self.focus.clone(), |view: &mut Self, bounds| {
                view.input_bounds = Some(bounds);
            }))
        });
        look::foot_line(&self.settings.theme, self.nav.mode, place, search, &self.hints())
    }
}

impl gpui::EntityInputHandler for PluginView {
    fn text_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        _: &mut Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<gpui::UTF16Selection> {
        None
    }

    /// What an input method is still composing, as it counts: the system asks while it composes.
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<std::ops::Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    /// The input method gave up what it was composing (another field, another window): it shows no more.
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.composing.clear();
        cx.notify();
    }

    /// Typed text goes into the search while it is typed.
    fn replace_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(filling) = self.filling.as_mut().filter(|filling| filling.editing) {
            let asked = filling.typed(text);
            self.form_asked(asked, cx);
        } else if self.nav.typing_search() {
            self.nav.searching.get_or_insert_default().push_str(text);
            if self.is_log() {
                self.sync_log();
            } else if !self.is_chart() && !self.is_timeline() {
                self.read_list(cx);
            }
        } else if self.nav.mode == Mode::Insert
            && let Some(writing) = &mut self.writing
        {
            writing.body.push_str(text);
        }
        self.composing.clear();
        cx.notify();
    }

    /// What an input method is still composing shows where it goes.
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        text.clone_into(&mut self.composing);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.input_bounds
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<gpui::Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<usize> {
        None
    }
}

impl Render for PluginView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.widths = Widths::of((f32::from(window.viewport_size().width) - self.beside).max(0.));
        self.scale = window.scale_factor();
        self.room_height = f32::from(window.viewport_size().height);
        // A video's frames no longer shown: out of the window's memory of pictures, else it grows
        // by a frame each frame.
        if let Some(preview::Preview { shown: preview::Shown::Video(playing), .. }) = &mut self.preview {
            self.frames_gone.append(&mut playing.retired);
        }
        for frame in self.frames_gone.drain(..) {
            let _ = window.drop_image(frame);
        }
        // The details made wider or narrower (the window, `<` `>`, the line dragged): their file
        // drawn again as wide, when it is a page that is drawn to a width; a preview's page too.
        self.fit_details_file(cx);
        self.fit_preview_page(cx);
        self.fetch_shown_pictures(cx);
        // The question before a tab: when it is first drawn (its `y` waits from then).
        let asks_tab = matches!(&self.nav.overlay, Some(inbox::Overlay::Confirm { then: Pending::Tab(_), .. }));
        if !asks_tab {
            self.tab_drawn_at = None;
        } else if self.tab_drawn_at.is_none() {
            self.tab_drawn_at = Some(std::time::Instant::now());
        }
        if self.is_agenda() {
            let chosen = (self.agenda.day, self.agenda.at);
            match self.agenda_span() {
                agenda::Span::Day => self.day_follow.choose(chosen),
                agenda::Span::Week => self.week_follow.choose(chosen),
            }
        }
        // A form opened anew starts at its top: what was scrolled in the one before goes with it.
        match &self.filling {
            Some(filling) => self.form_follow.choose(filling.at),
            None => self.form_follow.forget(),
        }
        let theme = &self.settings.theme;
        let colors = self.colors();
        let body = if self.preview.is_some() {
            self.preview_body(cx)
        } else if self.is_agenda() {
            self.agenda_body(cx)
        } else if self.is_table() || self.is_sources() {
            self.table_body(cx)
        } else if self.is_log() {
            self.log_body(cx)
        } else if self.is_chart() {
            self.chart_body(cx)
        } else if self.is_timeline() {
            self.timeline_body(cx)
        } else {
            div().flex_1().min_w_0().min_h_0().flex().child(self.list(cx)).child(self.conversation(cx))
        };
        let overlay = self.overlay_card();
        let filling = self.filling.as_ref().map(|filling| {
            let spot = filling.editing.then(|| {
                look::input_spot(cx.entity(), self.focus.clone(), |view: &mut Self, bounds| {
                    view.input_bounds = Some(bounds);
                })
                .into_any_element()
            });
            let accent = self
                .manifest
                .as_ref()
                .and_then(|manifest| crate::accent_of(manifest.accent, theme))
                .unwrap_or(colors.ink);
            form::card(
                theme,
                self.widths.window,
                filling,
                (&self.mark, accent),
                spot,
                &self.composing,
                &self.form_follow,
            )
        });
        div()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(self.settings.backdrop == Backdrop::Color, |view| {
                view.bg(seen_through(theme.background, theme.opacity))
            })
            .text_color(colors.ink)
            // All its text in the settings' font, with its fallbacks: what the plugin shows (a Nerd
            // Font icon) is drawn as in the terminal, not in GPUI's own font for windows.
            .font(crate::terminal::font_of(&self.settings.config.font, FontWeight::NORMAL, gpui::FontStyle::Normal))
            .on_key_down(cx.listener(Self::key_down))
            .children(stats::line(
                theme,
                self.stats_shown(),
                unifyterm_history::now_ms(),
                self.rules(),
                &self.stats.trends,
            ))
            .child(body)
            .child(self.foot_line(cx))
            .children(filling)
            .children(overlay)
    }
}

/// The views listed at the side, as places among iews: those opened directly, and the one shown
/// (shown) when it is opened only from a row.
fn listed_at(views: &[View], shown: usize) -> Vec<usize> {
    views.iter().enumerate().filter(|(at, view)| view.listed() || *at == shown).map(|(at, _)| at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_follows_the_row_is_asked_for_of_another_row_or_when_nothing_shows_and_again_always() {
        // The cursor moved: of another row, or nothing yet, only (as before).
        assert!(!RowRead::OfAnother.asks(Some("a"), "a"), "the same row's: not again");
        assert!(RowRead::OfAnother.asks(Some("a"), "b"));
        assert!(RowRead::OfAnother.asks(None, "a"), "nothing shows: asked");
        // The rows read again: the same row's again too (it may have changed).
        assert!(RowRead::Again.asks(Some("a"), "a"));
        assert!(RowRead::Again.asks(Some("a"), "b"));
    }

    #[test]
    fn a_line_out_of_sight_is_scrolled_to_the_least_up_or_down_and_one_in_sight_not_at_all() {
        let strategy_after = |top_line: f32, at: usize| {
            let scroll = UniformListScrollHandle::new();
            scroll.0.borrow().base_handle.set_offset(gpui::point(px(0.), px(-32. * top_line)));
            reveal(&scroll, at, 32.);
            let asked = scroll.0.borrow().deferred_scroll_to_item.expect("a scroll asked for");
            (asked.item_index, asked.strategy, asked.scroll_strict)
        };
        // The list shows from line 10: a line above goes to the top, one below to the bottom.
        assert_eq!(strategy_after(10., 3), (3, ScrollStrategy::Top, false));
        assert_eq!(strategy_after(10., 40), (40, ScrollStrategy::Bottom, false));
        // At the top, or in sight: not strict, so GPUI scrolls only when it does not show.
        assert_eq!(strategy_after(10., 10), (10, ScrollStrategy::Bottom, false));
        assert_eq!(strategy_after(0., 0), (0, ScrollStrategy::Bottom, false));
    }

    #[test]
    fn a_read_takes_only_its_own_kind_of_answer_and_says_why_not() {
        let spans = || Ok(Answer::Spans(unifyterm_plugin::types::SpansList::default()));
        assert!(matches!(answer_of(Read::Spans, spans()), Ok(Answer::Spans(_))));
        assert_eq!(answer_of(Read::Rows, spans()).err().as_deref(), Some("the plugin answered something else"));
        assert_eq!(answer_of(Read::Spans, Err("no answer came".into())).err().as_deref(), Some("no answer came"));
        // The line of numbers says whose its failure is: it is read beside the view's own list.
        let stats = Ok(Answer::Stats(unifyterm_plugin::types::StatsList::default()));
        assert!(matches!(answer_of(Read::Stats, stats), Ok(Answer::Stats(_))));
        assert_eq!(answer_of(Read::Stats, Err("down".into())).err().as_deref(), Some("stats: down"));
        assert_eq!(answer_of(Read::Stats, spans()).err().as_deref(), Some("stats: the plugin answered something else"));
    }

    #[test]
    fn a_read_gone_well_takes_back_its_own_failure_and_nothing_else() {
        let wrong = |text: &str| Some((text.to_owned(), Tone::Wrong));
        let failed = |read: Read, text: &str| Some((read, text.to_owned()));
        // The timeline refused while the plugin was reading, then read: the note goes.
        let reading = "Reading this pull request's Actions…";
        assert_eq!(note_after_read(wrong(reading), failed(Read::Spans, reading), Read::Spans), (None, None));
        // Another read going well: the failure stays, and is still remembered.
        assert_eq!(
            note_after_read(wrong("rows: down"), failed(Read::Rows, "rows: down"), Read::Stats),
            (wrong("rows: down"), failed(Read::Rows, "rows: down"))
        );
        // An action said something since: kept; the failure, gone well, is forgotten.
        let restarted = Some(("restarted 3".to_owned(), Tone::Fine));
        assert_eq!(
            note_after_read(restarted.clone(), failed(Read::Rows, "down"), Read::Rows),
            (restarted.clone(), None)
        );
        // Nothing failed: whatever the note says stays.
        assert_eq!(note_after_read(restarted.clone(), None, Read::Rows), (restarted, None));
        assert_eq!(note_after_read(None, None, Read::Rows), (None, None));
    }

    #[test]
    fn a_view_of_one_item_is_listed_only_while_it_shows() {
        let views: Vec<View> = serde_json::from_value(serde_json::json!([
            {"id": "containers", "kind": "log", "title": "Containers"},
            {"id": "log", "kind": "log", "title": "Log", "opened": "from-item"},
            {"id": "cpu", "kind": "log", "title": "CPU"}
        ]))
        .expect("views");
        assert_eq!(listed_at(&views, 0), [0, 2], "the log not shown: not listed");
        assert_eq!(listed_at(&views, 1), [0, 1, 2], "shown: listed, in its place");
        assert_eq!(listed_at(&views, 9), [0, 2], "no view shown there: those opened directly");
        assert_eq!(listed_at(&[], 0), Vec::<usize>::new());
    }

    fn manifest() -> Manifest {
        serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "fake", "title": "Fake", "version": "0", "icon": "F",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats"}, {"id": "mentions", "kind": "inbox", "title": "@"}],
            "actions": [
                {"id": "refresh", "title": "Refresh", "key": "R", "on": "view"},
                {"id": "read", "title": "Mark read", "key": "U", "on": "item"},
                {"id": "reply", "title": "Reply", "key": "r", "on": "thread", "sends": true, "confirm": "Send?", "input": "compose"},
                {"id": "pin", "title": "Pin", "key": "p", "on": "message", "views": ["chats"]}
            ]
        }))
        .expect("a manifest")
    }

    fn ids(actions: &[&Action]) -> Vec<String> {
        actions.iter().map(|action| action.id.clone()).collect()
    }

    #[test]
    fn each_zone_has_the_actions_of_what_is_there_and_of_the_view_shown() {
        let manifest = manifest();
        assert_eq!(ids(&actions_for(Some(&manifest), "chats", Zone::Side)), ["refresh"]);
        assert_eq!(ids(&actions_for(Some(&manifest), "chats", Zone::List)), ["read"]);
        assert_eq!(ids(&actions_for(Some(&manifest), "chats", Zone::Conversation)), ["reply", "pin"]);
        assert_eq!(
            ids(&actions_for(Some(&manifest), "mentions", Zone::Conversation)),
            ["reply"],
            "pin is for chats only"
        );
        assert_eq!(actions_for(Some(&manifest), "chats", Zone::Compose), Vec::<&Action>::new());
        assert!(actions_for(None, "chats", Zone::List).is_empty(), "no manifest yet: no actions");
    }

    #[test]
    fn an_action_is_run_on_what_it_is_of() {
        let manifest = manifest();
        let of = |id: &str| manifest.actions.iter().find(|action| action.id == id).expect("an action");
        let refresh = action_params(of("refresh"), "chats", Some("c1"), Some("m2"));
        assert_eq!((refresh.item, refresh.message), (None, None), "of the view: no item, no message");
        let read = action_params(of("read"), "chats", Some("c1"), Some("m2"));
        assert_eq!((read.item.as_deref(), read.message), (Some("c1"), None), "of an item: the item");
        let pin = action_params(of("pin"), "chats", Some("c1"), Some("m2"));
        assert_eq!((pin.item.as_deref(), pin.message.as_deref()), (Some("c1"), Some("m2")), "of a message: both");
        assert_eq!((pin.action.as_str(), pin.view.as_str(), pin.compose), ("pin", "chats", None));
    }

    fn writing(item: Option<&str>, body: &str) -> Writing {
        let to = ActionRunParams {
            action: "reply".into(),
            view: "chats".into(),
            item: item.map(str::to_owned),
            ..ActionRunParams::default()
        };
        Writing { to, title: "Reply".into(), ask: "Send?".into(), body: body.into() }
    }

    #[test]
    fn an_answer_stays_with_its_item_and_something_new_with_any() {
        let answer = writing(Some("c1"), "Thursday works");
        assert!(answer.stays_with(Some("c1")));
        assert!(!answer.stays_with(Some("c2")), "another conversation chosen: the answer goes");
        assert!(!answer.stays_with(None), "none chosen (another view): the answer goes");
        let new = writing(None, "Hello all");
        assert!(new.stays_with(Some("c2")) && new.stays_with(None), "something new belongs to no item");
    }

    #[test]
    fn what_was_sent_is_let_go_only_while_it_is_still_what_is_written() {
        let answer = writing(Some("c1"), "Thursday works");
        let sent = |item: &str, body: &str| ActionRunParams {
            compose: Some(Compose { body: body.into(), ..Compose::default() }),
            ..writing(Some(item), "").to
        };
        assert!(answer.is(&sent("c1", "Thursday works")));
        assert!(!answer.is(&sent("c1", "Thursday")), "more written since it was sent");
        assert!(!answer.is(&sent("c2", "Thursday works")), "written for another item");
        assert!(!answer.is(&ActionRunParams { compose: None, ..answer.to.clone() }), "nothing written was sent");
    }

    #[test]
    fn a_quote_goes_at_the_head_of_what_is_written_line_by_line() {
        assert_eq!(
            quoted_into("Can it be Thursday?\nThe tests are green.", "Yes."),
            "> Can it be Thursday?\n> The tests are green.\n\nYes."
        );
        assert_eq!(quoted_into("one", ""), "> one\n\n", "nothing written yet");
    }

    #[test]
    fn what_is_asked_before_sending_is_the_plugin_s_own_words() {
        let manifest = manifest();
        let action = |id: &str| manifest.actions.iter().find(|action| action.id == id).expect("in the manifest");
        assert_eq!(send_question(action("reply")), "Send?");
        assert_eq!(send_question(action("read")), "Mark read?", "no words of its own: its title asked");
    }

    #[test]
    fn an_action_that_sends_or_gives_its_own_question_asks_first_and_the_rest_do_not() {
        let action = |sends: bool, confirm: Option<&str>| Action {
            id: "a".into(),
            title: "Restart".into(),
            key: Some("r".into()),
            keys: vec![],
            on: Scope::Item,
            views: vec![],
            sends,
            confirm: confirm.map(str::to_owned),
            input: None,
            many: false,
        };
        assert_eq!(asked_first(&action(true, Some("Send it?"))).as_deref(), Some("Send it?"), "as before");
        assert_eq!(asked_first(&action(false, Some("Restart these?"))).as_deref(), Some("Restart these?"), "now too");
        assert_eq!(asked_first(&action(false, None)), None, "neither: it runs at once, as before");
        let many = action(false, Some("Restart these?"));
        assert_eq!(
            many_question(&many, &["api-1".into(), "worker".into()]),
            "Restart these? (2 rows: api-1, worker)",
            "each row named"
        );
    }

    #[test]
    fn a_command_is_shown_as_it_would_be_typed() {
        let words =
            |command: &[&str]| command_words(&command.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
        assert_eq!(words(&["kubectl", "exec", "-it", "api", "--", "sh"]), "kubectl exec -it api -- sh");
        assert_eq!(
            words(&[r"C:\Program Files\x.exe", "a b", "", r#"say "hi""#]),
            r#""C:\Program Files\x.exe" "a b" "" "say \"hi\"""#
        );
        assert_eq!(
            words(&["sh", "-c", "ls\n\nrm -rf ~"]),
            r#"sh -c "ls\u{a}\u{a}rm -rf ~""#,
            "a line break written out"
        );
        assert_eq!(words(&["echo", "\u{202e}txt.exe"]), r"echo \u{202e}txt.exe", "a direction mark written out");
    }

    #[test]
    fn the_keys_said_are_those_that_run_the_plugin_s_actions_there() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "fake", "title": "Fake", "version": "0",
            "views": [{"id": "calendar", "kind": "agenda", "title": "Calendar"}],
            "actions": [
                {"id": "sign_in", "title": "Sign in", "key": "L", "on": "view"},
                {"id": "accept", "title": "Accept", "key": "a", "on": "item"},
                {"id": "quiet", "title": "Quiet", "on": "item"},
            ],
        }))
        .expect("a manifest");
        let actions = actions_pressed(Some(&manifest), "calendar", Zone::List);
        let taken = unifyterm_plugin::keys::taken_at_of(&manifest.views[0], unifyterm_plugin::keys::Part::Rows);
        let said: Vec<String> = keys_given(&actions, &taken).into_iter().map(|(key, _)| key).collect();
        assert_eq!(said, ["a"], "L moves the week on the events: not said; an action with no key: none");
        assert_eq!(keys_given(&actions, &[]).len(), 2, "nothing taken: each with a key");
    }

    #[test]
    fn an_action_s_key_is_one_character_as_written() {
        assert!(key_is("L", 'L') && key_is(" ", ' '));
        assert!(!key_is("l", 'L') && !key_is("LL", 'L') && !key_is("", 'L'), "one character, case kept");
    }

    /// A character key as GPUI gives it: space by its name, a letter by itself, small.
    fn typed(c: char) -> Key {
        let name = if c == ' ' { "space".to_owned() } else { c.to_lowercase().collect() };
        Key { name, typed: Some(c), ctrl: false, shift: c.is_uppercase() }
    }

    /// Whether the inbox's keys hand `key` to the plugin in `zone` (the list of views, an inbox's
    /// list, the conversation): there an action on it runs.
    fn handed_over(zone: Zone, key: &Key) -> bool {
        let listed = ["a".to_owned(), "b".to_owned()];
        let facts = Facts {
            side: Side { count: 2, first: 0, shown: 0, shape: Shape::Row },
            listed: &listed,
            chosen: Some(&listed[0]),
            messages: &["one\ntwo"],
            files: 1,
            zones: Zones::Four,
        };
        let mut nav: inbox::Nav<()> = inbox::Nav { zone, ..inbox::Nav::default() };
        matches!(inbox::take(&mut nav, key, &facts), Outcome::Do(Step::Source(..)))
    }

    #[test]
    fn a_view_s_action_is_pressed_in_every_zone_after_the_zone_s_own() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "gh", "title": "GH", "version": "0",
            "views": [{"id": "inbox", "kind": "inbox", "title": "Inbox"}],
            "actions": [
                {"id": "refresh", "title": "Refresh", "key": "R", "on": "view"},
                {"id": "add", "title": "Add", "key": "a", "on": "view"},
                {"id": "approve", "title": "Approve", "key": "a", "on": "thread", "confirm": "Approve?"},
                {"id": "star", "title": "Star", "key": "s", "on": "item"},
            ],
        }))
        .expect("a manifest");
        let first = |zone, key: &str| {
            actions_pressed(Some(&manifest), "inbox", zone)
                .into_iter()
                .find(|action| action.key.as_deref() == Some(key))
                .map(|action| action.id.as_str())
        };
        assert_eq!(first(Zone::Side, "R"), Some("refresh"));
        assert_eq!(first(Zone::List, "R"), Some("refresh"), "the view's, on the list too");
        assert_eq!(first(Zone::Conversation, "R"), Some("refresh"), "and in the conversation");
        assert_eq!(first(Zone::Conversation, "a"), Some("approve"), "the conversation's own first");
        assert_eq!(first(Zone::List, "a"), Some("add"), "on the list, the view's");
        assert_eq!(first(Zone::List, "s"), Some("star"));
        assert_eq!(first(Zone::Side, "s"), None, "an item's not in the list of views");
        assert!(actions_pressed(Some(&manifest), "inbox", Zone::Compose).is_empty(), "nothing while writing");
    }
    #[test]
    fn only_a_view_that_takes_something_written_has_a_fourth_zone() {
        let manifest = |actions: serde_json::Value| -> Manifest {
            serde_json::from_value(serde_json::json!({
                "protocol": 1, "name": "p", "title": "P", "version": "0",
                "views": [{"id": "chats", "kind": "inbox", "title": "Chats"}, {"id": "feed", "kind": "inbox", "title": "Feed"}],
                "actions": actions,
            }))
            .expect("a manifest")
        };
        let chats = manifest(serde_json::json!([
            {"id": "reply", "title": "Reply", "key": "r", "on": "thread", "input": "compose", "views": ["chats"]},
            {"id": "star", "title": "Star", "key": "s", "on": "item"},
        ]));
        assert_eq!(zones_of(Some(&chats), "chats"), Zones::Four, "an answer is written");
        assert_eq!(zones_of(Some(&chats), "feed"), Zones::Three, "the answer is the other view's");
        let new =
            manifest(serde_json::json!([{"id": "new", "title": "New", "key": "n", "on": "view", "input": "compose"}]));
        assert_eq!(zones_of(Some(&new), "feed"), Zones::Four, "something new, on every view");
        assert_eq!(
            zones_of(Some(&manifest(serde_json::json!([]))), "feed"),
            Zones::Three,
            "a feed's articles are read"
        );
        assert_eq!(zones_of(None, "feed"), Zones::Three, "nothing said yet");
        // A view that names its components: writing where it names a composer, whatever its actions.
        let named: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "p", "title": "P", "version": "0",
            "views": [{"id": "read", "title": "Read", "components": [{"type": "list"}, {"type": "detail"}]},
                      {"id": "write", "title": "Write", "components": [{"type": "list"}, {"type": "detail"}, {"type": "composer"}]}],
            "actions": [{"id": "new", "title": "New", "key": "n", "on": "view", "input": "compose"}],
        }))
        .expect("a manifest");
        assert_eq!(zones_of(Some(&named), "read"), Zones::Three, "no composer named, though an action writes");
        assert_eq!(zones_of(Some(&named), "write"), Zones::Four);
    }
    #[test]
    fn as_the_plugin_s_views_change_the_one_shown_stays_with_its_filter() {
        let views = |json: serde_json::Value| -> Vec<View> { serde_json::from_value(json).expect("views") };
        let before = views(serde_json::json!([
            {"id": "all", "kind": "agenda", "title": "All", "filters": ["All", "Work"]},
            {"id": "out", "kind": "log", "title": "Out"},
        ]));
        // A calendar added: its filter is new, the one chosen moves along.
        let after = views(serde_json::json!([
            {"id": "new", "kind": "inbox", "title": "New"},
            {"id": "all", "kind": "agenda", "title": "All", "filters": ["All", "Home", "Work"]},
            {"id": "out", "kind": "log", "title": "Out"},
        ]));
        assert_eq!(stay_at(&before, &after, 0, 1), Some((1, Some(2))), "by id, by name");
        assert_eq!(stay_at(&before, &after, 1, 0), Some((2, Some(0))), "no filters before or after");
        // The filter chosen removed: the view stays, the filter is said gone.
        let fewer = views(serde_json::json!([{"id": "all", "kind": "agenda", "title": "All", "filters": ["All"]}]));
        assert_eq!(stay_at(&before, &fewer, 0, 1), Some((0, None)));
        assert_eq!(stay_at(&before, &fewer, 1, 0), None, "the view gone");
        // Filters where it had none: begun at the first, as a filter changed.
        let filtered = views(serde_json::json!([{"id": "out", "kind": "log", "title": "Out", "filters": ["Errors"]}]));
        assert_eq!(stay_at(&before, &filtered, 1, 0), Some((0, None)));
        // The same id of another kind is another view.
        let other = views(
            serde_json::json!([{"id": "out", "kind": "table", "title": "Out", "columns": [{"id": "a", "title": "A"}]}]),
        );
        assert_eq!(stay_at(&before, &other, 1, 0), None);
        assert_eq!(stay_at(&before, &after, 7, 0), None, "a place that was not there");
    }

    #[test]
    fn the_help_says_where_unifyterm_takes_a_plugin_s_key_first() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "procs", "title": "Procs", "version": "0.1.0",
            "views": [{"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}]}],
            "actions": [
                {"id": "end", "title": "End", "key": "k", "on": "item", "confirm": "End it?"},
                {"id": "kill", "title": "Force end", "key": "X", "on": "item"},
                {"id": "none", "title": "No key", "on": "item"},
            ],
        }))
        .expect("a manifest");
        assert_eq!(
            plugin_key_lines(&manifest),
            [
                ("k".to_owned(), "End (asks first) (not in Processes: UnifyTerm's move up there)".to_owned()),
                ("X".to_owned(), "Force end".to_owned()),
            ]
        );
    }

    /// Every character key, through the keys as they are taken, against the plugin crate's list:
    /// a key UnifyTerm takes first is listed, a key it hands to the plugin is not.
    #[test]
    fn the_keys_taken_before_a_plugin_s_are_the_plugin_crate_s_list() {
        use unifyterm_plugin::keys::Part;
        let with_chart: View = serde_json::from_value(serde_json::json!({
            "id": "procs", "title": "Processes", "kind": "table", "columns": [{"id": "a", "title": "A"}],
            "components": [{"type": "table"}, {"type": "chart"}],
            "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}
        }))
        .expect("a view");
        assert!(with_chart.chart_below().is_some());
        let with_volume: View = serde_json::from_value(serde_json::json!({
            "id": "out", "title": "Out", "kind": "log", "components": [{"type": "log", "volume": true}]
        }))
        .expect("a view");
        assert!(with_volume.log_volume());
        let tree = |components: serde_json::Value| -> View {
            let view: View = serde_json::from_value(serde_json::json!({
                "id": "procs", "title": "Processes", "kind": "table", "columns": [{"id": "a", "title": "A"}],
                "components": components,
                "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}
            }))
            .expect("a view");
            assert!(view.tree());
            view
        };
        let trees = [
            (tree(serde_json::json!([{"type": "table", "tree": true}])), false),
            (tree(serde_json::json!([{"type": "table", "tree": true}, {"type": "chart"}])), true),
        ];
        for c in ' '..='~' {
            let key = typed(c);
            // A table drawn as a tree: its folding keys too, in `table_key` before the rest.
            for (view, below) in &trees {
                let rest =
                    if *below { below_hand_over(ViewKind::Table, &key) } else { rows_hand_over(ViewKind::Table, &key) };
                let takes = table::folding_of(&key).is_some() || !rest;
                let listed = unifyterm_plugin::keys::taken_at_of(view, Part::Rows).iter().any(|taken| taken.key == c);
                assert_eq!(listed, takes, "{c:?} in a tree (with a chart: {below}), on the rows");
            }
        }
        for c in ' '..='~' {
            let key = typed(c);
            let cases = [
                (ViewKind::Table, Part::Rows, !rows_hand_over(ViewKind::Table, &key)),
                (ViewKind::Log, Part::Rows, !rows_hand_over(ViewKind::Log, &key)),
                (ViewKind::Chart, Part::Rows, !rows_hand_over(ViewKind::Chart, &key)),
                (ViewKind::Timeline, Part::Rows, !rows_hand_over(ViewKind::Timeline, &key)),
                (ViewKind::Agenda, Part::Rows, !rows_hand_over(ViewKind::Agenda, &key)),
                (ViewKind::Inbox, Part::Rows, !handed_over(Zone::List, &key)),
                (ViewKind::Inbox, Part::Conversation, !handed_over(Zone::Conversation, &key)),
                (ViewKind::Inbox, Part::Views, !handed_over(Zone::Side, &key)),
                (ViewKind::Table, Part::Views, !handed_over(Zone::Side, &key)),
                (ViewKind::Agenda, Part::Views, !handed_over(Zone::Side, &key)),
                (ViewKind::Sources, Part::Sources, !rows_hand_over(ViewKind::Sources, &key)),
                (ViewKind::Sources, Part::Views, !handed_over(Zone::Side, &key)),
            ];
            for (kind, part, takes) in cases {
                let listed = unifyterm_plugin::keys::taken_at(kind, part).iter().any(|taken| taken.key == c);
                assert_eq!(listed, takes, "{c:?} in a {kind:?} view, in {}", part.words());
            }
            // A log with its volume: its lines' keys, and H L.
            let listed =
                unifyterm_plugin::keys::taken_at_of(&with_volume, Part::Rows).iter().any(|taken| taken.key == c);
            let takes = log::bar_of(&key).is_some() || !rows_hand_over(ViewKind::Log, &key);
            assert_eq!(listed, takes, "{c:?} in a log with its volume, on the lines"); // A table with a chart under it: the rows and the chart as a table's and a chart's, with z.
            for (part, takes) in [
                (Part::Rows, !below_hand_over(ViewKind::Table, &key)),
                (Part::Chart, !below_hand_over(ViewKind::Chart, &key)),
                (Part::Views, !handed_over(Zone::Side, &key)),
            ] {
                let listed = unifyterm_plugin::keys::taken_at_of(&with_chart, part).iter().any(|taken| taken.key == c);
                assert_eq!(listed, takes, "{c:?} in a table with a chart, in {}", part.words());
            }
        }
    }

    #[test]
    fn a_log_line_is_drawn_in_pieces_none_over_another_its_colors_and_its_hits() {
        let theme = crate::theme::Theme::default();
        let mut log = log::Log::default();
        log.push(vec![unifyterm_plugin::types::LogLine {
            text: "\u{1b}[32mGET\u{1b}[0m /cart 200 cart".into(),
            ..Default::default()
        }]);
        let line = &log.lines[0];
        let hit = gpui::red();
        let runs = log_runs(line, "CART", &theme, hit);
        let ranges: Vec<std::ops::Range<usize>> = runs.iter().map(|(range, _)| range.clone()).collect();
        assert_eq!(ranges, [0..3, 5..9, 14..18], "GET in its color; each cart, case aside, marked");
        assert!(runs[0].1.color.is_some() && runs[0].1.background_color.is_none());
        assert!(runs[1].1.color.is_none() && runs[1].1.background_color == Some(hit));
        assert!(ranges.windows(2).all(|pair| pair[0].end <= pair[1].start), "none over another");
        assert!(log_runs(line, "", &theme, hit).len() == 1, "no search: the color alone");
    }

    #[test]
    fn an_answer_begins_with_the_draft_and_a_changed_open_conversation_is_read_again() {
        let mut empty = writing(Some("c2"), "");
        begin_with_draft(&mut empty, "Thanks: the page is back.\n");
        assert_eq!(empty.body, "Thanks: the page is back.", "nothing written: the draft");
        let mut begun = writing(Some("c2"), "my own words");
        begin_with_draft(&mut begun, "the draft");
        assert_eq!(begun.body, "my own words", "words written are kept");
        assert!(opened_changed("c1", None), "none named: any, the open one too");
        assert!(opened_changed("c1", Some(&["c3".into(), "c1".into()])));
        assert!(!opened_changed("c1", Some(&["c3".into()])), "another changed");
        assert!(!opened_changed("c1", Some(&[])), "none changed");
    }

    #[test]
    fn filters_turn_round_and_none_is_nothing_to_turn() {
        assert_eq!(next_filter(0, 3, 1), Some(1));
        assert_eq!(next_filter(2, 3, 1), Some(0), "past the last: the first");
        assert_eq!(next_filter(0, 3, -1), Some(2), "before the first: the last");
        assert_eq!(next_filter(0, 0, 1), None);
    }
}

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
mod form;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use unifyterm_plugin::manifest::Input;
use unifyterm_plugin::manifest::{Action, Manifest, Scope, View, ViewKind};
use unifyterm_plugin::runtime::{Answer, Ask, Request};
use unifyterm_plugin::types::{
    ActionRunParams, Compose, EventsListParams, FileGetParams, Item, ItemsListParams, Thread, ThreadGetParams, Waiting,
};

use crate::inbox::keys::{self as inbox, Direction, Facts, Key, Mode, Outcome, Side, Step, Use, Zone};
use crate::inbox::look::{self, Colors, Widths};
use crate::plugins::{Shown, State};
use crate::terminal::{Backdrop, Settings};
use crate::{seen_through, solid};

/// The longest the view waits for an answer before it says there is none: longer than the plugin
/// is given, so that what the plugin's thread says of it (stuck, maybe done) is what is shown.
const ANSWER_MOST: Duration = Duration::from_secs(30);
const ACTION_ANSWER_MOST: Duration = Duration::from_secs(unifyterm_plugin::runtime::ACTION_WAIT.as_secs() + 15);

/// What the view tells the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginEvent {
    /// Esc or q: the terminal again.
    Leave,
}

/// What a confirmation does on `y`: runs the plugin's action as it was when asked (on what was
/// chosen then, with what was written).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pending {
    run: ActionRunParams,
}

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

/// Whether a note is good news.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Fine,
    Wrong,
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
    /// The messages whose quoted part shows.
    quotes_open: HashSet<String>,
    nav: inbox::Nav<Pending>,
    /// What is being written, and what an input method is still composing.
    writing: Option<Writing>,
    composing: String,
    /// Where what is typed goes, as last laid out: an input method shows its list there.
    input_bounds: Option<gpui::Bounds<gpui::Pixels>>,
    /// What was written is on its way: it is not sent again till the plugin answers.
    sending: bool,
    note: Option<(String, Tone)>,
    /// How many lists, and conversations, have been asked for: an answer to one asked before the
    /// last is of what no longer shows (another view, another item), and is let go.
    lists_asked: u64,
    threads_asked: u64,
    stream: ScrollHandle,
    list_scroll: ScrollHandle,
    overlay_scroll: ScrollHandle,
    widths: Widths,
    /// The calendar, when the view shown is an agenda.
    agenda: agenda::Agenda,
    /// The form being filled, over the view.
    filling: Option<form::Filling>,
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
            quotes_open: HashSet::new(),
            nav: inbox::Nav::default(),
            writing: None,
            composing: String::new(),
            input_bounds: None,
            sending: false,
            note: None,
            lists_asked: 0,
            threads_asked: 0,
            stream: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            overlay_scroll: ScrollHandle::new(),
            widths: Widths::initial(),
            agenda: agenda::Agenda::new(chrono::Local::now().date_naive()),
            filling: None,
        }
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
        if manifest != self.manifest {
            let first = self.manifest.is_none();
            self.manifest = manifest;
            if self.manifest.is_some() {
                if first || self.view >= self.views().len() {
                    (self.view, self.filter) = (0, 0);
                }
                self.read_list(cx);
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// The view `view` shown (its key, or the plugins' panel, opened it); one the plugin does not
    /// have changes nothing.
    pub(crate) fn open_view(&mut self, view: &str, cx: &mut Context<'_, Self>) {
        let Some(at) = self.views().iter().position(|shown| shown.id == view) else { return };
        if at != self.view {
            (self.view, self.filter, self.chosen, self.thread) = (at, 0, None, None);
            self.keep_writing_if_it_stays();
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
        if at != self.view {
            (self.view, self.filter, self.chosen, self.thread) = (at, 0, None, None);
            self.keep_writing_if_it_stays();
        }
        self.nav.zone = Zone::List;
        self.read_list(cx);
        self.choose(item, cx);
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
        let was = self.current_message().map(|message| message.id.clone());
        self.threads_asked += 1;
        let asked = self.threads_asked;
        self.ask(Ask::Thread(ThreadGetParams { view, id }), cx, move |this, got, _| match got {
            _ if asked != this.threads_asked => {}
            Ok(Answer::Thread(thread)) => {
                let last = thread.messages.len().saturating_sub(1);
                this.nav.message_at =
                    was.and_then(|was| thread.messages.iter().position(|message| message.id == was)).unwrap_or(last);
                this.thread = Some(thread);
            }
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
        });
    }

    fn views(&self) -> &[View] {
        self.manifest.as_ref().map_or(&[], |manifest| manifest.views.as_slice())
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
        let wait = if matches!(ask, Ask::Action(_)) { ACTION_ANSWER_MOST } else { ANSWER_MOST };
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

    /// Reads the list of the view and filter shown, with the search; a calendar's week.
    fn read_list(&mut self, cx: &mut Context<'_, Self>) {
        if self.is_agenda() {
            return self.read_week(cx);
        }
        let Some(view) = self.current_view() else { return };
        let params = ItemsListParams {
            view: view.id.clone(),
            filter: view.filters.get(self.filter).cloned(),
            query: self.nav.searching.clone().filter(|query| !query.is_empty()),
            cursor: None,
        };
        self.lists_asked += 1;
        let asked = self.lists_asked;
        self.ask(Ask::List(params), cx, move |this, got, _| match got {
            _ if asked != this.lists_asked => {}
            // A conversation chosen that the list no longer has stays shown; no key acts on it.
            Ok(Answer::List(page)) => this.items = page.items,
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
        });
    }

    /// The form of the plugin's action `action` opens over the view, for what is chosen now.
    fn open_form(&mut self, action: &Action, form: unifyterm_plugin::manifest::Form) {
        let Some(to) = self.params_for(action) else { return };
        let ask = action.sends.then(|| send_question(action));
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
            form::Asked::Submit(run) => {
                let ask = self.filling.as_ref().and_then(|filling| filling.ask.clone());
                match ask {
                    Some(text) => self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending { run } }),
                    None => self.run_action(run, cx),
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
        self.ask(Ask::Events(params), cx, move |this, got, _| match got {
            _ if asked != this.agenda.asked => {}
            Ok(Answer::Events(list)) => this.agenda.read(monday, list.events),
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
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
            self.note = Some(("a calendar is not searched: h and l go through the days".into(), Tone::Fine));
            return true;
        }
        self.action_key(Zone::List, key, cx)
    }

    /// Opens the item `id`: its conversation is read from the plugin (that is reading it). In a
    /// calendar, the event `id` of the day shown is chosen.
    fn choose(&mut self, id: String, cx: &mut Context<'_, Self>) {
        if self.is_agenda() {
            self.agenda.choose(&id);
            return;
        }
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        if self.chosen.as_ref() != Some(&id) {
            self.quotes_open.clear();
            self.nav.visual = None;
        }
        self.chosen = Some(id.clone());
        self.keep_writing_if_it_stays();
        self.list_scroll.scroll_to_item(self.items.iter().position(|item| item.id == id).unwrap_or(0));
        self.threads_asked += 1;
        let asked = self.threads_asked;
        self.ask(Ask::Thread(ThreadGetParams { view, id }), cx, move |this, got, _| match got {
            _ if asked != this.threads_asked => {}
            Ok(Answer::Thread(thread)) => {
                this.nav.message_at = thread.messages.len().saturating_sub(1);
                this.thread = Some(thread);
            }
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
        });
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let key = Key::of(&event.keystroke);
        // A form takes every key while it is open (a confirmation over it first).
        if self.nav.overlay.is_none() && self.filling.is_some() {
            self.form_key(&key, cx);
            cx.stop_propagation();
            cx.notify();
            return;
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
        let listed: Vec<String> = self.items.iter().map(|item| item.id.clone()).collect();
        let texts: Vec<String> = self
            .thread
            .as_ref()
            .map(|thread| thread.messages.iter().map(|message| message.text.clone()).collect())
            .unwrap_or_default();
        let messages: Vec<&str> = texts.iter().map(String::as_str).collect();
        let files = self.current_message().map_or(0, |message| message.files.len());
        let chosen = self.chosen.clone();
        let facts = Facts {
            side: Side { count: self.views().len(), first: 0 },
            listed: &listed,
            chosen: chosen.as_ref(),
            messages: &messages,
            files,
        };
        let taken = match inbox::take(&mut self.nav, &key, &facts) {
            Outcome::NotMine => false,
            Outcome::Done => true,
            Outcome::Do(step) => self.run_step(step, window, cx),
        };
        // A calendar has two zones: its views, and its events.
        if self.is_agenda() && matches!(self.nav.zone, Zone::Conversation | Zone::Compose) {
            self.nav.zone = Zone::List;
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
                    self.filter = next;
                    let label = self.current_view().and_then(|view| view.filters.get(self.filter)).cloned();
                    self.note = Some((format!("showing: {}", label.unwrap_or_default()), Tone::Fine));
                    self.read_list(cx);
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
            Step::Confirmed(pending) => self.run_action(pending.run, cx),
            Step::NotDone => self.note = Some(("not done".into(), Tone::Fine)),
            Step::SideEnter(at) => {
                if at != self.view {
                    (self.view, self.filter, self.chosen, self.thread) = (at, 0, None, None);
                    self.keep_writing_if_it_stays();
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
        if self.is_agenda() {
            let event = self.agenda.chosen().map(|event| event.id.clone());
            return Some(action_params(action, &view, event.as_deref(), None));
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
        self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending { run } });
    }

    /// Half a page of the conversation; the keys are then on the message at the top.
    fn half_page(&mut self, way: Direction) {
        let at = self.stream.offset();
        let view = f32::from(self.stream.bounds().size.height);
        let most = f32::from(self.stream.max_offset().height);
        let y = inbox::half_page(f32::from(at.y), view, most, way);
        self.stream.set_offset(gpui::point(at.x, px(y)));
        let count = self.thread.as_ref().map_or(0, |thread| thread.messages.len());
        self.nav.message_at = self.stream.top_item().min(count.saturating_sub(1));
    }

    /// The plugin's actions that the keys of `zone` may run in the view shown: in a calendar's
    /// events, those of an event and those of the view.
    fn actions_in(&self, zone: Zone) -> Vec<&Action> {
        let Some(view) = self.current_view() else { return Vec::new() };
        let mut actions = actions_for(self.manifest.as_ref(), &view.id, zone);
        if self.is_agenda() && zone == Zone::List {
            actions.extend(actions_for(self.manifest.as_ref(), &view.id, Zone::Side));
        }
        actions
    }

    /// A key of the plugin's own: the action it names in `zone`; whether there was one.
    fn action_key(&mut self, zone: Zone, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(typed) = key.typed else { return false };
        let found = self.actions_in(zone).into_iter().find(|action| action.key.as_deref() == Some(&*typed.to_string()));
        let Some(action) = found.cloned() else { return false };
        let in_sight = if self.is_agenda() {
            self.agenda.chosen().is_some()
        } else {
            self.chosen.as_ref().is_some_and(|id| self.items.iter().any(|item| item.id == *id))
        };
        if action.on != Scope::View && !in_sight {
            let why = if self.is_agenda() {
                "no event chosen: j or k chooses one"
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
        let Some(run) = self.params_for(&action) else { return true };
        if action.sends {
            let text = send_question(&action);
            self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending { run } });
        } else {
            self.run_action(run, cx);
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
                self.note = Some((done.note.unwrap_or_else(|| "done".into()), Tone::Fine));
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
                // What it opens may be in another view: that view first, then its list.
                let open = done.open.map(|open| (self.views().iter().position(|view| view.id == open.view), open.item));
                if let Some((Some(at), _)) = &open
                    && *at != self.view
                {
                    (self.view, self.filter) = (*at, 0);
                }
                self.read_list(cx);
                match open {
                    Some((_, item)) => self.choose(item, cx),
                    None => {
                        if let Some(id) = self.chosen.clone() {
                            self.choose(id, cx);
                        }
                    }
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
                    this.nav.overlay = Some(inbox::Overlay::Preview { name, path, cursor: index });
                }
            }
        });
    }
}

/// The plugin's actions that the keys of `zone` may run in the view `view`: of the view at the
/// side, of an item in the list, of the conversation or a message in it; one named for some views
/// only in those.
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

/// The filter after `at` (`by` 1) or before it (-1), round, of `count`; none when there are none.
fn next_filter(at: usize, count: usize, by: isize) -> Option<usize> {
    (count > 0).then(|| (at.cast_signed() + by).rem_euclid(count.cast_signed()).cast_unsigned())
}

/// A tag's color: the theme's of its name; none, the muted one.
fn tag_color(color: Option<unifyterm_plugin::types::Color>, theme: &crate::theme::Theme) -> Hsla {
    crate::accent_of(color, theme).unwrap_or_else(|| solid(theme.muted()))
}

impl PluginView {
    /// The side: the plugin and its views (each a pill, the one shown pressed), how it is, and its
    /// view's filters.
    fn side(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let cursor_at =
            (self.nav.zone == Zone::Side).then(|| self.nav.side_at(Side { count: self.views().len(), first: 0 }));
        let (mark, title) = (self.mark.clone(), self.title.clone());
        let accent =
            self.manifest.as_ref().and_then(|manifest| crate::accent_of(manifest.accent, theme)).unwrap_or(colors.ink);
        let views = self.views().iter().enumerate().map(|(at, view)| {
            let on = at == self.view;
            let cursor = cursor_at == Some(at);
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
                    this.run_step(Step::SideEnter(at), window, cx);
                    cx.notify();
                }))
                .child(SharedString::from(view.title.clone()))
        });
        let filters: Vec<look::Filter> = self
            .current_view()
            .map(|view| {
                view.filters
                    .iter()
                    .enumerate()
                    .map(|(at, label)| look::Filter { label: label.clone().into(), count: None, on: at == self.filter })
                    .collect()
            })
            .unwrap_or_default();
        let view = cx.entity().downgrade();
        let filters = (!filters.is_empty()).then(|| {
            look::filters(theme, &filters, move |at| {
                let view = view.clone();
                Box::new(move |_, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.filter = at;
                        this.read_list(cx);
                        cx.notify();
                    });
                })
            })
        });
        div()
            .flex_none()
            .w(px(self.widths.side()))
            .border_1()
            .border_color(self.zone_edge(Zone::Side))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .pt_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(accent).child(SharedString::from(mark)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title))),
            )
            .child(div().flex().flex_wrap().gap_1().px_2().pt_1().pb(px(6.)).children(views))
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
                    window.focus(&this.focus);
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
        let main = if self.agenda.span == agenda::Span::Week && self.widths.window >= agenda::WEEK_NARROWEST {
            let view = cx.entity().downgrade();
            let click = move |day: chrono::NaiveDate, at: usize| -> agenda::Click {
                let view = view.clone();
                Box::new(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        window.focus(&this.focus);
                        (this.agenda.day, this.agenda.at, this.nav.zone) = (day, at, Zone::List);
                        cx.notify();
                    });
                })
            };
            agenda::week(theme, &self.agenda, focus, &click)
        } else {
            let keys: Vec<(String, String)> = self
                .actions_in(Zone::List)
                .into_iter()
                .filter_map(|action| Some((action.key.clone()?, action.title.clone())))
                .collect();
            let note = self
                .note
                .as_ref()
                .map(|(text, tone)| (text.clone(), if *tone == Tone::Wrong { colors.wrong } else { colors.muted }));
            let shown = agenda::DayLook { now_ms: unifyterm_history::now_ms(), focus, keys: &keys, note };
            let view = cx.entity().downgrade();
            let click = move |at: usize| -> agenda::Click {
                let view = view.clone();
                Box::new(move |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        window.focus(&this.focus);
                        (this.agenda.at, this.nav.zone) = (at, Zone::List);
                        cx.notify();
                    });
                })
            };
            agenda::day(theme, &self.agenda, &shown, &click)
        };
        div().flex_1().min_w_0().min_h_0().flex().child(side).child(main)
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
                        window.focus(&this.focus);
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
            } else {
                "Choose one on the left.".to_owned()
            };
            return div().flex_1().flex().items_center().justify_center().text_color(colors.muted).child(text);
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
            .child(self.compose_box(cx))
    }

    /// The conversation's messages as bubbles.
    fn bubbles(&self, thread: &Thread, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let theme = &self.settings.theme;
        thread
            .messages
            .iter()
            .enumerate()
            .map(|(at, message)| {
                let open = self.quotes_open.contains(&message.id);
                let quoted = message.quoted.as_deref().unwrap_or_default();
                let words = if open && !quoted.is_empty() {
                    format!("{}\n\n{quoted}", message.text)
                } else {
                    message.text.clone()
                };
                let marks = look::Marks {
                    cursor: self.nav.zone == Zone::Conversation && at == self.nav.message_at,
                    selected: self
                        .nav
                        .visual
                        .filter(|visual| self.nav.mode == Mode::Visual && visual.message == at)
                        .map(|visual| visual.bytes(&message.text)),
                };
                let bubble = look::Bubble {
                    key: at,
                    mine: message.mine,
                    author: message.author.clone(),
                    at_ms: message.time,
                    words,
                    quoted: quoted.lines().count(),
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
                        action.key.as_ref().map(|key| format!("{key} {}", action.title.to_lowercase()))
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
    /// The keys there are where the keys are now: the inbox's and the plugin's actions.
    fn hints(&self) -> Vec<(SharedString, SharedString)> {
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
            (Some(_), _, _) => &[("Esc", "close")],
            (None, Mode::Visual, _) => &[("h/l w/b j/k", "select"), ("y", "copy"), ("Esc", "out")],
            (None, Mode::Insert, _) if self.nav.typing_search() => &[("Enter", "done"), ("Esc", "clear")],
            (None, Mode::Insert, _) => &[("Enter", "new line"), ("Ctrl+Enter", "send (asks first)"), ("Esc", "NORMAL")],
            (None, Mode::Normal, Zone::Side) => &[("j/k", "choose"), ("Enter", "show"), ("f", "filter")],
            (None, Mode::Normal, Zone::List) if self.is_agenda() => {
                &[("j/k", "event"), ("h/l", "day"), ("w", "week or day"), ("t", "today")]
            }
            (None, Mode::Normal, Zone::List) => &[("j/k", "move"), ("Enter", "open"), ("/", "search"), ("f", "filter")],
            (None, Mode::Normal, Zone::Conversation) => {
                &[("j/k", "message"), ("v", "select"), ("y", "copy"), ("t", "files")]
            }
            (None, Mode::Normal, Zone::Compose) => &[("i", "write")],
        };
        let mut hints: Vec<(SharedString, SharedString)> =
            fixed.iter().map(|(key, what)| (SharedString::from(*key), SharedString::from(*what))).collect();
        if self.nav.overlay.is_none() && self.nav.mode == Mode::Normal && self.filling.is_none() {
            for action in self.actions_in(self.nav.zone) {
                if let Some(key) = &action.key {
                    hints.push((key.clone().into(), action.title.to_lowercase().into()));
                }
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
        let mut groups = vec![
            group(
                "Everywhere (NORMAL)",
                &[
                    ("1 2 3 4, Tab, h l", "zones"),
                    ("j k, g G", "move"),
                    ("f F", "filter"),
                    ("/", "search"),
                    ("q, Esc", "the terminal"),
                    ("?", "these keys"),
                ],
            ),
            group("[1] Views", &[("Enter", "show it")]),
        ];
        if self.views().iter().any(|view| view.kind == ViewKind::Agenda) {
            groups.push(group(
                "[2] Calendar",
                &[
                    ("j k", "event"),
                    ("h l, [ ]", "day, week"),
                    ("w", "the week, or the day"),
                    ("t", "today"),
                    ("g G", "first, last event"),
                ],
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
            group(
                "[4] Writing (INSERT)",
                &[
                    ("i, Enter", "write"),
                    (">", "quote into it"),
                    ("c", "something new"),
                    ("Ctrl+Enter", "send (asks first)"),
                    ("Esc", "NORMAL, the words kept"),
                ],
            ),
        ]);
        let actions: Vec<(SharedString, SharedString)> = self
            .manifest
            .iter()
            .flat_map(|manifest| &manifest.actions)
            .filter_map(|action| {
                let key = action.key.clone()?;
                let asks = if action.sends { " (asks first)" } else { "" };
                Some((key.into(), format!("{}{asks}", action.title).into()))
            })
            .collect();
        if !actions.is_empty() {
            groups.push(("The plugin's".into(), actions));
        }
        groups
    }

    fn overlay_card(&self) -> Option<gpui::AnyElement> {
        let overlay = self.nav.overlay.as_ref()?;
        let files: Vec<(String, u64)> = self
            .current_message()
            .map(|message| message.files.iter().map(|file| (file.name.clone(), file.bytes)).collect())
            .unwrap_or_default();
        let help = self.help();
        let shown = match overlay {
            inbox::Overlay::Help => look::Card::Help(&help),
            inbox::Overlay::Confirm { text, .. } => look::Card::Confirm(text),
            inbox::Overlay::Files { cursor } => look::Card::Files {
                files: &files,
                cursor: *cursor,
                said: "Enter opens with the system's program · s saves to Downloads · p shows it here.",
            },
            inbox::Overlay::Preview { name, path, .. } => look::Card::Preview { name, path },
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
            None => {
                let name = match self.nav.zone {
                    Zone::Side => "Views",
                    Zone::List if self.is_agenda() => "Calendar",
                    Zone::List => "List",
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

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<std::ops::Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<'_, Self>) {}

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
            self.read_list(cx);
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
        self.widths = Widths::of(f32::from(window.viewport_size().width));
        let theme = &self.settings.theme;
        let colors = self.colors();
        let body = if self.is_agenda() {
            self.agenda_body(cx)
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
            form::card(theme, self.widths.window, filling, (&self.mark, accent), spot, &self.composing)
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
            .on_key_down(cx.listener(Self::key_down))
            .child(body)
            .child(self.foot_line(cx))
            .children(filling)
            .children(overlay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(actions_for(Some(&manifest), "chats", Zone::Compose).is_empty());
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

//! A plugin's view, in place of the terminal as the mail is (`docs/plan-plugins.md`): an inbox
//! whose items, conversations, files and actions come from the plugin. The side has its views and
//! filters; the list, the conversation and the keys are the mail's ([`crate::inbox`]). What is
//! asked goes to the plugin's thread and the answer comes back to the view; nothing waits for it.
//!
//! Opening a conversation is reading it: whether the plugin marks it read is its own (it then says
//! the new count). An action that sends anything is asked first.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, ScrollHandle,
    SharedString, Window, div, prelude::*, px,
};
use unifyterm_plugin::manifest::{Action, Manifest, Scope, View};
use unifyterm_plugin::runtime::{Answer, Ask, Request};
use unifyterm_plugin::types::{
    ActionRunParams, FileGetParams, Item, ItemsListParams, Thread, ThreadGetParams, Waiting,
};

use crate::inbox::keys::{self as inbox, Direction, Facts, Key, Mode, Outcome, Side, Step, Use, Zone};
use crate::inbox::look::{self, Colors, Widths};
use crate::plugins::{Shown, State};
use crate::terminal::{Backdrop, Settings};
use crate::{seen_through, solid};

/// The longest the view waits for an answer before it says there is none.
const ANSWER_MOST: Duration = Duration::from_secs(30);

/// What the view tells the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginEvent {
    /// Esc or q: the terminal again.
    Leave,
}

/// What a confirmation does on `y`: runs this action (of the plugin's, by its id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pending {
    action: String,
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
    note: Option<(String, Tone)>,
    /// How many lists, and conversations, have been asked for: an answer to one asked before the
    /// last is of what no longer shows (another view, another item), and is let go.
    lists_asked: u64,
    threads_asked: u64,
    stream: ScrollHandle,
    list_scroll: ScrollHandle,
    overlay_scroll: ScrollHandle,
    widths: Widths,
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
            note: None,
            lists_asked: 0,
            threads_asked: 0,
            stream: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            overlay_scroll: ScrollHandle::new(),
            widths: Widths::initial(),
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

    /// The plugin said `view`'s items changed: read again when it is the one shown.
    pub(crate) fn view_changed(&mut self, view: &str, cx: &mut Context<'_, Self>) {
        if self.current_view().is_some_and(|shown| shown.id == view) {
            self.read_list(cx);
        }
    }

    fn views(&self) -> &[View] {
        self.manifest.as_ref().map_or(&[], |manifest| manifest.views.as_slice())
    }

    fn current_view(&self) -> Option<&View> {
        self.views().get(self.view)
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
        let Some(asks) = self.asks.clone() else {
            self.note = Some((format!("{} is not started", self.name), Tone::Wrong));
            return;
        };
        let (reply, answer) = std::sync::mpsc::channel();
        if asks.send(Request { ask, reply }).is_err() {
            self.note = Some((format!("{} has ended", self.name), Tone::Wrong));
            return;
        }
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_spawn(async move {
                    answer.recv_timeout(ANSWER_MOST).unwrap_or_else(|_| Err("no answer came".to_owned()))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                then(this, got, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the list of the view and filter shown, with the search.
    fn read_list(&mut self, cx: &mut Context<'_, Self>) {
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

    /// Opens the item `id`: its conversation is read from the plugin (that is reading it).
    fn choose(&mut self, id: String, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        if self.chosen.as_ref() != Some(&id) {
            self.quotes_open.clear();
            self.nav.visual = None;
        }
        self.chosen = Some(id.clone());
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
            Step::New | Step::Write | Step::Quote(_) | Step::Compose(_) => {
                self.nav.mode = Mode::Normal;
                self.note = Some(("writing in a plugin's view comes in the next step".into(), Tone::Fine));
            }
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
            Step::Confirmed(pending) => self.run_action(&pending.action, cx),
            Step::NotDone => self.note = Some(("not done".into(), Tone::Fine)),
            Step::SideEnter(at) => {
                if at != self.view {
                    (self.view, self.filter, self.chosen, self.thread) = (at, 0, None, None);
                    self.read_list(cx);
                }
            }
            Step::Source(zone, key) => return self.action_key(zone, &key, cx),
        }
        let _ = window;
        true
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

    /// The plugin's actions that the keys of `zone` may run in the view shown.
    fn actions_in(&self, zone: Zone) -> Vec<&Action> {
        let Some(view) = self.current_view() else { return Vec::new() };
        actions_for(self.manifest.as_ref(), &view.id, zone)
    }

    /// A key of the plugin's own: the action it names in `zone`; whether there was one.
    fn action_key(&mut self, zone: Zone, key: &Key, cx: &mut Context<'_, Self>) -> bool {
        let Some(typed) = key.typed else { return false };
        let found = self.actions_in(zone).into_iter().find(|action| action.key.as_deref() == Some(&*typed.to_string()));
        let Some(action) = found.cloned() else { return false };
        let in_sight = self.chosen.as_ref().is_some_and(|id| self.items.iter().any(|item| item.id == *id));
        if action.on != Scope::View && !in_sight {
            self.note = Some(("nothing chosen in the list: j or Enter chooses one".into(), Tone::Wrong));
            return true;
        }
        if action.input.is_some() {
            self.note = Some(("writing in a plugin's view comes in the next step".into(), Tone::Fine));
        } else if action.sends {
            let text = action.confirm.clone().unwrap_or_else(|| format!("{}?", action.title));
            self.nav.overlay = Some(inbox::Overlay::Confirm { text, then: Pending { action: action.id } });
        } else {
            self.run_action(&action.id, cx);
        }
        true
    }

    /// Runs the plugin's action `id` on what is chosen; its word is the note, and what it opens is
    /// chosen. The list and the conversation are read again.
    fn run_action(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        let Some(view) = self.current_view().map(|view| view.id.clone()) else { return };
        let Some(action) = self.manifest.iter().flat_map(|manifest| &manifest.actions).find(|action| action.id == id)
        else {
            return;
        };
        let message = self.current_message().map(|message| message.id.clone());
        let params = action_params(action, &view, self.chosen.as_deref(), message.as_deref());
        self.ask(Ask::Action(params), cx, |this, got, cx| match got {
            Ok(Answer::Action(done)) => {
                this.note = Some((done.note.unwrap_or_else(|| "done".into()), Tone::Fine));
                // What it opens may be in another view: that view first, then its list.
                let open = done.open.map(|open| (this.views().iter().position(|view| view.id == open.view), open.item));
                if let Some((Some(at), _)) = &open
                    && *at != this.view
                {
                    (this.view, this.filter) = (*at, 0);
                }
                this.read_list(cx);
                match open {
                    Some((_, item)) => this.choose(item, cx),
                    None => {
                        if let Some(id) = this.chosen.clone() {
                            this.choose(id, cx);
                        }
                    }
                }
            }
            Ok(_) => this.note = Some(("the plugin answered something else".into(), Tone::Wrong)),
            Err(why) => this.note = Some((why, Tone::Wrong)),
        });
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
    }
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
        let theme = &self.settings.theme;
        let colors = self.colors();
        div().flex().justify_end().child(
            div()
                .w(px(self.widths.bubble))
                .px_3()
                .py_2()
                .rounded(px(theme.panel_rounding() + 4.))
                .border_2()
                .border_dashed()
                .border_color(colors.draft)
                .bg(colors.draft_back)
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.draft)
                        .child("✎ draft"),
                )
                .child(div().text_size(px(13.5)).child(SharedString::from(text.to_owned()))),
        )
    }

    /// The keys there are where the keys are now: the inbox's and the plugin's actions.
    fn hints(&self) -> Vec<(SharedString, SharedString)> {
        let fixed: &[(&str, &str)] = match (&self.nav.overlay, self.nav.mode, self.nav.zone) {
            (Some(inbox::Overlay::Files { .. }), _, _) => {
                &[("j/k", "choose"), ("Enter", "open"), ("s", "save"), ("p", "preview"), ("Esc", "close")]
            }
            (Some(inbox::Overlay::Confirm { .. }), _, _) => &[("y", "yes"), ("any other", "no")],
            (Some(_), _, _) => &[("Esc", "close")],
            (None, Mode::Visual, _) => &[("h/l w/b j/k", "select"), ("y", "copy"), ("Esc", "out")],
            (None, Mode::Insert, _) => &[("Enter", "done"), ("Esc", "clear")],
            (None, Mode::Normal, Zone::Side) => &[("j/k", "choose"), ("Enter", "show"), ("f", "filter")],
            (None, Mode::Normal, Zone::List) => &[("j/k", "move"), ("Enter", "open"), ("/", "search"), ("f", "filter")],
            (None, Mode::Normal, Zone::Conversation) => {
                &[("j/k", "message"), ("v", "select"), ("y", "copy"), ("t", "files")]
            }
            (None, Mode::Normal, Zone::Compose) => &[],
        };
        let mut hints: Vec<(SharedString, SharedString)> =
            fixed.iter().map(|(key, what)| (SharedString::from(*key), SharedString::from(*what))).collect();
        if self.nav.overlay.is_none() && self.nav.mode == Mode::Normal {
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
        ];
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

    fn foot_line(&self) -> gpui::Div {
        let place = match &self.nav.overlay {
            Some(inbox::Overlay::Help) => "all keys".to_owned(),
            Some(inbox::Overlay::Files { .. }) => "files".to_owned(),
            Some(inbox::Overlay::Preview { name, .. }) => name.clone(),
            Some(inbox::Overlay::Confirm { .. }) => "confirm".to_owned(),
            None if self.nav.typing_search() => "search".to_owned(),
            None => {
                let name = match self.nav.zone {
                    Zone::Side => "Views",
                    Zone::List => "List",
                    Zone::Conversation => "Conversation",
                    Zone::Compose => "Writing",
                };
                format!("[{}] {name}", self.nav.zone.number())
            }
        };
        let search = self.nav.searching.as_ref().map(|text| {
            div().min_w(px(120.)).text_color(self.colors().ink).child(SharedString::from(format!("/ {text}")))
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
        if self.nav.typing_search() {
            self.nav.searching.get_or_insert_default().push_str(text);
            self.read_list(cx);
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        _: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) {
    }

    fn bounds_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<gpui::Bounds<gpui::Pixels>> {
        None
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
        let body = div().flex_1().min_w_0().min_h_0().flex().child(self.list(cx)).child(self.conversation(cx));
        let overlay = self.overlay_card();
        let (view, focus) = (cx.entity(), self.focus.clone());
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
            .child(self.foot_line())
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, view.clone()), cx);
                    },
                )
                .absolute()
                .size_0(),
            )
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

    #[test]
    fn filters_turn_round_and_none_is_nothing_to_turn() {
        assert_eq!(next_filter(0, 3, 1), Some(1));
        assert_eq!(next_filter(2, 3, 1), Some(0), "past the last: the first");
        assert_eq!(next_filter(0, 3, -1), Some(2), "before the first: the last");
        assert_eq!(next_filter(0, 0, 1), None);
    }
}

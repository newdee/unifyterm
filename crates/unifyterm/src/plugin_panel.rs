//! The plugins' page (`docs/plan-plugins.md`, the plugins' page): `keys.plugins`, or the plugins'
//! button in the row of tabs, shows it in place of the terminal, in the same tab. Three pages: the
//! plugins installed (the mail with them), those the sources offer, the sources; a list on the
//! left, what the row the cursor is on is and does on the right. Keys as in the mail and the
//! plugins' views: NORMAL does, INSERT types the search, `q` goes back to the terminal. What it
//! holds and does is in [`model`]; here it is drawn and given keys, and what it asks goes to the
//! window ([`PanelEvent`]).

pub(crate) mod model;

use std::fmt::Write as _;
use std::sync::Arc;

use gpui::{
    Context, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*, px,
};
use unifyterm_config::Agents;

use crate::follow::{Follow, Reach};
use crate::inbox::look::{self, Colors};
use crate::terminal::{Backdrop, Settings};
use model::{
    Ask, Asked, Catalog, Choosing, FactTone, Health, Help, Installed, KeyMark, Mark, Mode, Offer, Opened, Origin, Page,
    Panel, Sheet, Snapshot, Stroke,
};

/// What the page tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PanelEvent {
    Ask(Ask),
}

/// The plugins' page.
pub(crate) struct PluginPanel {
    pub(crate) focus: FocusHandle,
    settings: Arc<Settings>,
    pub(crate) model: Panel,
    snapshot: Snapshot,
    /// What an input method is still composing, and where it shows its list.
    composing: String,
    input_bounds: Option<gpui::Bounds<gpui::Pixels>>,
    /// The list keeps the row the cursor is on in sight.
    follow: Follow<(Page, usize)>,
}

impl EventEmitter<PanelEvent> for PluginPanel {}

/// The list's share of the page's width, and its narrowest and widest.
const LIST_SHARE: f32 = 0.42;
const LIST_NARROWEST: f32 = 320.;
const LIST_WIDEST: f32 = 560.;
/// How many of a plugin's last lines its page shows.
const LOG_SHOWN: usize = 8;

impl PluginPanel {
    pub(crate) fn new(settings: Arc<Settings>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            settings,
            model: Panel::default(),
            snapshot: Snapshot::default(),
            composing: String::new(),
            input_bounds: None,
            follow: Follow::default(),
        }
    }

    pub(crate) fn use_settings(&mut self, settings: Arc<Settings>, cx: &mut Context<'_, Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// What there is now.
    pub(crate) fn use_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<'_, Self>) {
        self.snapshot = snapshot;
        cx.notify();
    }

    /// The plugins' last lines now, by name: what else the page shows stays.
    pub(crate) fn use_logs(&mut self, logs: Vec<(String, Vec<String>)>, cx: &mut Context<'_, Self>) {
        self.snapshot.use_logs(logs);
        cx.notify();
    }

    /// Says `text` at the page's foot.
    pub(crate) fn say(&mut self, text: String, cx: &mut Context<'_, Self>) {
        self.model.said = Some(text);
        cx.notify();
    }

    /// What the model asks, to the window.
    fn asked(asked: Ask, cx: &mut Context<'_, Self>) {
        if asked != Ask::Nothing {
            cx.emit(PanelEvent::Ask(asked));
        }
        cx.notify();
    }

    /// A key that is not text (Enter, Esc, Tab, the arrows, Backspace, a function key, a key with
    /// Ctrl, Alt or Cmd): text comes as text ([`gpui::EntityInputHandler`]), from the keyboard and
    /// from an input method alike.
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let keys = &event.keystroke;
        if crate::inbox::keys::types_text(keys) {
            return;
        }
        // The window's keys still reach the window while nothing is asked and no key is being
        // chosen: Ctrl-Shift-P goes back to the terminal, a view's key opens it.
        let held = keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform;
        if held && self.model.choosing.is_none() && self.model.question(&self.snapshot).is_none() {
            return;
        }
        let asked = self.model.key(&Stroke::of(keys), None, &self.snapshot);
        cx.stop_propagation();
        Self::asked(asked, cx);
    }

    /// Text typed: each character as a key of its own, with the character typed.
    fn typed(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        for character in text.chars().filter(|character| !character.is_control()) {
            let typed = character.to_string();
            let asked = self.model.key(&Stroke::typed(&typed), Some(&typed), &self.snapshot);
            Self::asked(asked, cx);
        }
    }

    /// What a key does, for a button that says it: `enter`, or a character.
    fn press(&mut self, key: &str, cx: &mut Context<'_, Self>) {
        let asked = if key == "enter" {
            let Ok(keys) = gpui::Keystroke::parse("enter") else { return };
            self.model.key(&Stroke::of(&keys), None, &self.snapshot)
        } else {
            self.model.key(&Stroke::typed(key), Some(key), &self.snapshot)
        };
        Self::asked(asked, cx);
    }
}

/// A health as the page says it, and its color.
fn health_text(health: &Health, colors: &Colors) -> (String, Hsla) {
    match health {
        Health::Up => ("running".to_owned(), colors.fine),
        Health::Starting => ("starting".to_owned(), colors.waiting),
        Health::Elsewhere => ("in another window".to_owned(), colors.muted),
        Health::NotStarted => ("not started".to_owned(), colors.muted),
        Health::Down(_) => ("not running".to_owned(), colors.wrong),
    }
}

impl PluginPanel {
    fn colors(&self) -> Colors {
        Colors::of(&self.settings.theme)
    }

    /// Blue text (the inbox's blue is a background).
    fn blue(&self) -> Hsla {
        crate::solid(self.settings.theme.ansi[4])
    }

    /// The color keys are written in.
    fn key_color(&self) -> Hsla {
        crate::solid(self.settings.theme.ansi[6])
    }

    fn mono(&self) -> SharedString {
        SharedString::from(self.settings.config.font.family.clone())
    }

    /// A key, marked by where it came from: crossed out when someone else has it.
    fn key_chip(&self, mark: &KeyMark) -> gpui::Div {
        let colors = self.colors();
        let taken = matches!(mark.mark, Mark::Taken(_));
        let chip = div()
            .px(px(5.))
            .rounded(px(4.))
            .border_1()
            .border_color(if taken { colors.wrong.opacity(0.6) } else { colors.rule })
            .text_size(px(11.))
            .text_color(if taken { colors.wrong } else { colors.ink })
            .when(taken, gpui::Styled::line_through)
            .child(SharedString::from(mark.key.clone()));
        let note = match &mark.mark {
            Mark::Taken(owner) => Some((format!("taken: {owner}"), colors.wrong)),
            Mark::Changed => Some(("set by you".to_owned(), self.blue())),
            Mark::Window => Some(("the window's".to_owned(), colors.muted)),
            Mark::Plugin => Some(("the plugin's".to_owned(), colors.muted)),
        };
        div().flex().items_center().gap_1().child(chip).children(
            note.map(|(text, color)| div().text_size(px(10.5)).text_color(color).child(SharedString::from(text))),
        )
    }

    fn icon(&self, icon: &str, accent: Option<unifyterm_plugin::types::Color>, size: f32) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let color = crate::accent_of(accent, theme).unwrap_or(colors.ink);
        div()
            .flex_none()
            .size(px(size))
            .rounded(px(size / 4.))
            .flex()
            .items_center()
            .justify_center()
            .bg(color.opacity(0.18))
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(size * 0.45))
            .child(SharedString::from(icon.to_owned()))
    }

    fn badge(&self, count: u32) -> Option<gpui::Div> {
        let colors = self.colors();
        (count > 0).then(|| {
            div()
                .px(px(5.))
                .rounded_full()
                .bg(colors.accent)
                .text_color(colors.back)
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(count.to_string()))
        })
    }

    /// A small word in a box beside a name: its color says what kind of thing it is.
    fn tag(text: impl Into<SharedString>, color: Hsla) -> gpui::Div {
        div().px(px(5.)).rounded(px(4.)).bg(color.opacity(0.14)).text_color(color).text_size(px(11.)).child(text.into())
    }

    /// A row of the list, pressed when the cursor is on it (`at` counted down the page). A click
    /// with the right button only puts the cursor there.
    fn row(&self, name: &'static str, at: usize, cx: &mut Context<'_, Self>) -> gpui::Stateful<gpui::Div> {
        let colors = self.colors();
        let chosen = at == self.model.at(&self.snapshot);
        div()
            .id((name, at))
            .flex()
            .items_center()
            .gap_2()
            .mx_1()
            .px_2()
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(if chosen { colors.accent.opacity(0.7) } else { gpui::transparent_black() })
            .cursor_pointer()
            .when(chosen, |row| row.bg(colors.well).child(self.follow.mark(Reach::of(at))))
            .when(!chosen, |row| row.hover(move |row| row.bg(colors.well.opacity(0.5))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.model.cursor = at;
                    cx.notify();
                }),
            )
    }

    fn group(&self, text: String) -> gpui::AnyElement {
        let colors = self.colors();
        div()
            .px_3()
            .pt_3()
            .pb_1()
            .text_size(px(11.))
            .text_color(colors.muted)
            .child(SharedString::from(text))
            .into_any_element()
    }

    fn empty(&self, text: String) -> gpui::AnyElement {
        let colors = self.colors();
        div()
            .px_4()
            .py_6()
            .text_size(px(12.5))
            .text_color(colors.muted)
            .child(SharedString::from(text))
            .into_any_element()
    }

    /// The installed page's list: those that want care first, under a line of their own.
    fn installed_rows(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let shown = self.model.installed(&self.snapshot);
        if shown.is_empty() {
            let text = if self.model.query.is_empty() {
                "No plugin yet: ] goes to the plugins the sources offer.".to_owned()
            } else {
                format!("Nothing called \"{}\" here: ] looks in what the sources offer.", self.model.query)
            };
            return vec![self.empty(text)];
        }
        let care = self.model.wanting_care(&self.snapshot);
        let mut rows = Vec::new();
        for (at, one) in shown.iter().enumerate() {
            if at == 0 && care > 0 {
                rows.push(self.group(format!("Wants looking at · {care}")));
            }
            if at == care {
                rows.push(self.group(format!("Installed · {}", shown.len() - care)));
            }
            rows.push(self.installed_row(one, at, cx));
        }
        rows
    }

    fn installed_row(&self, one: &Installed, at: usize, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let colors = self.colors();
        let (health, health_color) = health_text(&one.health, &colors);
        let views: Vec<&str> = one.listed().iter().map(|view| view.title.as_str()).collect();
        let mut tags = Vec::new();
        if !one.left_out.is_empty() {
            tags.push(Self::tag(format!("{} left out", one.left_out.len()), colors.waiting));
        }
        if one.key_taken() {
            tags.push(Self::tag("key taken", colors.wrong));
        }
        if self.snapshot.failed.contains_key(&one.name) {
            tags.push(Self::tag("failed", colors.wrong));
        }
        if one.pinned && one.origin != Origin::BuiltIn {
            tags.push(Self::tag("row of tabs", colors.muted));
        }
        let version = match (&one.version, &one.latest, &one.origin) {
            (_, _, Origin::BuiltIn) => div().child(Self::tag("built in", colors.muted)),
            (version, Some(latest), _) => div()
                .flex()
                .gap_1()
                .text_color(colors.muted)
                .child(SharedString::from(version.clone().unwrap_or_default()))
                .child(div().text_color(colors.waiting).child(SharedString::from(format!("→ {latest}")))),
            (version, None, _) => {
                div().text_color(colors.muted).child(SharedString::from(version.clone().unwrap_or_default()))
            }
        };
        let busy = self.snapshot.plugin_busy(&one.name);
        let (state, state_color) = busy.map_or((health, health_color), |busy| (busy, colors.waiting));
        let target = one.target(one.listed().first().map(|view| view.id.clone()));
        self.row("page-installed", at, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.cursor = at;
                cx.emit(PanelEvent::Ask(Ask::Open(target.clone())));
            }))
            .child(self.icon(&one.icon, one.accent, 28.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(one.title.clone())))
                            .children(self.badge(one.unread))
                            .children(tags),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(colors.muted)
                            .child(SharedString::from(views.join(" · "))),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .text_size(px(11.5))
                    .font_family(self.mono())
                    .child(version)
                    .child(div().max_w(px(200.)).truncate().text_color(state_color).child(SharedString::from(state))),
            )
            .into_any_element()
    }

    /// The available page's list: what is not installed first.
    fn offer_rows(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let offers = self.model.offers(&self.snapshot);
        match &self.snapshot.catalog {
            Catalog::NotRead | Catalog::Reading => return vec![self.empty("Reading the sources…".to_owned())],
            Catalog::Read { .. } if offers.is_empty() => {
                return vec![self.empty("Nothing found in the sources: R reads them again.".to_owned())];
            }
            Catalog::Read { .. } => {}
        }
        let new = offers.iter().filter(|offer| offer.installed.is_none()).count();
        let mut rows = Vec::new();
        for (at, offer) in offers.iter().enumerate() {
            if at == 0 && new > 0 {
                rows.push(self.group(format!("Not installed · {new}")));
            }
            if at == new {
                rows.push(self.group(format!("Installed · {}", offers.len() - new)));
            }
            rows.push(self.offer_row(offer, at, cx));
        }
        rows
    }

    fn offer_row(&self, offer: &Offer, at: usize, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let colors = self.colors();
        let name = &offer.offered.name;
        let (state, state_color) =
            match (self.snapshot.plugin_busy(name), self.snapshot.failed.get(name), &offer.installed) {
                (Some(busy), _, _) => (busy, colors.waiting),
                (None, Some(why), _) => (format!("failed: {why}"), colors.wrong),
                (None, None, Some(version)) => (format!("installed {version}"), colors.muted),
                (None, None, None) => (String::new(), colors.muted),
            };
        self.row("page-offer", at, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.cursor = at;
                cx.notify();
            }))
            .child(self.icon(&model::initial(&offer.offered.title), None, 28.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(SharedString::from(offer.offered.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_family(self.mono())
                                    .text_color(colors.muted)
                                    .child(SharedString::from(offer.offered.version.clone())),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.5))
                            .text_color(colors.muted)
                            .child(SharedString::from(offer.offered.description.clone())),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(200.))
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(state_color)
                    .child(SharedString::from(state)),
            )
            .into_any_element()
    }

    /// The sources page's list.
    fn source_rows(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let sources = self.model.sources(&self.snapshot);
        if sources.is_empty() {
            return vec![self.empty("No source: a adds one.".to_owned())];
        }
        let mut rows: Vec<gpui::AnyElement> = sources
            .into_iter()
            .enumerate()
            .map(|(at, source)| {
                let (note, color) = self.source_note(source);
                self.row("page-source", at, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.cursor = at;
                        cx.notify();
                    }))
                    .child(div().flex_1().min_w_0().truncate().child(SharedString::from(source.clone())))
                    .child(div().flex_none().text_size(px(11.5)).text_color(color).child(SharedString::from(note)))
                    .into_any_element()
            })
            .collect();
        if self.snapshot.catalog == Catalog::Reading {
            rows.push(self.group("Reading the sources…".to_owned()));
        }
        rows
    }

    /// What is said of a source beside it: the default, how many plugins it offers, or that it
    /// could not be read.
    fn source_note(&self, source: &str) -> (String, Hsla) {
        let colors = self.colors();
        if let Catalog::Read { offers, unread } = &self.snapshot.catalog {
            if unread.iter().any(|(kept, _)| kept == source) {
                return ("could not be read".to_owned(), colors.wrong);
            }
            let count = offers.iter().filter(|offer| offer.source == source).count();
            let default = if source == unifyterm_plugin::source::DEFAULT { " · default" } else { "" };
            return (format!("{count} plugins{default}"), colors.muted);
        }
        let default = source == unifyterm_plugin::source::DEFAULT;
        (if default { "default" } else { "" }.to_owned(), self.blue())
    }
}

/// A line of the details: what it is, its value, and the key that changes it.
struct Line {
    label: &'static str,
    value: String,
    key: Option<&'static str>,
    tone: Tone,
}

/// How a value of the details is colored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Plain,
    Heed,
    Wrong,
}

impl PluginPanel {
    /// A button of the details: its key, then what it does; a click does what the key does.
    fn button(&self, key: &'static str, label: String, tone: Tone, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let colors = self.colors();
        let shown_key = if key == "enter" { "Enter" } else { key };
        let edge = match tone {
            Tone::Plain => colors.edge,
            // Blue, as a question's answer that goes on: the accent is red in some themes.
            Tone::Heed => self.blue().opacity(0.7),
            Tone::Wrong => colors.wrong.opacity(0.6),
        };
        div()
            .id(SharedString::from(format!("page-button-{key}")))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(10.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(edge)
            .bg(colors.well.opacity(0.5))
            .cursor_pointer()
            .hover(move |button| button.bg(colors.well))
            .text_size(px(12.))
            .on_click(cx.listener(move |this, _, _, cx| this.press(key, cx)))
            .child(
                div()
                    .font_family(self.mono())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if tone == Tone::Wrong { colors.wrong } else { self.key_color() })
                    .child(shown_key),
            )
            .child(SharedString::from(label))
            .into_any_element()
    }

    /// A part of the details, under its heading; `new` marks what the old panel did not show.
    fn section(&self, title: &str, note: Option<String>, body: Vec<gpui::AnyElement>) -> gpui::AnyElement {
        let colors = self.colors();
        div()
            .mt(px(18.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.accent)
                            .child(SharedString::from(title.to_owned())),
                    )
                    .children(
                        note.map(|note| {
                            div().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(note))
                        }),
                    ),
            )
            .children(body)
            .into_any_element()
    }

    fn lines(&self, lines: Vec<Line>) -> Vec<gpui::AnyElement> {
        let colors = self.colors();
        lines
            .into_iter()
            .map(|line| {
                let color = match line.tone {
                    Tone::Plain => colors.ink,
                    Tone::Heed => colors.waiting,
                    Tone::Wrong => colors.wrong,
                };
                div()
                    .flex()
                    .gap_3()
                    .text_size(px(12.5))
                    .child(div().w(px(120.)).flex_none().text_color(colors.muted).child(line.label))
                    .child(div().flex_1().min_w_0().text_color(color).child(SharedString::from(line.value)))
                    .children(line.key.map(|key| {
                        div()
                            .flex_none()
                            .font_family(self.mono())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.key_color())
                            .child(key)
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// A box of words in a color: what went wrong, or what to heed.
    fn note_box(&self, text: String, tone: Tone) -> gpui::AnyElement {
        let colors = self.colors();
        let color = match tone {
            Tone::Wrong => colors.wrong,
            Tone::Heed | Tone::Plain => colors.waiting,
        };
        div()
            .mt(px(10.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(6.))
            .border_1()
            .border_color(color.opacity(0.35))
            .bg(color.opacity(0.08))
            .text_color(color)
            .text_size(px(12.))
            .child(SharedString::from(text))
            .into_any_element()
    }

    /// Lines as written, in a box in the terminal's font.
    fn mono_box(&self, lines: Vec<String>) -> gpui::AnyElement {
        let colors = self.colors();
        div()
            .px(px(10.))
            .py(px(7.))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.rule)
            .bg(colors.well.opacity(0.5))
            .font_family(self.mono())
            .text_size(px(12.))
            .text_color(colors.muted)
            .children(lines.into_iter().map(|line| div().child(SharedString::from(line))))
            .into_any_element()
    }

    /// The head of the details: the mark, the title, and a line under it.
    fn detail_head(
        &self,
        icon: &str,
        accent: Option<unifyterm_plugin::types::Color>,
        title: &str,
        under: String,
    ) -> gpui::AnyElement {
        let colors = self.colors();
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(self.icon(icon, accent, 40.))
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(title.to_owned())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_family(self.mono())
                            .text_color(colors.muted)
                            .child(SharedString::from(under)),
                    ),
            )
            .into_any_element()
    }

    fn detail(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        match self.model.page {
            Page::Installed => self.installed_detail(cx),
            Page::Available => self.offer_detail(cx),
            Page::Sources => self.source_detail(cx),
        }
    }

    fn installed_detail(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let Some(one) = self.model.chosen(&self.snapshot) else { return Vec::new() };
        let colors = self.colors();
        let built_in = one.origin == Origin::BuiltIn;
        let mut under = if built_in { "part of UnifyTerm".to_owned() } else { one.name.clone() };
        if let Some(version) = &one.version {
            let _ = write!(under, " {version}");
        }
        if let Some(latest) = &one.latest {
            let _ = write!(under, " · its source has {latest}");
        }
        let mut parts = vec![self.detail_head(&one.icon, one.accent, &one.title, under)];
        let mut buttons = vec![self.button("enter", "Open".to_owned(), Tone::Heed, cx)];
        if !built_in {
            if let Some(latest) = &one.latest {
                buttons.push(self.button("u", format!("Update to {latest}"), Tone::Plain, cx));
            }
            let start = if matches!(one.health, Health::NotStarted) { "Start" } else { "Start again" };
            buttons.push(self.button("r", start.to_owned(), Tone::Plain, cx));
            buttons.push(self.button("x", "Remove".to_owned(), Tone::Wrong, cx));
        }
        parts.push(div().mt(px(14.)).flex().flex_wrap().gap(px(6.)).children(buttons).into_any_element());
        parts.extend(self.installed_notes(one));
        parts.push(self.views_part(one, cx));
        if built_in {
            parts.push(self.note_box(model::MAIL_IS_BUILT_IN.to_owned(), Tone::Plain));
            return parts;
        }
        parts.push(self.section("Settings", None, self.lines(Self::settings_lines(one))));
        if !one.settings.is_empty() {
            parts.push(self.section(
                "Its own settings",
                Some(format!("[plugins.{}.settings] in the settings file", one.name)),
                vec![self.mono_box(one.settings.clone())],
            ));
        }
        if !one.tools.is_empty() {
            let tools = one.tools.iter().map(|tool| {
                if tool.sends {
                    Self::tag(format!("{} (sends)", tool.title), colors.wrong).into_any_element()
                } else {
                    Self::tag(tool.title.clone(), colors.muted).into_any_element()
                }
            });
            parts.push(self.section(
                "For agents",
                Some("tools an agent may use through ut mcp".to_owned()),
                vec![div().flex().flex_wrap().gap(px(6.)).children(tools).into_any_element()],
            ));
        }
        if !one.sends.last.is_empty() {
            let now = unifyterm_history::now_ms();
            let lines = one
                .sends
                .last
                .iter()
                .map(|sent| format!("{}  {}: {}", unifyterm_history::ago(sent.at_ms, now), sent.by, sent.what))
                .collect();
            parts.push(self.section(
                "What agents sent",
                Some(format!("{} in the last hour", one.sends.in_the_hour)),
                vec![self.mono_box(lines)],
            ));
        }
        let log: Vec<String> = one.log.iter().rev().take(LOG_SHOWN).rev().cloned().collect();
        parts.push(self.section(
            "Its last lines",
            Some("what it said on its error output, and why it stopped".to_owned()),
            vec![if log.is_empty() { self.empty_line("Nothing said yet.") } else { self.mono_box(log) }],
        ));
        parts
    }

    fn empty_line(&self, text: &'static str) -> gpui::AnyElement {
        div().text_size(px(12.)).text_color(self.colors().muted).child(text).into_any_element()
    }

    /// What wants looking at, each in a box: why it does not run, what was left out, a failed
    /// install, what is being done to it.
    fn installed_notes(&self, one: &Installed) -> Vec<gpui::AnyElement> {
        let mut notes = Vec::new();
        if let Some(busy) = self.snapshot.plugin_busy(&one.name) {
            notes.push(self.note_box(busy, Tone::Heed));
        }
        if let Some(why) = self.snapshot.failed.get(&one.name) {
            notes.push(self.note_box(format!("The last install or update failed: {why}"), Tone::Wrong));
        }
        match &one.health {
            Health::Down(why) => {
                notes.push(self.note_box(format!("Not running: {why}. r starts it again."), Tone::Wrong));
            }
            Health::Elsewhere => {
                notes.push(self.note_box(
                    "Another UnifyTerm window runs it: its counts and notes are there.".to_owned(),
                    Tone::Heed,
                ));
            }
            Health::Up | Health::Starting | Health::NotStarted => {}
        }
        if let Some(status) = &one.status {
            notes.push(
                div()
                    .mt(px(8.))
                    .text_size(px(12.))
                    .text_color(self.colors().muted)
                    .child(SharedString::from(status.clone()))
                    .into_any_element(),
            );
        }
        if !one.left_out.is_empty() {
            let mut text = format!("Left out of what it gave ({}):", one.left_out.len());
            for why in &one.left_out {
                let _ = write!(text, "\n· {why}");
            }
            notes.push(self.note_box(text, Tone::Heed));
        }
        notes
    }

    /// Its views: a number for each opened from here (1–9 opens it), its keys, its unread.
    fn views_part(&self, one: &Installed, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let colors = self.colors();
        if one.views.is_empty() {
            return self.section(
                "Views",
                None,
                vec![self.empty_line("Not known yet: it says what it has when it first starts (Enter starts it).")],
            );
        }
        let mut number = 0;
        let rows = one.views.iter().map(|view| {
            let listed = view.opened == Opened::Directly;
            if listed {
                number += 1;
            }
            let digit = if listed && number <= 9 { number.to_string() } else { String::new() };
            let keys: Vec<gpui::Div> = if !listed {
                vec![div().text_color(colors.muted).child("opened from a row")]
            } else if view.keys.is_empty() {
                vec![div().text_color(colors.muted).child("no key")]
            } else {
                view.keys.iter().map(|mark| self.key_chip(mark)).collect()
            };
            let press = digit.clone();
            div()
                .id(SharedString::from(format!("page-view-{}", view.id)))
                .flex()
                .items_center()
                .gap_3()
                .px_1()
                .py(px(3.))
                .rounded(px(5.))
                .text_size(px(12.5))
                .when(listed, |row| {
                    row.cursor_pointer()
                        .hover(move |row| row.bg(colors.well.opacity(0.6)))
                        .on_click(cx.listener(move |this, _, _, cx| this.press(&press, cx)))
                })
                .when(!listed, |row| row.text_color(colors.muted))
                .child(
                    div()
                        .w(px(16.))
                        .font_family(self.mono())
                        .text_color(self.key_color())
                        .child(SharedString::from(digit)),
                )
                .child(div().flex_1().min_w_0().truncate().child(SharedString::from(view.title.clone())))
                .children(self.badge(view.unread))
                .child(div().flex().gap_2().children(keys))
                .into_any_element()
        });
        let rows: Vec<gpui::AnyElement> = rows.collect();
        self.section(
            "Views",
            Some("Enter opens the first; 1–9 the one numbered; e gives one another key".to_owned()),
            rows,
        )
    }

    fn settings_lines(one: &Installed) -> Vec<Line> {
        let start =
            if one.background { "with the window (it can tell of new things at once)" } else { "when it is opened" };
        let row = if one.pinned { "its own button there" } else { "only here, under ⊞" };
        let (agents, tone) = match one.agents {
            Agents::Draft => ("they read and draft; they never send".to_owned(), Tone::Plain),
            Agents::Send => {
                (format!("they may send: {} of {} this hour", one.sends.in_the_hour, one.agents_most), Tone::Wrong)
            }
        };
        let origin = match &one.origin {
            Origin::Source(source) => format!("the source {source}"),
            Origin::Program(program) => format!("the program {program}"),
            Origin::BuiltIn => String::new(),
        };
        vec![
            Line { label: "Starts", value: start.to_owned(), key: Some("b"), tone: Tone::Plain },
            Line { label: "Row of tabs", value: row.to_owned(), key: Some("t"), tone: Tone::Plain },
            Line {
                label: "A view's key",
                value: "choose a view, then press its new key".to_owned(),
                key: Some("e"),
                tone: Tone::Plain,
            },
            Line { label: "Agents", value: agents, key: Some("a"), tone },
            Line { label: "From", value: origin, key: None, tone: Tone::Plain },
        ]
    }

    fn offer_detail(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let offers = self.model.offers(&self.snapshot);
        let Some(offer) = offers.get(self.model.at(&self.snapshot)) else { return Vec::new() };
        let offered = &offer.offered;
        let mut parts = vec![self.detail_head(
            &model::initial(&offered.title),
            None,
            &offered.title,
            format!("{} {}", offered.name, offered.version),
        )];
        let button = match &offer.installed {
            Some(version) => self.button("enter", format!("Installed {version}"), Tone::Plain, cx),
            None => self.button("enter", "Install".to_owned(), Tone::Heed, cx),
        };
        parts.push(div().mt(px(14.)).flex().gap(px(6.)).child(button).into_any_element());
        if !offered.description.is_empty() {
            parts.push(
                div()
                    .mt(px(12.))
                    .text_size(px(13.))
                    .child(SharedString::from(offered.description.clone()))
                    .into_any_element(),
            );
        }
        let built = offered.builds.contains_key(&unifyterm_plugin::source::platform());
        let mut lines = Vec::new();
        if !offered.needs.is_empty() {
            lines.push(Line {
                label: "Needs",
                value: format!("{}, on the PATH", offered.needs.join(", ")),
                key: None,
                tone: Tone::Plain,
            });
        }
        lines.push(Line {
            label: "This system",
            value: if built {
                "built for it".to_owned()
            } else {
                "not built for it: the download will fail".to_owned()
            },
            key: None,
            tone: if built { Tone::Plain } else { Tone::Heed },
        });
        lines.push(Line { label: "From", value: offer.source.clone(), key: None, tone: Tone::Plain });
        if !offered.homepage.is_empty() {
            lines.push(Line { label: "Homepage", value: offered.homepage.clone(), key: None, tone: Tone::Plain });
        }
        parts.push(self.section("What its source says", None, self.lines(lines)));
        parts.push(self.note_box(RIGHTS.to_owned(), Tone::Heed));
        parts
    }

    fn source_detail(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let sources = self.model.sources(&self.snapshot);
        let Some(source) = sources.get(self.model.at(&self.snapshot)).map(|source| (*source).clone()) else {
            return vec![
                div()
                    .flex()
                    .gap(px(6.))
                    .child(self.button("a", "Add a source".to_owned(), Tone::Heed, cx))
                    .into_any_element(),
            ];
        };
        let default = source == unifyterm_plugin::source::DEFAULT;
        let mut parts = vec![
            div()
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(source.clone()))
                .into_any_element(),
        ];
        let mut buttons = vec![
            self.button("R", "Read again".to_owned(), Tone::Plain, cx),
            self.button("a", "Add a source".to_owned(), Tone::Plain, cx),
        ];
        if !default {
            buttons.push(self.button("x", "Take away".to_owned(), Tone::Wrong, cx));
        }
        parts.push(div().mt(px(14.)).flex().gap(px(6.)).children(buttons).into_any_element());
        match &self.snapshot.catalog {
            Catalog::Read { offers, unread } => {
                if let Some((_, why)) = unread.iter().find(|(kept, _)| *kept == source) {
                    parts.push(self.note_box(format!("Could not be read: {why}"), Tone::Wrong));
                }
                let titles: Vec<String> = offers
                    .iter()
                    .filter(|offer| offer.source == source)
                    .map(|offer| format!("{} {}", offer.offered.title, offer.offered.version))
                    .collect();
                if !titles.is_empty() {
                    parts.push(self.section(
                        "What it offers",
                        Some(format!("{} plugins", titles.len())),
                        vec![self.mono_box(titles)],
                    ));
                }
            }
            Catalog::NotRead | Catalog::Reading => parts.push(self.empty_line("Reading the sources…")),
        }
        if default {
            parts.push(self.note_box("The default source: it stays.".to_owned(), Tone::Plain));
        }
        parts
    }
}

impl PluginPanel {
    /// The head: the pages, each a tab (the installed one counts the later versions out), and the
    /// search, typed in INSERT.
    fn head(&self, cx: &mut Context<'_, Self>) -> gpui::Div {
        let colors = self.colors();
        let updates = self.snapshot.installed.iter().filter(|one| one.latest.is_some()).count();
        let pages = Page::ALL.map(|page| {
            let on = self.model.page == page;
            let count = match page {
                Page::Installed => self.snapshot.installed.len(),
                Page::Available => match &self.snapshot.catalog {
                    Catalog::Read { offers, .. } => offers.len(),
                    Catalog::NotRead | Catalog::Reading => 0,
                },
                Page::Sources => self.snapshot.sources.len(),
            };
            div()
                .id(SharedString::from(format!("page-tab-{}", page.name())))
                .flex()
                .items_center()
                .gap_1()
                .px(px(11.))
                .py(px(3.))
                .rounded(px(6.))
                .cursor_pointer()
                .text_color(if on { colors.ink } else { colors.muted })
                .when(on, |tab| tab.bg(colors.well))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let asked = this.model.go_to(page, &this.snapshot);
                    Self::asked(asked, cx);
                }))
                .child(page.name())
                .child(div().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(count.to_string())))
                .when(page == Page::Installed && updates > 0, |tab| {
                    tab.child(
                        div()
                            .text_size(px(11.))
                            .text_color(colors.waiting)
                            .child(SharedString::from(format!("↑{updates}"))),
                    )
                })
        });
        let typing = self.model.mode == Mode::Insert;
        let typed = format!("{}{}", self.model.query, self.composing);
        let shown = if typing {
            format!("/ {}▏", tail(&typed, SEARCH_SHOWN))
        } else if typed.is_empty() {
            "/ search names and views".to_owned()
        } else {
            // Room kept for what Esc does.
            format!("/ {}{CLEARS}", tail(&typed, SEARCH_SHOWN - CLEARS.chars().count()))
        };
        let search = div()
            .id("page-search")
            .relative()
            .ml_auto()
            .w(px(SEARCH_WIDTH))
            .overflow_hidden()
            .h(px(28.))
            .px(px(9.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(if typing { colors.accent } else { colors.edge })
            .bg(colors.well.opacity(0.5))
            .font_family(self.mono())
            .text_size(px(12.))
            .text_color(if typed.is_empty() && !typing { colors.muted } else { colors.ink })
            .cursor_text()
            .on_click(cx.listener(|this, _, _, cx| this.press("/", cx)))
            .child(SharedString::from(shown))
            // Where text typed, and an input method's list, go: NORMAL's letters come as text too.
            .child(look::input_spot(cx.entity(), self.focus.clone(), |panel: &mut Self, bounds| {
                panel.input_bounds = Some(bounds);
            }));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py(px(8.))
            .border_b_1()
            .border_color(colors.rule)
            .children(pages)
            .child(search)
    }

    /// What was said, a key being chosen, and what is being done in the background.
    fn said_line(&self) -> Option<gpui::Div> {
        let colors = self.colors();
        let choosing = self.model.choosing.as_ref().map(|choosing| match choosing {
            Choosing::View { name } => {
                let views = self
                    .snapshot
                    .installed
                    .iter()
                    .find(|one| &one.name == name)
                    .map_or_default(|one| {
                        one.listed()
                            .iter()
                            .enumerate()
                            .map(|(at, view)| format!("{} {}", at + 1, view.title))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    });
                format!("Which view of {name}? {views} · Esc: none")
            }
            Choosing::Key { name, view } => format!(
                "Press the new key of {name} › {view} (with Ctrl, Alt or Cmd, or F1–F12) · Backspace: no key · Esc: as it was"
            ),
        });
        let working = self.snapshot.working.values().cloned().collect::<Vec<_>>().join(" · ");
        let said = choosing.clone().or_else(|| self.model.said.clone());
        if said.is_none() && working.is_empty() {
            return None;
        }
        Some(
            div()
                .flex_none()
                .flex()
                .gap_4()
                .px_4()
                .py(px(5.))
                .border_t_1()
                .border_color(colors.rule)
                .text_size(px(12.))
                .children(said.map(|said| {
                    div()
                        .text_color(if choosing.is_some() { self.blue() } else { colors.ink })
                        .child(SharedString::from(said))
                }))
                .when(!working.is_empty(), |line| {
                    line.child(div().text_color(colors.waiting).child(SharedString::from(working)))
                }),
        )
    }

    /// The keys at the foot, for the page and the mode.
    fn hints(&self) -> Vec<(SharedString, SharedString)> {
        let pairs: &[(&str, &str)] = match (self.model.mode, self.model.page) {
            (Mode::Insert, _) => &[("Enter Esc", "done"), ("Backspace", "delete"), ("↑↓", "choose")],
            (_, Page::Installed) => &[
                ("Enter", "open"),
                ("1–9", "a view"),
                ("u", "update"),
                ("r", "start again"),
                ("x", "remove"),
                ("[ ]", "page"),
                ("/", "search"),
                ("q", "terminal"),
                ("?", "keys"),
            ],
            (_, Page::Available) => &[
                ("Enter", "install"),
                ("R", "read again"),
                ("[ ]", "page"),
                ("/", "search"),
                ("q", "terminal"),
                ("?", "keys"),
            ],
            (_, Page::Sources) => &[
                ("a", "add"),
                ("x", "take away"),
                ("R", "read again"),
                ("[ ]", "page"),
                ("q", "terminal"),
                ("?", "keys"),
            ],
        };
        pairs.iter().map(|(key, what)| (SharedString::from(*key), SharedString::from(*what))).collect()
    }

    /// The card of every key, over the page: any key puts it away.
    fn help_card(&self, cx: &mut Context<'_, Self>) -> Option<gpui::Stateful<gpui::Div>> {
        if self.model.help != Help::Shown {
            return None;
        }
        let colors = self.colors();
        let groups = HELP;
        let columns = groups.iter().map(|(title, keys)| {
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .min_w(px(220.))
                .child(
                    div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(colors.accent).child(*title),
                )
                .children(keys.iter().map(|(key, what)| {
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(12.))
                        .child(
                            div()
                                .w(px(HELP_KEY))
                                .flex_none()
                                .font_family(self.mono())
                                .text_color(self.key_color())
                                .child(*key),
                        )
                        .child(div().text_color(colors.ink).child(*what))
                }))
        });
        Some(
            div()
                .id("page-help")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.back.opacity(0.6))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.help = Help::Hidden;
                    cx.notify();
                }))
                .child(
                    div()
                        .max_w(px(900.))
                        .p_5()
                        .rounded(px(12.))
                        .bg(colors.panel)
                        .border_1()
                        .border_color(colors.edge)
                        .shadow_lg()
                        .flex()
                        .flex_wrap()
                        .gap_6()
                        .children(columns),
                ),
        )
    }
}

impl PluginPanel {
    /// The question asked before something is changed: what it is about, the facts that matter, a
    /// warning, and its two answers, each a button that does what its key does.
    fn sheet(&self, cx: &mut Context<'_, Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let colors = self.colors();
        let mono = self.mono();
        let sheet = self.model.question(&self.snapshot)?;
        let look = SheetLook::of(&sheet);
        let title = self.sheet_head(&look, &mono);
        let facts = look.asked.map(|asked| self.sheet_facts(asked));
        let boxed = look.boxed.clone().map(|text| {
            div()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(6.))
                .bg(colors.well)
                .font_family(mono.clone())
                .text_size(px(12.))
                .text_color(colors.ink)
                .child(SharedString::from(text))
        });
        let lines = look
            .lines
            .iter()
            .map(|line| div().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(line.clone())));
        let typing = look.typing.map(|text| {
            div()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(7.))
                .border_1()
                .border_color(self.blue().opacity(0.7))
                .bg(colors.well)
                .text_color(colors.ink)
                .child(SharedString::from(format!("{text}{}▏", self.composing)))
        });
        let warning = look.warning.map(|text| self.sheet_warning(text));
        let answers = div()
            .flex()
            .justify_end()
            .gap_2()
            .pt(px(2.))
            .child(self.answer_button(look.no.clone(), Weight::Quiet, &mono, cx))
            .child(self.answer_button(look.yes.clone(), look.weight, &mono, cx));
        Some(
            div()
                .id("plugin-page-sheet")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.back.opacity(0.6))
                .text_color(colors.ink)
                // A click beside the question answers no, as Esc does (what was downloaded goes).
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    let Ok(keys) = gpui::Keystroke::parse("escape") else { return };
                    let asked = this.model.key(&Stroke::of(&keys), None, &this.snapshot);
                    Self::asked(asked, cx);
                }))
                .child(
                    div()
                        .id("plugin-page-question")
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .w(px(SHEET_WIDTH))
                        .max_w(gpui::relative(0.94))
                        .p_5()
                        .rounded(px(12.))
                        .bg(colors.panel)
                        .border_1()
                        .border_color(colors.edge)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(title)
                        .children(facts)
                        .children(boxed)
                        .children(lines)
                        .children(typing)
                        .children(warning)
                        .child(answers),
                ),
        )
    }

    /// The question's head: the plugin's mark, the title and version, what its source says it is.
    fn sheet_head(&self, look: &SheetLook<'_>, mono: &SharedString) -> gpui::Div {
        let colors = self.colors();
        let mark = look.asked.map(|asked| self.icon(&asked.icon, asked.accent, 38.));
        let about = look.asked.map(|asked| asked.about.clone()).filter(|about| !about.is_empty());
        let version = look.version.clone().map(|version| {
            div()
                .flex_none()
                .px(px(6.))
                .rounded(px(4.))
                .bg(colors.well)
                .font_family(mono.clone())
                .text_size(px(11.5))
                .text_color(colors.muted)
                .child(SharedString::from(version))
        });
        let name = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.ink)
                    .child(SharedString::from(look.title.clone())),
            )
            .children(version);
        let words = div().flex_1().min_w_0().flex().flex_col().gap(px(1.)).child(name).children(
            about.map(|about| div().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(about))),
        );
        div().flex().items_center().gap(px(14.)).children(mark).child(words)
    }

    /// The facts that matter, a label beside each; those to heed in their color, after a dot.
    fn sheet_facts(&self, asked: &Asked) -> gpui::Div {
        let colors = self.colors();
        div().flex().flex_col().gap(px(7.)).pt(px(14.)).border_t_1().border_color(colors.rule).children(
            asked.facts.iter().map(|fact| {
                let heed = fact.tone == FactTone::Heed;
                let label = div()
                    .w(px(FACT_LABEL))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(if heed { colors.waiting } else { colors.muted })
                    .when(heed, |label| label.child(div().size(px(6.)).rounded_full().bg(colors.waiting)))
                    .child(fact.label);
                let value = div()
                    .flex_1()
                    .min_w_0()
                    .text_color(if heed { colors.waiting } else { colors.ink })
                    .child(SharedString::from(fact.value.clone()));
                div().flex().gap(px(14.)).text_size(px(12.5)).child(label).child(value)
            }),
        )
    }

    /// The warning: in a box of the color to heed, after a mark.
    fn sheet_warning(&self, text: &'static str) -> gpui::Div {
        let colors = self.colors();
        let mark = div()
            .flex_none()
            .mt(px(1.))
            .size(px(16.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.waiting)
            .text_color(colors.panel)
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .child("!");
        div()
            .flex()
            .items_start()
            .gap(px(10.))
            .px_3()
            .py(px(9.))
            .rounded(px(8.))
            .border_1()
            .border_color(colors.waiting.opacity(0.26))
            .bg(colors.waiting.opacity(0.09))
            .text_size(px(12.5))
            .child(mark)
            .child(div().flex_1().min_w_0().text_color(colors.ink).child(text))
    }

    /// An answer to the question: what it does, then its key; a click does what the key does.
    fn answer_button(
        &self,
        (key, label): (&'static str, String),
        weight: Weight,
        mono: &SharedString,
        cx: &mut Context<'_, Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = self.colors();
        let color = match weight {
            Weight::Go => self.blue(),
            Weight::Undoes => colors.wrong,
            Weight::Quiet => colors.edge,
        };
        let pressed = match key {
            "Esc" => "escape",
            "Enter" => "enter",
            _ => "y",
        };
        let quiet = weight == Weight::Quiet;
        div()
            .id(SharedString::from(format!("sheet-answer-{pressed}")))
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(14.))
            .pr(px(8.))
            .py(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(if quiet { colors.edge } else { color.opacity(0.6) })
            .when(!quiet, |button| button.bg(color.opacity(0.16)))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(if quiet { colors.muted } else { colors.ink })
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let Ok(keys) = gpui::Keystroke::parse(pressed) else { return };
                let typed = (pressed == "y").then_some(pressed);
                let asked = this.model.key(&Stroke::of(&keys), typed, &this.snapshot);
                Self::asked(asked, cx);
            }))
            .child(SharedString::from(label))
            .child(
                div()
                    .px(px(6.))
                    .rounded(px(4.))
                    .bg(if quiet { colors.well } else { color.opacity(0.3) })
                    .font_family(mono.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.5))
                    .text_color(if quiet { colors.muted } else { colors.ink })
                    .child(key),
            )
    }
}

impl gpui::EntityInputHandler for PluginPanel {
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

    fn replace_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.composing.clear();
        self.typed(text, cx);
    }

    /// What an input method is still composing shows in the search.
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

impl Render for PluginPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let width = f32::from(window.viewport_size().width);
        let list_width = (width * LIST_SHARE).clamp(LIST_NARROWEST, LIST_WIDEST);
        self.follow.choose((self.model.page, self.model.at(&self.snapshot)));
        let rows = match self.model.page {
            Page::Installed => self.installed_rows(cx),
            Page::Available => self.offer_rows(cx),
            Page::Sources => self.source_rows(cx),
        };
        let detail = self.detail(cx);
        let place = format!("[{}]", self.model.page.name());
        div()
            .id("plugin-page")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .when(self.settings.backdrop == Backdrop::Color, |page| {
                page.bg(crate::seen_through(theme.background, theme.opacity))
            })
            .text_color(colors.ink)
            // The plugins' text (their titles, icons, descriptions) in the settings' font, as in their views.
            .font(crate::terminal::font_of(&self.settings.config.font, FontWeight::NORMAL, gpui::FontStyle::Normal))
            .text_size(px(13.))
            .child(self.head(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("plugin-page-rows")
                            .track_scroll(self.follow.scroll())
                            .w(px(list_width))
                            .flex_none()
                            .border_r_1()
                            .border_color(colors.rule)
                            .overflow_y_scroll()
                            .py_1()
                            .children(rows),
                    )
                    .child(
                        div()
                            .id("plugin-page-detail")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .px_5()
                            .py_4()
                            .children(detail),
                    ),
            )
            .children(self.said_line())
            .child(look::foot_line(theme, self.model.mode, place, None, &self.hints()))
            .children(self.help_card(cx))
            .children(self.sheet(cx))
    }
}

/// The search box's width, and how many characters of what is typed it shows: the last.
const SEARCH_WIDTH: f32 = 300.;
const SEARCH_SHOWN: usize = 30;
/// Said after a search kept in NORMAL.
const CLEARS: &str = "   Esc clears";

/// The last `most` characters of `text`, after an ellipsis when some go.
fn tail(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(count - most + 1).collect();
    format!("…{kept}")
}

/// The width of a key on the card of every key.
const HELP_KEY: f32 = 100.;

/// The card of every key: each group, its keys and what they do.
const HELP: [(&str, &[(&str, &str)]); 5] = [
    (
        "Everywhere (NORMAL)",
        &[
            ("j k ↑ ↓", "choose"),
            ("g G", "the first, the last"),
            ("[ ] Tab", "another page"),
            ("/ i", "search (INSERT)"),
            ("Esc", "clear the search"),
            ("q", "back to the terminal"),
            ("?", "these keys"),
        ],
    ),
    (
        "Search (INSERT)",
        &[("letters", "in order: gh finds github"), ("Backspace", "delete one"), ("Enter Esc", "back to NORMAL")],
    ),
    (
        "Installed",
        &[
            ("Enter, click", "open"),
            ("1–9", "open that view"),
            ("right click", "choose only"),
            ("u", "update"),
            ("U", "update all"),
            ("r", "start again, or start"),
            ("x", "remove (asks)"),
        ],
    ),
    (
        "Installed: settings",
        &[
            ("b", "start with the window, or when opened"),
            ("t", "own button in the row of tabs"),
            ("e", "a view's key"),
            ("a", "agents may send (asks)"),
        ],
    ),
    (
        "Available, Sources",
        &[
            ("Enter", "install (asks)"),
            ("R", "read the sources again"),
            ("a", "add a source"),
            ("x", "take a source away"),
        ],
    ),
];

/// What the question before an install warns of.
const RIGHTS: &str = "A plugin is a program that runs with your rights. Its sha256 is the one its source gives.";

/// The width of the question, and of its facts' labels.
const SHEET_WIDTH: f32 = 560.;
const FACT_LABEL: f32 = 84.;

/// How an answer looks: the one that goes on (blue), the one that takes something away (red), or
/// the one that leaves things as they are. The theme's accent is not used: it is red in some themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weight {
    Go,
    Undoes,
    Quiet,
}

/// What a question shows: drawn the same way for every question.
struct SheetLook<'a> {
    /// The plugin it is about, when it said hello (an install, an update).
    asked: Option<&'a Asked>,
    title: String,
    version: Option<String>,
    /// Words shown as they are, in a box (a source's address).
    boxed: Option<String>,
    lines: Vec<String>,
    /// What is being typed (a source's address).
    typing: Option<&'a str>,
    warning: Option<&'static str>,
    yes: (&'static str, String),
    weight: Weight,
    no: (&'static str, String),
}

impl<'a> SheetLook<'a> {
    fn of(sheet: &'a Sheet) -> Self {
        let plain =
            |title: String, lines: Vec<&str>, yes: (&'static str, &str), weight, no: (&'static str, &str)| Self {
                asked: None,
                title,
                version: None,
                boxed: None,
                lines: lines.into_iter().map(str::to_owned).collect(),
                typing: None,
                warning: None,
                yes: (yes.0, yes.1.to_owned()),
                weight,
                no: (no.0, no.1.to_owned()),
            };
        match sheet {
            Sheet::Install { asked, .. } => Self {
                asked: Some(asked),
                version: Some(asked.version.clone()),
                warning: Some(RIGHTS),
                ..plain(format!("Install {}", asked.title), vec![], ("Y", "Install"), Weight::Go, ("Esc", "Not now"))
            },
            Sheet::Update { from, asked, .. } => Self {
                asked: Some(asked),
                version: Some(format!("{from} → {}", asked.version)),
                ..plain(
                    format!("Update {}", asked.title),
                    vec![],
                    ("Y", "Update"),
                    Weight::Go,
                    ("Esc", &format!("Stay at {from}")),
                )
            },
            Sheet::UpdateAll { updates } => {
                let each: Vec<String> =
                    updates.iter().map(|update| format!("{} {} → {}", update.title, update.from, update.to)).collect();
                Self {
                    boxed: Some(each.join("\n")),
                    ..plain(
                        format!("Update {} plugins", updates.len()),
                        vec![UPDATE_ALL],
                        ("Y", "Update all"),
                        Weight::Go,
                        ("Esc", "Not now"),
                    )
                }
            }
            Sheet::Held(held) => Self::held(held),
            Sheet::Remove { name } => plain(
                format!("Remove {name}?"),
                vec![
                    "Its settings, its secrets, what it keeps in the data directory, and its program from a source go with it.",
                ],
                ("Y", "Remove"),
                Weight::Undoes,
                ("Esc", "Keep"),
            ),
            Sheet::AllowSending { title, most, .. } => Self {
                lines: vec![format!(
                    "Agents get its tools that send, {most} sends an hour at most (agents_most); each is written down and told of. Until now they only read and draft."
                )],
                warning: Some("What an agent sends goes out at once, in your name: no one looks at it first."),
                ..plain(
                    format!("Let agents send through {title}?"),
                    vec![],
                    ("Y", "Let them send"),
                    Weight::Undoes,
                    ("Esc", "Drafts only"),
                )
            },
            Sheet::RemoveSource { source } => Self {
                boxed: Some(source.clone()),
                ..plain(
                    "Take this source away?".to_owned(),
                    vec!["The plugins installed from it stay; they are no longer updated from it."],
                    ("Y", "Take away"),
                    Weight::Undoes,
                    ("Esc", "Keep"),
                )
            },
            Sheet::AddSource { text } => Self {
                typing: Some(text),
                warning: Some(ADD_SOURCE),
                ..plain(
                    "Add a source".to_owned(),
                    vec![SOURCE_ADDRESS],
                    ("Enter", "Add"),
                    Weight::Go,
                    ("Esc", "Not now"),
                )
            },
        }
    }
}

impl<'a> SheetLook<'a> {
    /// An install or update held: downloaded, and not what was said yes to.
    fn held(held: &'a model::Held) -> Self {
        let (title, version, yes, no) = match &held.from {
            Some(from) => (
                format!("Look before updating {}", held.asked.title),
                format!("{from} → {}", held.asked.version),
                "Update",
                format!("Stay at {from}"),
            ),
            None => (
                format!("Look before installing {}", held.asked.title),
                held.asked.version.clone(),
                "Install",
                "Not now".to_owned(),
            ),
        };
        Self {
            asked: Some(&held.asked),
            title,
            version: Some(version),
            boxed: None,
            lines: vec!["It was downloaded, and it is not what was said yes to: see the marked lines.".to_owned()],
            typing: None,
            warning: Some(RIGHTS),
            yes: ("Y", yes.to_owned()),
            weight: Weight::Go,
            no: ("Esc", no),
        }
    }
}

/// What the question before updating every plugin says of what happens.
const UPDATE_ALL: &str = "Each is downloaded, checked and greeted in the background, then let in; one that is not what its source says is asked again.";
/// What the question before a source is added warns of, and what it takes.
const ADD_SOURCE: &str = "The plugins a source offers are programs that run with your rights: add only one you trust.";
const SOURCE_ADDRESS: &str = "A GitHub repository (OWNER/REPO, its plugins.json) or an https:// address.";

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_search_shows_its_end_where_the_caret_is() {
        assert_eq!(super::tail("feishu", 6), "feishu", "as long as it may be: all of it");
        assert_eq!(super::tail("", 3), "");
        assert_eq!(super::tail("abcdefgh", 4), "…fgh", "the ellipsis is one of the four");
        assert_eq!(super::tail("飞书消息日程", 3), "…日程", "counted in characters");
    }
}

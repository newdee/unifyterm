//! The plugins' panel (`docs/plan-plugins.md`, the plugins' panel): `keys.plugins`, or the
//! plugins' button in the row of tabs, shows it over the terminal. Three pages: every view to open,
//! the plugins installed, those the sources offer. What it holds and does is in [`model`]; here it
//! is drawn and given keys, and what it asks goes to the window ([`PanelEvent`]).

pub(crate) mod model;

use std::fmt::Write as _;
use std::sync::Arc;

use gpui::{
    Context, EventEmitter, FocusHandle, FontWeight, Hsla, KeyDownEvent, SharedString, Window, div, prelude::*, px,
};

use crate::inbox::look::Colors;
use crate::terminal::Settings;
use model::{Ask, Catalog, Choosing, Health, KeyMark, Mark, Origin, Page, Panel, Sheet, Snapshot, Stroke};

/// The panel's width, at most, in pixels.
const WIDTH: f32 = 640.;

/// What the panel tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PanelEvent {
    Ask(Ask),
}

/// The plugins' panel.
pub(crate) struct PluginPanel {
    pub(crate) focus: FocusHandle,
    settings: Arc<Settings>,
    pub(crate) model: Panel,
    snapshot: Snapshot,
    /// What an input method is still composing, and where it shows its list.
    composing: String,
    input_bounds: Option<gpui::Bounds<gpui::Pixels>>,
}

impl EventEmitter<PanelEvent> for PluginPanel {}

impl PluginPanel {
    pub(crate) fn new(settings: Arc<Settings>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            settings,
            model: Panel::default(),
            snapshot: Snapshot::default(),
            composing: String::new(),
            input_bounds: None,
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

    /// What is being done in the background; none: nothing.
    pub(crate) fn busy(&mut self, busy: Option<String>, cx: &mut Context<'_, Self>) {
        self.model.busy = busy;
        cx.notify();
    }

    /// Says `text` at the panel's foot.
    pub(crate) fn say(&mut self, text: String, cx: &mut Context<'_, Self>) {
        self.model.said = Some(text);
        cx.notify();
    }

    /// Asks `sheet` before anything is changed.
    pub(crate) fn ask(&mut self, sheet: Sheet, cx: &mut Context<'_, Self>) {
        self.model.sheet = Some(sheet);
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
        let held = keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform;
        let stroke = Stroke::of(keys);
        let text = keys.key_char.as_deref().is_some_and(|text| !text.chars().any(char::is_control));
        if text && !held {
            return;
        }
        // The panel's own key, and the window's, still reach the window while a key is not being
        // chosen: Ctrl-Shift-P closes the panel again.
        let add_source = keys.modifiers.alt && !keys.modifiers.control && keys.key == "a";
        if self.model.choosing.is_none() && self.model.sheet.is_none() && held && !add_source {
            return;
        }
        let asked = self.model.key(&stroke, None, &self.snapshot);
        cx.stop_propagation();
        Self::asked(asked, cx);
    }

    /// Text typed: each character as a key of its own, with the character typed.
    fn typed(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        for character in text.chars().filter(|character| !character.is_control()) {
            let typed = character.to_string();
            let stroke = Stroke {
                key: typed.to_lowercase(),
                chord: typed.to_lowercase(),
                shift: false,
                alt: false,
                plain: true,
            };
            let asked = self.model.key(&stroke, Some(&typed), &self.snapshot);
            Self::asked(asked, cx);
        }
    }
}

/// A health as the panel says it, and its color.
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
            Mark::Plugin | Mark::Window => None,
        };
        div().flex().items_center().gap_1().child(chip).children(
            note.map(|(text, color)| div().text_size(px(10.5)).text_color(color).child(SharedString::from(text))),
        )
    }

    fn icon(&self, icon: &str, accent: Option<unifyterm_plugin::types::Color>) -> gpui::Div {
        let theme = &self.settings.theme;
        let colors = self.colors();
        let color = crate::accent_of(accent, theme).unwrap_or(colors.ink);
        div()
            .flex_none()
            .w(px(30.))
            .h(px(24.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(color.opacity(0.18))
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(12.5))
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

    /// A row of a page, pressed when the cursor is on it (`at` counted down the page).
    fn row(&self, name: &'static str, at: usize) -> gpui::Stateful<gpui::Div> {
        let colors = self.colors();
        let chosen = at == self.model.cursor;
        div()
            .id((name, at))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py(px(5.))
            .rounded(px(7.))
            .cursor_pointer()
            .when(chosen, |row| row.bg(colors.well))
    }

    fn open_page(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let colors = self.colors();
        let places = self.model.places(&self.snapshot.places);
        if places.is_empty() {
            let text = if self.model.query.is_empty() {
                "Nothing to open yet: Tab to the install page to add a plugin.".to_owned()
            } else {
                format!("Nothing called \"{}\": Tab to the install page to look in the sources.", self.model.query)
            };
            return vec![empty(text, &colors).into_any_element()];
        }
        places
            .iter()
            .enumerate()
            .map(|(at, place)| {
                let number = if self.model.query.is_empty() && at < 9 { (at + 1).to_string() } else { String::new() };
                let (health, health_color) = health_text(&place.health, &colors);
                let target = place.target.clone();
                self.row("panel-open", at)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.cursor = at;
                        cx.emit(PanelEvent::Ask(Ask::Open(target.clone())));
                    }))
                    .child(
                        div().w(px(14.)).text_size(px(11.)).text_color(colors.muted).child(SharedString::from(number)),
                    )
                    .child(self.icon(&place.icon, place.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap_2()
                            .child(div().truncate().child(SharedString::from(place.title.clone())))
                            .children((!place.view_title.is_empty()).then(|| {
                                div()
                                    .truncate()
                                    .text_color(colors.muted)
                                    .child(SharedString::from(format!("› {}", place.view_title)))
                            })),
                    )
                    .child(div().flex().gap_2().children(place.keys.iter().map(|mark| self.key_chip(mark))))
                    .child(
                        div()
                            .w(px(104.))
                            .text_size(px(11.5))
                            .text_color(health_color)
                            .child(SharedString::from(health)),
                    )
                    .child(div().w(px(26.)).flex().justify_end().children(self.badge(place.unread)))
                    .into_any_element()
            })
            .collect()
    }

    fn installed_page(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let colors = self.colors();
        if self.snapshot.installed.is_empty() {
            return vec![
                empty("No plugin in the settings yet: Tab to the install page.".to_owned(), &colors).into_any_element(),
            ];
        }
        self.snapshot
            .installed
            .iter()
            .enumerate()
            .map(|(at, one)| {
                let (health, health_color) = health_text(&one.health, &colors);
                let origin = match &one.origin {
                    Origin::Source(source) => format!("from {source}"),
                    Origin::Program(program) => format!("program {program}"),
                };
                let mut facts: Vec<(String, Hsla)> = vec![(origin, colors.muted)];
                if let Some(latest) = &one.latest {
                    facts.push((format!("{latest} is out"), colors.waiting));
                }
                if one.agents == unifyterm_config::Agents::Send {
                    facts.push(("agents may send".to_owned(), colors.wrong));
                }
                if one.pinned {
                    facts.push(("in the row of tabs".to_owned(), self.blue()));
                }
                let start = if one.background { "starts with the window" } else { "starts when opened" };
                facts.push((start.to_owned(), colors.muted));
                let views = one.views.iter().map(|(_, title, keys)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(11.5))
                        .text_color(colors.muted)
                        .child(SharedString::from(title.clone()))
                        .children(if keys.is_empty() {
                            vec![div().text_color(colors.muted).child("no key")]
                        } else {
                            keys.iter().map(|mark| self.key_chip(mark)).collect()
                        })
                });
                self.row("panel-installed", at)
                    .items_start()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.cursor = at;
                        cx.notify();
                    }))
                    .child(self.icon(&one.icon, one.accent))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(SharedString::from(one.title.clone())),
                                    )
                                    .children(one.version.clone().map(|version| {
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(colors.muted)
                                            .child(SharedString::from(version))
                                    })),
                            )
                            .child(
                                div().flex().flex_wrap().gap_x_3().text_size(px(11.5)).children(
                                    facts
                                        .into_iter()
                                        .map(|(text, color)| div().text_color(color).child(SharedString::from(text))),
                                ),
                            )
                            .child(div().flex().flex_wrap().gap_x_3().children(views)),
                    )
                    .child(
                        div()
                            .w(px(104.))
                            .text_size(px(11.5))
                            .text_color(health_color)
                            .child(SharedString::from(health)),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn install_page(&self, cx: &mut Context<'_, Self>) -> Vec<gpui::AnyElement> {
        let colors = self.colors();
        let mut rows: Vec<gpui::AnyElement> = vec![group("Sources", &colors).into_any_element()];
        for (at, source) in self.snapshot.sources.iter().enumerate() {
            let default = source == unifyterm_plugin::source::DEFAULT;
            rows.push(
                self.row("panel-source", at)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.cursor = at;
                        cx.notify();
                    }))
                    .child(div().flex_1().truncate().text_size(px(12.5)).child(SharedString::from(source.clone())))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if default { self.blue() } else { colors.muted })
                            .child(if default { "default" } else { "x takes it away" }),
                    )
                    .into_any_element(),
            );
        }
        if self.snapshot.sources.is_empty() {
            rows.push(empty("No source: Alt-A adds one.".to_owned(), &colors).into_any_element());
        }
        rows.push(group("Plugins the sources offer (those not installed first)", &colors).into_any_element());
        let sources = self.snapshot.sources.len();
        match &self.snapshot.catalog {
            Catalog::NotRead | Catalog::Reading => {
                rows.push(empty("Reading the sources…".to_owned(), &colors).into_any_element());
            }
            Catalog::Read { offers, unread } => {
                for (source, why) in unread {
                    rows.push(
                        div()
                            .px_2()
                            .text_size(px(11.5))
                            .text_color(colors.wrong)
                            .child(SharedString::from(format!("{source}: {why}")))
                            .into_any_element(),
                    );
                }
                let shown = model::offered(offers, &self.model.query);
                if shown.is_empty() {
                    rows.push(empty("Nothing found in the sources.".to_owned(), &colors).into_any_element());
                }
                for (index, offer) in shown.into_iter().enumerate() {
                    let at = sources + index;
                    let built = offer.offered.builds.contains_key(&unifyterm_plugin::source::platform());
                    let mut line = offer.offered.description.clone();
                    if !offer.offered.needs.is_empty() {
                        let _ = write!(line, " · needs {}", offer.offered.needs.join(", "));
                    }
                    if !built {
                        line.push_str(" · not built for this system");
                    }
                    let state = match &offer.installed {
                        Some(version) => format!("installed {version}"),
                        None => String::new(),
                    };
                    rows.push(
                        self.row("panel-offer", at)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.model.cursor = at;
                                cx.notify();
                            }))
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
                                                    .text_color(colors.muted)
                                                    .child(SharedString::from(offer.offered.version.clone())),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.5))
                                            .text_color(colors.muted)
                                            .child(SharedString::from(line)),
                                    ),
                            )
                            .child(div().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(state)))
                            .into_any_element(),
                    );
                }
            }
        }
        rows
    }

    /// The question asked before something is changed, over the panel.
    fn sheet(&self) -> Option<gpui::Div> {
        let colors = self.colors();
        let sheet = self.model.sheet.as_ref()?;
        let (title, lines, warning, keys): (String, Vec<String>, Option<&str>, &str) = match sheet {
            Sheet::Install { asked, .. } => (
                format!("Install {} {}?", asked.title, asked.version),
                asked.lines.clone(),
                Some("A plugin is a program that runs with your rights. Its sha256 is the one its source gives."),
                "y install · n or Esc not",
            ),
            Sheet::Update { name, from, asked } => (
                format!("Update {name} from {from} to {}?", asked.version),
                asked.lines.clone(),
                None,
                "y update · n or Esc stay",
            ),
            Sheet::Remove { name } => (
                format!("Remove {name}?"),
                vec![
                    "Its settings, its secrets, what it keeps in the data directory, and its program from a source."
                        .to_owned(),
                ],
                None,
                "y remove · n or Esc keep",
            ),
            Sheet::RemoveSource { source } => (
                format!("Take away the source {source}?"),
                vec!["The plugins installed from it stay; they are no longer updated from it.".to_owned()],
                None,
                "y take away · n or Esc keep",
            ),
            Sheet::AddSource { text } => (
                "Add a source".to_owned(),
                vec![
                    "A GitHub repository (OWNER/REPO, its plugins.json) or an https:// address.".to_owned(),
                    format!("› {text}▏"),
                ],
                Some("The plugins a source offers are programs that run with your rights: add only one you trust."),
                "Enter add · Esc not",
            ),
        };
        Some(
            div().absolute().inset_0().flex().items_center().justify_center().bg(colors.back.opacity(0.6)).child(
                div()
                    .w(px(520.))
                    .max_w_full()
                    .p_4()
                    .rounded(px(10.))
                    .bg(colors.panel)
                    .border_1()
                    .border_color(colors.edge)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title)))
                    .children(
                        lines.into_iter().map(|line| {
                            div().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(line))
                        }),
                    )
                    .children(warning.map(|text| div().text_size(px(12.5)).text_color(colors.waiting).child(text)))
                    .child(div().flex().justify_end().text_size(px(11.5)).text_color(colors.muted).child(keys)),
            ),
        )
    }

    /// The panel's foot: what the keys do here, or what was said, or what is being done.
    fn foot(&self) -> gpui::Div {
        let colors = self.colors();
        let (text, color) = if let Some(busy) = &self.model.busy {
            (busy.clone(), colors.waiting)
        } else if let Some(choosing) = &self.model.choosing {
            let text = match choosing {
                Choosing::View { name } => {
                    let views = self
                        .snapshot
                        .installed
                        .iter()
                        .find(|one| &one.name == name)
                        .map(|one| {
                            one.views
                                .iter()
                                .enumerate()
                                .map(|(at, (_, title, _))| format!("{} {title}", at + 1))
                                .collect::<Vec<_>>()
                                .join(" · ")
                        })
                        .unwrap_or_default();
                    format!("Which view of {name}? {views} · Esc not")
                }
                Choosing::Key { name, view } => {
                    format!(
                        "Press the new key of {name} › {view} (with Ctrl, Alt or Cmd, or F1–F12) · Backspace none · Esc not"
                    )
                }
            };
            (text, self.blue())
        } else if let Some(said) = &self.model.said {
            (said.clone(), colors.ink)
        } else {
            let keys = match self.model.page {
                Page::Open => "↑↓ choose · Enter open · 1–9 open · Tab installed · Esc close",
                Page::Installed => {
                    "Enter open · t row of tabs · c check · u update · b start · k key · x remove · Tab install"
                }
                Page::Install => "↑↓ choose · Enter install · Alt-A add a source · x take a source away · Tab open",
            };
            (keys.to_owned(), colors.muted)
        };
        div()
            .px_3()
            .py(px(6.))
            .border_t_1()
            .border_color(colors.rule)
            .text_size(px(11.5))
            .text_color(color)
            .child(SharedString::from(text))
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

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<std::ops::Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<'_, Self>) {}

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

fn empty(text: String, colors: &Colors) -> gpui::Div {
    div().px_3().py_4().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(text))
}

fn group(text: &str, colors: &Colors) -> gpui::Div {
    div().px_2().pt_2().pb_1().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(text.to_owned()))
}

impl Render for PluginPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = self.colors();
        let updates = self.snapshot.installed.iter().filter(|one| one.latest.is_some()).count();
        let tabs =
            [(Page::Open, "Open"), (Page::Installed, "Installed"), (Page::Install, "Install")].map(|(page, name)| {
                let on = self.model.page == page;
                // The installed page counts the plugins with a later version out.
                let count = (page == Page::Installed && updates > 0)
                    .then(|| div().text_color(colors.waiting).child(SharedString::from(format!("· {updates}"))));
                div()
                    .id(SharedString::from(format!("panel-page-{name}")))
                    .flex()
                    .gap_1()
                    .px_3()
                    .pb(px(6.))
                    .cursor_pointer()
                    .text_color(if on { colors.ink } else { colors.muted })
                    .when(on, |tab| tab.border_b_2().border_color(colors.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.page = page;
                        (this.model.cursor, this.model.said) = (0, None);
                        this.model.query.clear();
                        if page == Page::Install && this.snapshot.catalog == Catalog::NotRead {
                            cx.emit(PanelEvent::Ask(Ask::ReadCatalog));
                        }
                        cx.notify();
                    }))
                    .child(name)
                    .children(count)
            });
        let search = (self.model.page != Page::Installed).then(|| {
            let placeholder =
                if self.model.page == Page::Open { "Which view? Type a name" } else { "Look in the sources" };
            let typed = format!("{}{}", self.model.query, self.composing);
            let shown = if typed.is_empty() { placeholder.to_owned() } else { format!("{typed}▏") };
            div()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(colors.rule)
                .text_color(if typed.is_empty() { colors.muted } else { colors.ink })
                .child(SharedString::from(format!("› {shown}")))
        });
        let rows = match self.model.page {
            Page::Open => self.open_page(cx),
            Page::Installed => self.installed_page(cx),
            Page::Install => self.install_page(cx),
        };
        div()
            .id("plugin-panel-scrim")
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(28.))
            .bg(colors.back.opacity(0.5))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Ask(Ask::Close))))
            .child(
                div()
                    .id("plugin-panel")
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key_down))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .relative()
                    .w(px(WIDTH))
                    .max_w(gpui::relative(0.94))
                    .max_h(gpui::relative(0.86))
                    .flex()
                    .flex_col()
                    .rounded(px(10.))
                    .bg(colors.panel)
                    .border_1()
                    .border_color(colors.edge)
                    .shadow_lg()
                    .text_color(colors.ink)
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap_1()
                            .px_2()
                            .pt_2()
                            .border_b_1()
                            .border_color(colors.rule)
                            .children(tabs),
                    )
                    .children(search)
                    .child(div().id("plugin-panel-rows").flex_1().min_h_0().overflow_y_scroll().p_1().children(rows))
                    .child(self.foot())
                    // Where text typed, and an input method's list, go.
                    .child(crate::inbox::look::input_spot(
                        cx.entity(),
                        self.focus.clone(),
                        |panel: &mut Self, bounds| {
                            panel.input_bounds = Some(bounds);
                        },
                    )),
            )
            .children(self.sheet())
    }
}

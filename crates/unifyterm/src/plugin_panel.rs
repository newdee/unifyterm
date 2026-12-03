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
use model::{
    Ask, Asked, Catalog, Choosing, FactTone, Health, KeyMark, Mark, Origin, Page, Panel, Sheet, Snapshot, Stroke,
};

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

    /// Says `text` at the panel's foot.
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
        let held = keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform;
        let stroke = Stroke::of(keys);
        if crate::inbox::keys::types_text(keys) {
            return;
        }
        // The panel's own key, and the window's, still reach the window while a key is not being
        // chosen: Ctrl-Shift-P closes the panel again.
        let add_source = keys.modifiers.alt && !keys.modifiers.control && keys.key == "a";
        if self.model.choosing.is_none() && self.model.question(&self.snapshot).is_none() && held && !add_source {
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
                if let Some(busy) = self.snapshot.plugin_busy(&one.name) {
                    facts.push((busy, colors.waiting));
                } else if let Some(why) = self.snapshot.failed.get(&one.name) {
                    facts.push((format!("failed: {why}"), colors.wrong));
                } else if let Some(latest) = &one.latest {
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
                    rows.push(self.offer_row(offer, sources + index, cx));
                }
            }
        }
        rows
    }

    /// A plugin a source offers: its title, version and what it is; then whether it is installed,
    /// or what is being done to it.
    fn offer_row(&self, offer: &model::Offer, at: usize, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let colors = self.colors();
        let built = offer.offered.builds.contains_key(&unifyterm_plugin::source::platform());
        let mut line = offer.offered.description.clone();
        if !offer.offered.needs.is_empty() {
            let _ = write!(line, " · needs {}", offer.offered.needs.join(", "));
        }
        if !built {
            line.push_str(" · not built for this system");
        }
        let name = &offer.offered.name;
        let (state, state_color) =
            match (self.snapshot.plugin_busy(name), self.snapshot.failed.get(name), &offer.installed) {
                (Some(busy), _, _) => (busy, colors.waiting),
                (None, Some(why), _) => (format!("failed: {why}"), colors.wrong),
                (None, None, Some(version)) => (format!("installed {version}"), colors.muted),
                (None, None, None) => (String::new(), colors.muted),
            };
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
                        div().truncate().text_size(px(11.5)).text_color(colors.muted).child(SharedString::from(line)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(220.))
                    .truncate()
                    .text_size(px(11.))
                    .text_color(state_color)
                    .child(SharedString::from(state)),
            )
            .into_any_element()
    }

    /// The question asked before something is changed, over the panel.
    /// The question asked before something is changed: what it is about, the facts that matter, a
    /// warning, and its two answers, each a button that does what its key does.
    fn sheet(&self, cx: &mut Context<'_, Self>) -> Option<gpui::Stateful<gpui::Div>> {
        let colors = self.colors();
        let mono = SharedString::from(self.settings.config.font.family.clone());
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
                .child(SharedString::from(format!("{text}▏")))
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
                .id("plugin-panel-sheet")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(colors.back.opacity(0.6))
                .text_color(colors.ink)
                // A click beside the question answers no, as Esc does (what was downloaded goes); a
                // click on it is its own (it does not reach the panel, which a click beside closes).
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    let Ok(keys) = gpui::Keystroke::parse("escape") else { return };
                    let asked = this.model.key(&Stroke::of(&keys), None, &this.snapshot);
                    Self::asked(asked, cx);
                }))
                .child(
                    div()
                        .id("plugin-panel-question")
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
        let mark = look.asked.map(|asked| {
            let color = crate::accent_of(asked.accent, &self.settings.theme).unwrap_or(colors.ink);
            div()
                .flex_none()
                .size(px(38.))
                .rounded(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .bg(color.opacity(0.17))
                .text_color(color)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(15.))
                .child(SharedString::from(asked.icon.clone()))
        });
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

    /// The panel's pages, each a tab: the installed one counts the plugins with a later version out.
    fn page_tabs(&self, cx: &mut Context<'_, Self>) -> [gpui::Stateful<gpui::Div>; 3] {
        let colors = self.colors();
        let updates = self.snapshot.installed.iter().filter(|one| one.latest.is_some()).count();
        [(Page::Open, "Open"), (Page::Installed, "Installed"), (Page::Install, "Install")].map(|(page, name)| {
            let on = self.model.page == page;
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
        })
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
    /// The panel's foot: what the keys do here, or what was said; under it, what is being done in
    /// the background, each thing apart.
    fn foot(&self) -> gpui::Div {
        let colors = self.colors();
        let (text, color) = if let Some(choosing) = &self.model.choosing {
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
        let working = self.snapshot.working.values().cloned().collect::<Vec<_>>().join(" · ");
        div()
            .px_3()
            .py(px(6.))
            .border_t_1()
            .border_color(colors.rule)
            .text_size(px(11.5))
            .text_color(color)
            .child(SharedString::from(text))
            .children(
                (!working.is_empty()).then(|| div().text_color(colors.waiting).child(SharedString::from(working))),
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
        let tabs = self.page_tabs(cx);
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
            // The keys go to the root of all the panel draws, so that a click on the question (put
            // beside the panel, over it) keeps them, as a click on the panel does.
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            // What is under the panel (the terminal) gets no click while it shows: one would take
            // the keys.
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(28.))
            .bg(colors.back.opacity(0.5))
            // The root of all the panel draws (the question too): its words' color and size.
            .text_color(colors.ink)
            .text_size(px(13.))
            // A click beside the panel closes it: on a layer of its own behind the panel, not on
            // the root, which has the keys (GPUI clicks an element that has the keys on Enter).
            .child(
                div()
                    .id("plugin-panel-beside")
                    .absolute()
                    .inset_0()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Ask(Ask::Close)))),
            )
            .child(
                div()
                    .id("plugin-panel")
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
            .children(self.sheet(cx))
    }
}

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
            Sheet::Held(held) => {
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
                    version: Some(version),
                    warning: Some(RIGHTS),
                    ..plain(
                        title,
                        vec!["It was downloaded, and it is not what was said yes to: see the marked lines."],
                        ("Y", yes),
                        Weight::Go,
                        ("Esc", &no),
                    )
                }
            }
            Sheet::Remove { name } => plain(
                format!("Remove {name}?"),
                vec![
                    "Its settings, its secrets, what it keeps in the data directory, and its program from a source go with it.",
                ],
                ("Y", "Remove"),
                Weight::Undoes,
                ("Esc", "Keep"),
            ),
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
                warning: Some(
                    "The plugins a source offers are programs that run with your rights: add only one you trust.",
                ),
                ..plain(
                    "Add a source".to_owned(),
                    vec!["A GitHub repository (OWNER/REPO, its plugins.json) or an https:// address."],
                    ("Enter", "Add"),
                    Weight::Go,
                    ("Esc", "Not now"),
                )
            },
        }
    }
}

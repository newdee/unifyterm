//! The plugins' column at the terminal's right (`docs/plan-plugins.md`, `side`): each running
//! plugin's views that say `place: "side"` (new messages, a build's state), their items in short
//! rows, while the terminal is used. `keys.side` shows it and goes to it; `j`/`k` choose, Enter
//! opens the plugin's whole view at the item, `q` goes back (Esc does not, as in a view). Nothing
//! here sends anything.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use std::time::Instant;

use gpui::{Context, EventEmitter, FocusHandle, FontWeight, KeyDownEvent, SharedString, Window, div, prelude::*, px};
use unifyterm_plugin::manifest::{Column, Place, ViewKind, YKind};
use unifyterm_plugin::runtime::{Answer, Ask, Request};
use unifyterm_plugin::types::{Color, ItemsListParams, Millis, RowTone, Tag};

use crate::follow::{Follow, Reach};
use crate::inbox::keys::Key;
use crate::inbox::look::{self, Colors};
use crate::plugins::{Plugins, State};
use crate::terminal::Settings;
use crate::{seen_through, solid};

/// The column's width, in pixels.
pub(crate) const WIDTH: f32 = 300.;
/// The most items a section shows.
const ROWS_MOST: usize = 30;
/// How long the column waits for a list.
const ANSWER_MOST: Duration = Duration::from_secs(30);

/// What the column tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SideEvent {
    /// Show the plugin's whole view, at this item (none: a chart's series, the whole chart).
    Open { plugin: String, view: String, item: Option<String> },
    /// Esc: the keys back to what the window shows.
    Leave,
}

/// What a section is of: an inbox's items, or a table's rows (its columns, how often it is read).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Items,
    Table {
        columns: Vec<Column>,
        refresh: Option<u32>,
    },
    /// A chart: each series a row, its last points as a small line.
    Chart {
        y: YKind,
        refresh: Option<u32>,
    },
}

/// A row of a section: an item (its title, words, time, unread), or a table's row (its first
/// cell, its first tag, how it is marked).
#[derive(Debug, Clone, PartialEq)]
struct Line {
    id: String,
    title: String,
    subtitle: String,
    time: Option<Millis>,
    unread: bool,
    tag: Option<Tag>,
    tone: Option<RowTone>,
    /// A chart's series: its last values, drawn as a small line in its color.
    spark: Option<(Vec<f64>, Option<Color>)>,
}

/// One view of one plugin, as the column shows it.
struct Section {
    plugin: String,
    mark: String,
    accent: Option<Color>,
    view: String,
    title: String,
    initials: bool,
    kind: Kind,
    items: Vec<Line>,
    asks: Sender<Request>,
    asked: u64,
    /// When it was last asked for: a table read again by itself is asked again after its wait.
    asked_at: Option<Instant>,
    /// A chart's series, their last points: as read, and as new ones came.
    series: Vec<unifyterm_plugin::types::Series>,
}

impl Section {
    fn is(&self, plugin: &str, view: &str) -> bool {
        self.plugin == plugin && self.view == view
    }

    /// Whether it is a table read again by itself whose wait is over at `now`.
    fn due(&self, now: Instant) -> bool {
        match &self.kind {
            Kind::Table { refresh: Some(every), .. } | Kind::Chart { refresh: Some(every), .. } => self
                .asked_at
                .is_some_and(|at| now.saturating_duration_since(at) >= Duration::from_secs(u64::from(*every))),
            Kind::Table { refresh: None, .. } | Kind::Chart { refresh: None, .. } | Kind::Items => false,
        }
    }
}

/// What a row ends in: a table's row in its tag, an item in when it came.
fn line_end(item: &Line, theme: &crate::theme::Theme) -> gpui::Div {
    let colors = Colors::of(theme);
    match (&item.tag, item.time) {
        (Some(tag), _) => {
            let color = crate::accent_of(tag.color, theme).unwrap_or(colors.muted);
            div()
                .flex_none()
                .px(px(6.))
                .rounded(px(4.))
                .text_size(px(11.))
                .bg(color.opacity(0.16))
                .text_color(color)
                .child(SharedString::from(tag.text.clone()))
        }
        (None, Some(time)) => {
            div().flex_none().text_size(px(10.5)).text_color(colors.muted).child(SharedString::from(look::when(time)))
        }
        (None, None) => div(),
    }
}

/// The column's rows of a table's rows: those marked with a color first.
fn table_lines(rows: &[unifyterm_plugin::types::Row], columns: &[Column]) -> Vec<Line> {
    crate::plugin_view::table::side_rows(rows, columns, unifyterm_history::now_ms())
        .into_iter()
        .map(|row| Line {
            id: row.id,
            title: row.first,
            subtitle: String::new(),
            time: None,
            unread: false,
            tag: row.tag,
            tone: row.tone,
            spark: None,
        })
        .collect()
}

/// A series' points in the order of their x, the last ones only: those the small line draws.
fn keep_last(points: &mut Vec<[f64; 2]>) {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let extra = points.len().saturating_sub(crate::plugin_view::chart::SPARK_POINTS);
    points.drain(..extra);
}

/// The column's rows of a chart's series: each its title, its last points, its newest value.
fn chart_lines(series: &[unifyterm_plugin::types::Series], y: YKind) -> Vec<Line> {
    use crate::plugin_view::chart;
    series
        .iter()
        .enumerate()
        .map(|(at, one)| {
            // Its own color, else the one the chart gives it in turn: the same in both.
            let color = Some(one.color.unwrap_or_else(|| chart::turn_color(at)));
            Line {
                id: one.id.clone(),
                title: if one.title.is_empty() { one.id.clone() } else { one.title.clone() },
                subtitle: String::new(),
                time: None,
                unread: false,
                tag: one.points.last().map(|point| Tag { text: chart::value_text(y, point[1]), color }),
                tone: None,
                spark: Some((chart::spark(one, chart::SPARK_POINTS), color)),
            }
        })
        .collect()
}
/// The plugins' column.
pub(crate) struct PluginSide {
    pub(crate) focus: FocusHandle,
    settings: Arc<Settings>,
    sections: Vec<Section>,
    /// The row chosen, counted down all sections.
    at: usize,
    /// The column keeps the row chosen in sight.
    follow: Follow<usize>,
}

impl EventEmitter<SideEvent> for PluginSide {}

/// Moves `at` by `by` among `count` rows, staying in them.
fn moved(at: usize, by: isize, count: usize) -> usize {
    at.saturating_add_signed(by).min(count.saturating_sub(1))
}

impl PluginSide {
    pub(crate) fn new(settings: Arc<Settings>, cx: &mut Context<'_, Self>) -> Self {
        Self { focus: cx.focus_handle(), settings, sections: Vec::new(), at: 0, follow: Follow::default() }
    }

    pub(crate) fn use_settings(&mut self, settings: Arc<Settings>, cx: &mut Context<'_, Self>) {
        self.settings = settings;
        cx.notify();
    }

    /// The plugins as they are now: a section for each side view of each one running, a new one
    /// read; one whose plugin no longer runs goes.
    pub(crate) fn use_plugins(
        &mut self,
        plugins: &Plugins,
        seen: crate::plugin_view::Seen,
        cx: &mut Context<'_, Self>,
    ) {
        let mut wanted: Vec<Section> = Vec::new();
        for one in plugins.shown().iter().filter(|one| one.state == State::Up) {
            let (Some(manifest), Some(asks)) = (&one.manifest, plugins.asker(&one.name)) else { continue };
            // A log's lines are no rows: a log is shown in the plugin's whole view only.
            for view in manifest.views.iter().filter(|view| view.place == Place::Side && view.kind != ViewKind::Log) {
                let kind = match (view.kind, &view.chart) {
                    (ViewKind::Table, _) => Kind::Table { columns: view.columns.clone(), refresh: view.refresh },
                    (ViewKind::Chart, Some(chart)) => Kind::Chart { y: chart.y.kind, refresh: view.refresh },
                    _ => Kind::Items,
                };
                wanted.push(Section {
                    plugin: one.name.clone(),
                    mark: one.icon.clone(),
                    accent: one.accent,
                    view: view.id.clone(),
                    title: view.title.clone(),
                    initials: view.initials,
                    kind,
                    items: Vec::new(),
                    asks: asks.clone(),
                    asked: 0,
                    asked_at: None,
                    series: Vec::new(),
                });
            }
        }
        let same = wanted.len() == self.sections.len()
            && wanted.iter().zip(&self.sections).all(|(want, section)| section.is(&want.plugin, &want.view));
        if same {
            // A table read again by itself, its wait over: read now, while the column shows.
            if seen == crate::plugin_view::Seen::No {
                return;
            }
            let now = Instant::now();
            let due: Vec<usize> = (0..self.sections.len()).filter(|at| self.sections[*at].due(now)).collect();
            for at in due {
                self.read(at, cx);
            }
            return;
        }
        let mut old = std::mem::take(&mut self.sections);
        for want in wanted {
            if let Some(at) = old.iter().position(|section| section.is(&want.plugin, &want.view)) {
                self.sections.push(old.remove(at));
            } else {
                self.sections.push(want);
                self.read(self.sections.len() - 1, cx);
            }
        }
        self.at = moved(self.at, 0, self.rows().len());
        cx.notify();
    }
    /// The plugin said `view`'s items changed: read again when the column shows it.
    /// New points of a chart at the side: after its series' points, its rows drawn anew.
    pub(crate) fn chart_points(
        &mut self,
        plugin: &str,
        points: &unifyterm_plugin::types::ChartPoints,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(section) = self.sections.iter_mut().find(|section| section.is(plugin, &points.view)) else { return };
        let Kind::Chart { y, .. } = section.kind else { return };
        for new in &points.series {
            if let Some(series) = section.series.iter_mut().find(|series| series.id == new.id) {
                series.points.extend(new.points.iter().copied());
                keep_last(&mut series.points);
            }
        }
        section.items = chart_lines(&section.series, y).into_iter().take(ROWS_MOST).collect();
        cx.notify();
    }

    pub(crate) fn view_changed(&mut self, plugin: &str, view: &str, cx: &mut Context<'_, Self>) {
        if let Some(at) = self.sections.iter().position(|section| section.is(plugin, view)) {
            self.read(at, cx);
        }
    }

    /// Reads the items of the section `at`.
    fn read(&mut self, at: usize, cx: &mut Context<'_, Self>) {
        let Some(section) = self.sections.get_mut(at) else { return };
        section.asked += 1;
        section.asked_at = Some(Instant::now());
        let (asked, plugin, view) = (section.asked, section.plugin.clone(), section.view.clone());
        let (reply, answer) = std::sync::mpsc::channel();
        let params = ItemsListParams { view: view.clone(), ..ItemsListParams::default() };
        let ask = match section.kind {
            Kind::Table { .. } => Ask::Rows(params),
            Kind::Chart { .. } => {
                Ask::Series(unifyterm_plugin::types::SeriesListParams { view: view.clone(), ..Default::default() })
            }
            Kind::Items => Ask::List(params),
        };
        if section.asks.send(Request { ask, reply }).is_err() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let got = cx
                .background_spawn(async move {
                    answer.recv_timeout(ANSWER_MOST).unwrap_or_else(|_| Err("no answer came".to_owned()))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(section) = this.sections.iter_mut().find(|section| section.is(&plugin, &view)) else { return };
                match got {
                    Ok(Answer::List(page)) if section.asked == asked => {
                        section.items = page
                            .items
                            .into_iter()
                            .take(ROWS_MOST)
                            .map(|item| Line {
                                id: item.id,
                                title: item.title,
                                subtitle: item.subtitle,
                                time: Some(item.time),
                                unread: item.unread,
                                tag: None,
                                tone: None,
                                spark: None,
                            })
                            .collect();
                    }
                    Ok(Answer::Series(list)) if section.asked == asked => {
                        if let Kind::Chart { y, .. } = section.kind {
                            section.series = list.series;
                            for series in &mut section.series {
                                keep_last(&mut series.points);
                            }
                            section.items = chart_lines(&section.series, y).into_iter().take(ROWS_MOST).collect();
                        }
                    }
                    Ok(Answer::Rows(page)) if section.asked == asked => {
                        if let Kind::Table { columns, .. } = &section.kind {
                            section.items = table_lines(&page.rows, columns).into_iter().take(ROWS_MOST).collect();
                        }
                    }
                    Ok(_) => {}
                    Err(why) => log::info!("plugins.{plugin}: the side's {view}: {why}"),
                }
                this.at = moved(this.at, 0, this.rows().len());
                cx.notify();
            });
        })
        .detach();
    }

    /// Every row, down all sections: the section and the item.
    fn rows(&self) -> Vec<(usize, usize)> {
        self.sections
            .iter()
            .enumerate()
            .flat_map(|(at, section)| (0..section.items.len()).map(move |item| (at, item)))
            .collect()
    }

    /// What opening the row `at` shows.
    fn open_of(&self, at: usize) -> Option<SideEvent> {
        let (section, item) = *self.rows().get(at)?;
        let section = &self.sections[section];
        Some(SideEvent::Open {
            plugin: section.plugin.clone(),
            view: section.view.clone(),
            // A chart's row is a series, not an item of the plugin's: its whole chart opens.
            item: (!matches!(section.kind, Kind::Chart { .. })).then(|| section.items[item].id.clone()),
        })
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let key = Key::of(&event.keystroke);
        let count = self.rows().len();
        match (key.name.as_str(), key.typed) {
            ("down", _) | (_, Some('j')) => self.at = moved(self.at, 1, count),
            ("up", _) | (_, Some('k')) => self.at = moved(self.at, -1, count),
            ("home", _) | (_, Some('g')) => self.at = 0,
            ("end", _) | (_, Some('G')) => self.at = count.saturating_sub(1),
            ("enter", _) => {
                if let Some(open) = self.open_of(self.at) {
                    cx.emit(open);
                }
            }
            // Esc never leaves, as in a plugin's view: taken, so that the terminal does not get it.
            ("escape", _) => {}
            (_, Some('q')) => cx.emit(SideEvent::Leave),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl PluginSide {
    /// The section `at`: the plugin's mark and the view, how many unread, a row for each item
    /// (the first counted `first` down all sections); the row `chosen` pressed.
    fn section(&self, at: usize, first: usize, chosen: Option<usize>, cx: &mut Context<'_, Self>) -> gpui::AnyElement {
        let theme = &self.settings.theme;
        let colors = Colors::of(theme);
        let section = &self.sections[at];
        let accent = crate::accent_of(section.accent, theme).unwrap_or(colors.ink);
        let unread = section.items.iter().filter(|item| item.unread).count();
        let several = self.sections.iter().filter(|other| other.plugin == section.plugin).count() > 1;
        let title = if several { format!("{} · {}", section.plugin, section.title) } else { section.title.clone() };
        let head = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py(px(6.))
            .border_b_1()
            .border_color(colors.rule)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(accent)
                    .child(SharedString::from(section.mark.clone())),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(12.5))
                    .child(SharedString::from(title)),
            )
            .children((unread > 0).then(|| {
                div().text_size(px(11.)).text_color(colors.muted).child(SharedString::from(format!("{unread} unread")))
            }));
        let rows = section.items.iter().enumerate().map(|(index, item)| {
            let here = first + index;
            let circle = section.initials.then(|| look::circle_of(theme, &item.title, 24.));
            let title_color = match item.tone {
                Some(RowTone::Color(color)) => crate::accent_of(Some(color), theme).unwrap_or(colors.ink),
                _ => colors.ink,
            };
            let faint = item.tone == Some(RowTone::Faint);
            let end = line_end(item, theme);
            let title = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(12.5))
                        .text_color(title_color)
                        .child(SharedString::from(item.title.clone())),
                )
                .children(item.unread.then(|| div().flex_none().size(px(6.)).rounded_full().bg(colors.wrong)));
            div()
                .id(("side-row", here))
                .flex()
                .items_center()
                .gap_2()
                .mx_1()
                .px_2()
                .py(px(5.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(chosen == Some(here), |row| row.bg(colors.well).child(self.follow.mark(Reach::of(here))))
                .when(faint, |row| row.opacity(0.55))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.at = here;
                    if let Some(open) = this.open_of(here) {
                        cx.emit(open);
                    }
                }))
                .children(circle)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(title)
                        .children((!item.subtitle.is_empty()).then(|| {
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(colors.muted)
                                .child(SharedString::from(item.subtitle.clone()))
                        }))
                        .children(item.spark.clone().map(|(values, color)| {
                            let color = crate::accent_of(color, theme).unwrap_or(colors.accent);
                            crate::plugin_view::chart::spark_line(&values, color, 150., 20.)
                        })),
                )
                .child(end)
        });
        div().flex().flex_col().pb_1().child(head).children(rows).into_any_element()
    }
}

impl Render for PluginSide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = &self.settings.theme;
        let colors = Colors::of(theme);
        let focused = self.focus.is_focused(window);
        self.follow.choose(self.at);
        let mut first = 0;
        let mut sections = Vec::with_capacity(self.sections.len());
        for at in 0..self.sections.len() {
            sections.push(self.section(at, first, focused.then_some(self.at), cx));
            first += self.sections[at].items.len();
        }
        let empty = self.sections.is_empty().then(|| {
            div()
                .p_4()
                .text_size(px(12.))
                .text_color(colors.muted)
                .child("No running plugin has a view for here: a view that says place: side is shown here.")
        });
        div()
            .id("plugin-side")
            .track_focus(&self.focus)
            .track_scroll(self.follow.scroll())
            .on_key_down(cx.listener(Self::key_down))
            .w(px(WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .bg(seen_through(theme.bar(), theme.opacity))
            .border_l_1()
            .border_color(if focused { colors.accent.opacity(0.6) } else { solid(theme.rule()) })
            .text_color(colors.ink)
            // A plugin's rows, in the settings' font as in its whole view.
            .font(crate::terminal::font_of(&self.settings.config.font, FontWeight::NORMAL, gpui::FontStyle::Normal))
            .children(sections)
            .children(empty)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_chosen_stays_among_the_rows() {
        assert_eq!(moved(0, 1, 3), 1);
        assert_eq!(moved(2, 1, 3), 2, "the last stays the last");
        assert_eq!(moved(0, -1, 3), 0, "the first the first");
        assert_eq!(moved(5, 0, 3), 2, "fewer rows: back into them");
        assert_eq!(moved(3, 1, 0), 0, "none: nought");
    }

    #[test]
    fn a_chart_s_series_are_rows_with_their_newest_value_and_their_last_points_in_the_chart_s_color() {
        use unifyterm_plugin::types::{Color, Series};
        let points: Vec<[f64; 2]> = (0..100_u32).map(|at| [f64::from(at), f64::from(at) / 100.]).collect();
        let series = [
            Series { id: "a1".into(), title: "api-1".into(), color: None, points: points.clone() },
            Series { id: "db".into(), title: String::new(), color: Some(Color::Red), points: Vec::new() },
            Series { id: "a2".into(), title: "api-2".into(), color: None, points },
        ];
        let lines = chart_lines(&series, YKind::Share);
        let titles: Vec<&str> = lines.iter().map(|line| line.title.as_str()).collect();
        assert_eq!(titles, ["api-1", "db", "api-2"], "no title: its id");
        let tag = lines[0].tag.as_ref().expect("a value");
        assert_eq!((tag.text.as_str(), tag.color), ("99%", Some(Color::Cyan)), "its newest value, the first color");
        assert!(lines[1].tag.is_none(), "no points: no value");
        let (spark, color) = lines[2].spark.clone().expect("a small line");
        assert_eq!(color, Some(crate::plugin_view::chart::turn_color(2)), "the color the chart gives the third");
        assert_eq!(spark.len(), crate::plugin_view::chart::SPARK_POINTS, "its last points only");
        assert_eq!(spark.last(), Some(&0.99));
        assert_eq!(lines[1].spark.as_ref().map(|(_, color)| *color), Some(Some(Color::Red)), "its own color kept");
    }

    #[test]
    fn a_series_at_the_side_keeps_its_last_points_in_order() {
        let most = crate::plugin_view::chart::SPARK_POINTS;
        let mut points: Vec<[f64; 2]> = (0..100_u32).rev().map(|at| [f64::from(at), 0.]).collect();
        keep_last(&mut points);
        assert_eq!(points.len(), most);
        assert_eq!((points[0][0], points[most - 1][0]), (60., 99.), "the newest, oldest first");
        let mut few = vec![[2., 0.], [1., 0.]];
        keep_last(&mut few);
        assert_eq!(few, [[1., 0.], [2., 0.]], "fewer: all, in order");
    }
}

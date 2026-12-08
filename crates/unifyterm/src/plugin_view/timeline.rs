//! A plugin's timeline (`docs/plan-plugins.md` 20.5): rows of segments of states over time, as the
//! plugin gives them (`spans/list`), drawn as a tree (19.1's rows, folding and search). A row with
//! no segments of its own shows the rows under it: at each moment, the most pressing state among
//! them. A cursor of time reads every row at one moment. What the keys do, which rows show, a
//! parent row's segments and the axis are here, apart from the window, and tested.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::ops::Range;
use std::time::Instant;

use gpui::{Hsla, SharedString, div, prelude::*, px, relative};
use unifyterm_plugin::manifest::Rule;
use unifyterm_plugin::types::{MOMENT_LAST, SEGMENTS_MOST, SPAN_ROWS_MOST, SpanRow, SpansList};

use super::table::{DEPTH_INDENT, DEPTH_MOST, Fold, Outline, forest_of};
use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// How many steps the time axis is crossed in by the cursor of time.
pub(crate) const TIME_STEPS: i64 = 60;
/// The width of the rows' labels, and the height of a row: every row is this high, so the list
/// draws only the rows in sight.
const LABEL_WIDTH: f32 = 230.;
pub(crate) const ROW_HEIGHT: f32 = 24.;

/// What a key on the timeline asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The cursor so many rows on (or back).
    By(isize),
    First,
    Last,
    /// The row at the cursor folded or opened; on a row with none under it, its parent folded.
    Fold,
    /// Every row with rows under it folded; when every one is folded already, every row opened.
    FoldAll,
    /// The cursor of time so many steps on (or back); shown first at the newest moment.
    Time(i64),
    /// The cursor of time no longer shown.
    TimeOff,
}

/// What a key asks of the timeline, the cursor of time being at `time`; none: another's.
pub(crate) fn asked_of(key: &Key, time: Option<i64>) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        (_, Some('j')) | ("down", _) => Asked::By(1),
        (_, Some('k')) | ("up", _) => Asked::By(-1),
        (_, Some('g')) | ("home", _) => Asked::First,
        (_, Some('G')) | ("end", _) => Asked::Last,
        (_, Some('o')) => Asked::Fold,
        (_, Some('O')) => Asked::FoldAll,
        (_, Some('h')) | ("left", _) => Asked::Time(-1),
        (_, Some('l')) | ("right", _) => Asked::Time(1),
        (_, Some('H')) => Asked::Time(-10),
        (_, Some('L')) => Asked::Time(10),
        ("escape", _) if time.is_some() => Asked::TimeOff,
        _ => return None,
    })
}

/// A segment as drawn: from, to (none: it goes on now), its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) start: i64,
    pub(crate) end: Option<i64>,
    pub(crate) state: String,
}

impl Drawn {
    /// Where it ends: going on, now; never before a millisecond after its start, so that a segment
    /// that took no time (a step that failed at once) is still there at its moment.
    pub(crate) fn end_at(&self, now: i64) -> i64 {
        self.end.unwrap_or(now).max(self.start + 1)
    }
}

/// The timeline shown: its rows as read, the cursor (by row), what is folded, the cursor of time.
#[derive(Debug, Clone, Default)]
pub(crate) struct Timeline {
    pub(crate) rows: Vec<SpanRow>,
    /// The row at the cursor, by its id: it stays on that row as rows are read again.
    cursor: Option<String>,
    /// The cursor's place among the rows shown, for when its row has gone.
    at: usize,
    /// The rows folded, by id: kept as rows are read again.
    pub(crate) folded: BTreeSet<String>,
    /// The moment the cursor of time is at; none: not shown.
    pub(crate) time: Option<i64>,
    /// What it is the timeline of (an action's `open` from a table's row); none: the plugin's own choice.
    pub(crate) item: Option<String>,
    /// How many reads were asked: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    pub(crate) asked_at: Option<Instant>,
    /// The second it was last drawn at, while a segment goes on: drawn again each second.
    pub(crate) second: i64,
}

impl Timeline {
    /// A timeline for another view: nothing read; the count of what was asked goes on.
    pub(crate) fn fresh(&self) -> Self {
        Self { asked: self.asked, ..Self::default() }
    }

    /// The same timeline, other rows coming (another filter, another item): what was read goes at
    /// once; what is folded stays.
    pub(crate) fn other_rows(&self, item: Option<String>) -> Self {
        Self { item, folded: self.folded.clone(), cursor: self.cursor.clone(), ..self.fresh() }
    }

    /// Whether it is read again now: the view says every so many seconds, and that long has gone.
    pub(crate) fn due(&self, refresh: Option<u32>, now: Instant) -> bool {
        let Some(every) = refresh else { return false };
        self.asked_at.is_none_or(|at| now.saturating_duration_since(at).as_secs() >= u64::from(every))
    }

    /// Whether a segment goes on now: it grows as time goes.
    pub(crate) fn going_on(&self) -> bool {
        self.rows.iter().flat_map(|row| &row.segments).any(|segment| segment.end.is_none())
    }

    /// The rows came: no more than [`SPAN_ROWS_MOST`], each with no more than [`SEGMENTS_MOST`]
    /// segments that start from 1970 to [`MOMENT_LAST`], in the order of their start; a segment
    /// ending before it starts ends where it starts, one ending after the last moment there.
    pub(crate) fn read(&mut self, list: SpansList) {
        let mut rows = list.rows;
        rows.truncate(SPAN_ROWS_MOST);
        for row in &mut rows {
            row.segments.retain(|segment| (0..=MOMENT_LAST).contains(&segment.start));
            row.segments.truncate(SEGMENTS_MOST);
            for segment in &mut row.segments {
                segment.end = segment.end.map(|end| end.clamp(segment.start, MOMENT_LAST));
            }
            row.segments.sort_by_key(|segment| segment.start);
        }
        self.rows = rows;
    }

    /// The rows as a tree.
    fn forest(&self) -> super::table::Forest {
        let links: Vec<(&str, Option<&str>)> =
            self.rows.iter().map(|row| (row.id.as_str(), row.parent.as_deref())).collect();
        forest_of(&links)
    }

    /// The rows shown, as places among the rows read: each under its parent, in the plugin's order,
    /// those under a folded row left out; while searching, the rows with `query` in their label
    /// (case aside) and the rows above them, none folded.
    pub(crate) fn shown(&self, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let forest = self.forest();
        let searching = !query.is_empty();
        let mut kept = vec![!searching; self.rows.len()];
        if searching {
            for at in (0..self.rows.len()).filter(|at| self.rows[*at].label.to_lowercase().contains(&query)) {
                for above in std::iter::successors(Some(at), |at| forest.parent[*at]) {
                    if std::mem::replace(&mut kept[above], true) {
                        break;
                    }
                }
            }
        }
        let ordered =
            |places: &[usize]| -> Vec<usize> { places.iter().rev().copied().filter(|at| kept[*at]).collect() };
        let mut shown = Vec::new();
        let mut left = ordered(&forest.roots);
        while let Some(at) = left.pop() {
            shown.push(at);
            if searching || !self.folded.contains(&self.rows[at].id) {
                left.extend(ordered(&forest.children[at]));
            }
        }
        shown
    }

    /// How each row of `shown` is drawn: how deep, open or folded (none folded while searching).
    pub(crate) fn outline(&self, shown: &[usize], query: &str) -> Vec<Outline> {
        let forest = self.forest();
        let searching = !query.trim().is_empty();
        shown
            .iter()
            .map(|at| {
                let fold = if forest.children[*at].is_empty() {
                    Fold::Leaf
                } else if !searching && self.folded.contains(&self.rows[*at].id) {
                    Fold::Folded(forest.under(*at))
                } else {
                    Fold::Open
                };
                Outline { depth: forest.depth(*at).min(DEPTH_MOST), fold }
            })
            .collect()
    }

    /// The cursor's place among `shown`: its row's, else where it was (kept within the rows).
    pub(crate) fn at(&self, shown: &[usize]) -> usize {
        self.cursor
            .as_ref()
            .and_then(|id| shown.iter().position(|at| self.rows[*at].id == *id))
            .unwrap_or_else(|| self.at.min(shown.len().saturating_sub(1)))
    }

    /// The row at the cursor, by its id.
    pub(crate) fn current(&self, shown: &[usize]) -> Option<&str> {
        shown.get(self.at(shown)).map(|at| self.rows[*at].id.as_str())
    }

    fn put(&mut self, shown: &[usize], place: usize) {
        self.at = place.min(shown.len().saturating_sub(1));
        self.cursor = shown.get(self.at).map(|at| self.rows[*at].id.clone());
    }

    /// Does what a key asked; `shown` are the rows shown, `span` the axis' from and to.
    pub(crate) fn take(&mut self, asked: Asked, shown: &[usize], span: (i64, i64)) {
        let at = self.at(shown);
        match asked {
            Asked::By(by) => self.put(shown, at.saturating_add_signed(by)),
            Asked::First => self.put(shown, 0),
            Asked::Last => self.put(shown, shown.len().saturating_sub(1)),
            Asked::Fold => {
                let Some(row) = shown.get(at).copied() else { return };
                let forest = self.forest();
                let target = if forest.children[row].is_empty() { forest.parent[row] } else { Some(row) };
                if let Some(target) = target {
                    let id = self.rows[target].id.clone();
                    if !self.folded.remove(&id) {
                        self.folded.insert(id.clone());
                    }
                    self.cursor = Some(id);
                }
            }
            Asked::FoldAll => {
                let forest = self.forest();
                let parents: Vec<String> = (0..self.rows.len())
                    .filter(|at| !forest.children[*at].is_empty())
                    .map(|at| self.rows[at].id.clone())
                    .collect();
                if parents.iter().all(|id| self.folded.contains(id)) {
                    self.folded.clear();
                } else {
                    // The cursor goes to the top of its tree, which stays shown.
                    if let Some(row) = shown.get(at) {
                        let top = std::iter::successors(Some(*row), |above| forest.parent[*above]).last();
                        self.cursor = top.map(|top| self.rows[top].id.clone());
                    }
                    self.folded.extend(parents);
                }
            }
            Asked::Time(by) => {
                let step = ((span.1 - span.0) / TIME_STEPS).max(1);
                let from = self.time.unwrap_or(span.1);
                let moved = if self.time.is_none() { from } else { from.saturating_add(by.saturating_mul(step)) };
                self.time = Some(moved.clamp(span.0, span.1));
            }
            Asked::TimeOff => self.time = None,
        }
    }

    /// Each row's segments as drawn, by its place among the rows: its own; a row with none, the
    /// rows under it at each moment, the most pressing state (by `states`) among them.
    pub(crate) fn drawn(&self, states: Option<&Rule>, now: i64) -> Vec<Vec<Drawn>> {
        let forest = self.forest();
        let mut drawn: Vec<Vec<Drawn>> = self
            .rows
            .iter()
            .map(|row| {
                row.segments
                    .iter()
                    .map(|segment| Drawn { start: segment.start, end: segment.end, state: segment.state.clone() })
                    .collect()
            })
            .collect();
        // Rows under first: a walk from the roots down, taken from its end.
        let mut order = Vec::new();
        let mut left = forest.roots.clone();
        while let Some(at) = left.pop() {
            order.push(at);
            left.extend(&forest.children[at]);
        }
        for at in order.into_iter().rev() {
            if drawn[at].is_empty() && !forest.children[at].is_empty() {
                let under: Vec<&Drawn> = forest.children[at].iter().flat_map(|child| drawn[*child].iter()).collect();
                drawn[at] = summed(&under, states, now);
            }
        }
        drawn
    }
}

/// The segments `under` as one row: at each moment the most pressing state among those there.
fn summed(under: &[&Drawn], states: Option<&Rule>, now: i64) -> Vec<Drawn> {
    let weight = |state: &str| states.map_or(0, |rule| rule.weight(state));
    let end_of = |segment: &Drawn| segment.end_at(now);
    let mut cuts: Vec<i64> = under.iter().flat_map(|segment| [segment.start, end_of(segment)]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    // A sweep: the segments there now, the most pressing last; of states as pressing, the first in
    // the plugin's order (the least place) last.
    let mut by_start: Vec<usize> = (0..under.len()).collect();
    by_start.sort_by_key(|at| under[*at].start);
    let mut by_end: Vec<usize> = (0..under.len()).collect();
    by_end.sort_by_key(|at| end_of(under[*at]));
    let (mut started, mut ended) = (by_start.iter().peekable(), by_end.iter().peekable());
    let mut there: BTreeSet<(usize, Reverse<usize>)> = BTreeSet::new();
    let mut out: Vec<Drawn> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        while let Some(at) = started.next_if(|at| under[**at].start <= from) {
            there.insert((weight(&under[*at].state), Reverse(*at)));
        }
        while let Some(at) = ended.next_if(|at| end_of(under[**at]) <= from) {
            there.remove(&(weight(&under[*at].state), Reverse(*at)));
        }
        let Some(&(_, Reverse(at))) = there.last() else { continue };
        let state = under[at].state.clone();
        match out.last_mut() {
            Some(last) if last.state == state && last.end == Some(from) => last.end = Some(to),
            _ => out.push(Drawn { start: from, end: Some(to), state }),
        }
    }
    // Going on now when one under it does and the last stretch reaches now.
    let going_on = under.iter().filter(|segment| segment.end.is_none()).map(|segment| end_of(segment)).max();
    if let Some(last) = out.last_mut().filter(|last| going_on.is_some() && last.end == going_on) {
        last.end = None;
    }
    out
}

/// The axis: from the earliest start to the latest end, or now when a segment goes on; nothing
/// drawn: the hour before now. Never shorter than a second.
pub(crate) fn span_of(drawn: &[Vec<Drawn>], now: i64) -> (i64, i64) {
    let all = || drawn.iter().flatten();
    let Some(from) = all().map(|segment| segment.start).min() else { return (now - 3_600_000, now) };
    let to = all().map(|segment| segment.end_at(now)).max().unwrap_or(now);
    (from, to.max(from + 1000))
}

/// The state of `segments` at `time`; none between them.
pub(crate) fn state_at(segments: &[Drawn], time: i64, now: i64) -> Option<&str> {
    segments
        .iter()
        .find(|segment| segment.start <= time && time < segment.end_at(now))
        .map(|segment| segment.state.as_str())
}

/// A moment as the chart's cursor writes one (this machine's time).
fn moment(time: i64) -> String {
    super::chart::x_text(unifyterm_plugin::manifest::XKind::Time, super::chart::from_millis(time), &[], 1000.)
}

/// How long from `from` to `to`, in milliseconds: "48s", "3m 08s", "2h 05m".
pub(crate) fn took(from: i64, to: i64) -> String {
    let seconds = (to - from).max(0) / 1000;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A state's color: as `states` has it; a state not named, faint.
fn state_color(states: Option<&Rule>, state: &str, theme: &Theme) -> Hsla {
    crate::shade_of(states.and_then(|rule| rule.of_state(state)), theme).unwrap_or_else(|| crate::solid(theme.muted()))
}

/// A part of the axis, for drawing.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a part of the axis"
)]
fn part(time: i64, span: (i64, i64)) -> f32 {
    ((time - span.0) as f64 / (span.1 - span.0).max(1) as f64).clamp(0., 1.) as f32
}

/// What is needed to draw a timeline.
pub(crate) struct Look<'a> {
    pub(crate) timeline: &'a Timeline,
    pub(crate) shown: &'a [usize],
    pub(crate) outline: &'a [Outline],
    pub(crate) drawn: &'a [Vec<Drawn>],
    pub(crate) span: (i64, i64),
    pub(crate) states: Option<&'a Rule>,
    pub(crate) now: i64,
    pub(crate) title: &'a str,
    pub(crate) note: Option<(String, Hsla)>,
    /// The keys are on the rows (its edge shows).
    pub(crate) focused: bool,
    pub(crate) font: &'a str,
}

/// What a timeline is drawn with in one frame, owned: the list that draws only the rows in sight
/// asks for them after the window has drawn the rest.
pub(crate) struct Frame {
    pub(crate) shown: Vec<usize>,
    pub(crate) outline: Vec<Outline>,
    pub(crate) drawn: Vec<Vec<Drawn>>,
    pub(crate) span: (i64, i64),
    pub(crate) now: i64,
    pub(crate) focused: bool,
}

impl Frame {
    /// How the timeline is drawn in this frame.
    pub(crate) fn look<'a>(
        &'a self,
        timeline: &'a Timeline,
        states: Option<&'a Rule>,
        (title, note): (&'a str, Option<(String, Hsla)>),
        font: &'a str,
    ) -> Look<'a> {
        Look {
            timeline,
            shown: &self.shown,
            outline: &self.outline,
            drawn: &self.drawn,
            span: self.span,
            states,
            now: self.now,
            title,
            note,
            focused: self.focused,
            font,
        }
    }
}

/// Whether a row's segments are its own, or the rows under it summed up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    Own,
    Summed,
}

/// A row of segments: each in its state's color (a summed row thinner), the cursor of time across it.
fn bars(theme: &Theme, look: &Look<'_>, segments: &[Drawn], whose: Whose) -> gpui::Div {
    let height = if whose == Whose::Summed { 8. } else { 14. };
    let bars = segments.iter().map(|segment| {
        let (from, to) = (part(segment.start, look.span), part(segment.end.unwrap_or(look.now), look.span));
        let color = state_color(look.states, &segment.state, theme);
        div()
            .absolute()
            .top(px((ROW_HEIGHT - height) / 2.))
            .h(px(height))
            .left(relative(from))
            .w(relative((to - from).max(0.)))
            .min_w(px(2.))
            .rounded(px(2.))
            .bg(color.opacity(0.85))
    });
    let cursor = look.timeline.time.map(|time| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(1.))
            .left(relative(part(time, look.span)))
            .bg(Colors::of(theme).ink.opacity(0.6))
    });
    div().flex_1().min_w_0().h_full().relative().children(bars).children(cursor)
}

/// The words under the rows: at the cursor of time, each row's state then; else the row at the
/// cursor's state, start and how long it took.
pub(crate) fn readout(look: &Look<'_>) -> String {
    let timeline = look.timeline;
    if let Some(time) = timeline.time {
        let states: Vec<String> = look
            .shown
            .iter()
            .map(|at| {
                let state = state_at(&look.drawn[*at], time, look.now).unwrap_or("–");
                format!("{} {state}", timeline.rows[*at].label)
            })
            .collect();
        return format!("{} · {}", moment(time), states.join(" · "));
    }
    let Some(at) = look.shown.get(timeline.at(look.shown)).copied() else { return String::new() };
    row_words(&timeline.rows[at].label, &look.drawn[at], look.now)
}

/// The row at the cursor in words: its last state, when that started and how long it took; a row
/// of more than one segment, also when its first started and how long they took in all.
pub(crate) fn row_words(label: &str, segments: &[Drawn], now: i64) -> String {
    let (Some(first), Some(last)) = (segments.first(), segments.last()) else { return format!("{label} · nothing") };
    let end = last.end.unwrap_or(now);
    let going = if last.end.is_none() { " (going on)" } else { "" };
    let all = match segments.len() {
        1 => String::new(),
        _ => format!(" · from {}, {} in all", moment(first.start), took(first.start, end)),
    };
    format!("{label} · {} · started {} · took {}{going}{all}", last.state, moment(last.start), took(last.start, end))
}
/// The time axis: a few moments over the segments.
fn axis(theme: &Theme, look: &Look<'_>) -> gpui::Div {
    let colors = Colors::of(theme);
    let font = SharedString::from(look.font.to_owned());
    let ticks = super::chart::time_ticks(look.span.0, look.span.1, 6).into_iter().map(|(time, words)| {
        div()
            .absolute()
            .left(relative(part(time, look.span)))
            .ml(px(-40.))
            .w(px(80.))
            .flex()
            .justify_center()
            .text_size(px(10.5))
            .font_family(font.clone())
            .text_color(colors.muted)
            .child(SharedString::from(words))
    });
    div()
        .flex()
        .flex_none()
        .h(px(20.))
        .border_b_1()
        .border_color(colors.rule)
        .child(div().w(px(LABEL_WIDTH)).flex_none())
        .child(div().flex_1().relative().mr(px(16.)).children(ticks))
}

/// The rows at `places` among those shown, for the list that draws the rows in sight.
pub(crate) fn lines(theme: &Theme, look: &Look<'_>, places: Range<usize>) -> Vec<gpui::AnyElement> {
    let at = look.timeline.at(look.shown);
    places
        .map(|place| match look.shown.get(place) {
            Some(row_at) => row_line(theme, look, (place, at), *row_at),
            None => div().w_full().h(px(ROW_HEIGHT)).into_any_element(),
        })
        .collect()
}

/// The row `row_at` drawn at `place` among those shown (the cursor at `at`): its label set in by
/// depth, its segments.
fn row_line(theme: &Theme, look: &Look<'_>, (place, at): (usize, usize), row_at: usize) -> gpui::AnyElement {
    let colors = Colors::of(theme);
    let (Some(row), Some(segments)) = (look.timeline.rows.get(row_at), look.drawn.get(row_at)) else {
        return div().w_full().h(px(ROW_HEIGHT)).into_any_element();
    };
    let outline = look.outline.get(place).copied().unwrap_or(Outline { depth: 0, fold: Fold::Leaf });
    let depth = u16::try_from(outline.depth).map_or(f32::MAX, f32::from);
    let (marker, folded) = match outline.fold {
        Fold::Leaf => ("", None),
        Fold::Open => ("▾", None),
        Fold::Folded(under) => ("▸", Some(under)),
    };
    let whose = if row.segments.is_empty() && outline.fold != Fold::Leaf { Whose::Summed } else { Whose::Own };
    let label = div()
        .w(px(LABEL_WIDTH))
        .flex_none()
        .flex()
        .items_center()
        .pl(px(depth.mul_add(DEPTH_INDENT, 10.)))
        .child(div().flex_none().w(px(DEPTH_INDENT)).text_color(colors.muted).child(marker))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(if whose == Whose::Summed { colors.ink } else { colors.muted })
                .when(whose == Whose::Summed, |label| label.font_weight(gpui::FontWeight::SEMIBOLD))
                .child(SharedString::from(row.label.clone())),
        )
        .children(folded.map(|under| {
            div().flex_none().ml_1().text_size(px(11.5)).text_color(colors.muted).child(format!("+{under}"))
        }));
    div()
        .id(("timeline-row", place))
        .flex()
        .w_full()
        .h(px(ROW_HEIGHT))
        .text_size(px(12.5))
        .pr(px(16.))
        .when(place == at, |line| line.bg(colors.well))
        .when(place == at && look.focused, |line| line.border_l_2().border_color(colors.accent))
        .child(label)
        .child(bars(theme, look, segments, whose))
        .into_any_element()
}

/// The states the rows have, in the order of the rule (those it does not name after), each with
/// its color.
pub(crate) fn legend_states<'a>(drawn: &'a [Vec<Drawn>], states: Option<&'a Rule>) -> Vec<&'a str> {
    let seen: BTreeSet<&str> = drawn.iter().flatten().map(|segment| segment.state.as_str()).collect();
    let named: Vec<&str> =
        states.map(|rule| rule.states.iter().map(|named| named.state.as_str()).collect()).unwrap_or_default();
    named
        .iter()
        .copied()
        .filter(|state| seen.contains(state))
        .chain(seen.iter().copied().filter(|state| !named.contains(state)))
        .collect()
}

fn legend(theme: &Theme, look: &Look<'_>) -> gpui::Div {
    let colors = Colors::of(theme);
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .gap_3()
        .px_3()
        .py(px(5.))
        .border_t_1()
        .border_color(colors.rule)
        .text_size(px(12.))
        .text_color(colors.muted)
        .children(legend_states(look.drawn, look.states).into_iter().map(|state| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().size(px(9.)).rounded(px(2.)).bg(state_color(look.states, state, theme)))
                .child(SharedString::from(state.to_owned()))
        }))
}

/// The timeline: its head, the time axis, the rows (`rows`, the list that draws those in sight
/// with [`lines`]), what the cursor reads, and what the colors are.
pub(crate) fn timeline(theme: &Theme, look: &Look<'_>, rows: gpui::UniformList) -> gpui::Div {
    let colors = Colors::of(theme);
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(colors.rule)
        .child(
            div().flex_none().font_weight(gpui::FontWeight::SEMIBOLD).child(SharedString::from(look.title.to_owned())),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .text_color(colors.muted)
                .child(SharedString::from(format!("{} rows", look.shown.len()))),
        )
        .children(look.note.clone().map(|(text, color)| {
            div().ml_auto().min_w_0().truncate().text_size(px(12.)).text_color(color).child(SharedString::from(text))
        }));
    let body = if look.shown.is_empty() {
        let words = if look.timeline.rows.is_empty() { "No rows." } else { "No row has these words." };
        div()
            .flex_1()
            .min_h_0()
            .px_3()
            .py_4()
            .text_size(px(12.5))
            .text_color(colors.muted)
            .child(words)
            .into_any_element()
    } else {
        rows.flex_1().min_h_0().into_any_element()
    };
    let readout = div()
        .flex_none()
        .px_3()
        .py(px(5.))
        .border_t_1()
        .border_color(colors.rule)
        .truncate()
        .text_size(px(12.))
        .font_family(SharedString::from(look.font.to_owned()))
        .child(SharedString::from(readout(look)));
    // No narrower than its words would make it: the readout of every row is long.
    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(axis(theme, look))
        .child(body)
        .child(readout)
        .child(legend(theme, look))
}

#[cfg(test)]
mod tests;

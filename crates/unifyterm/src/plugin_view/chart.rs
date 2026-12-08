//! A plugin's `chart` view (`docs/plan-plugins.md`, `chart`): series drawn as lines, areas, bars or
//! points, as the plugin gives them (`series/list`) and adds to them (`chart/points`). The cursor
//! moves along x and reads every series shown there; series are shown or hidden; the time range is
//! UnifyTerm's; a series of many points is drawn from a sample of its shape. What the keys do, the
//! axes' bounds and ticks, how values are written and how points are sampled are here, apart from
//! the window, and tested.

use std::collections::BTreeSet;
use std::time::Instant;

use gpui::{
    Bounds, Hsla, PathBuilder, Pixels, ScrollHandle, SharedString, Window, div, fill, point, prelude::*, px, relative,
    size,
};
use unifyterm_plugin::manifest::{ChartKind, XKind, YKind};
use unifyterm_plugin::types::{ChartMark, Series, SeriesList, SeriesPoints};

use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The most points of a series drawn: more are sampled by their shape.
pub(crate) const DRAWN_MOST: usize = 2000;
/// The most points a series keeps as new ones come (a chart with no range would grow for ever).
pub(crate) const KEPT_MOST: usize = 100_000;
/// The points of a series the side column draws.
pub(crate) const SPARK_POINTS: usize = 40;

/// What a key on the chart asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// The cursor so many places on (or back).
    By(isize),
    First,
    /// The newest place: the cursor follows it.
    Last,
    /// The series at this place among those listed (a click on it): chosen, and shown or hidden.
    Toggle(usize),
    /// The next series chosen (1) or the one before (-1), among those listed (0.37: `n`, `N`).
    Choose(isize),
    /// The series chosen shown or hidden (0.37: Space); none chosen: the first.
    ToggleChosen,
    /// The next time range (1) or the one before (-1).
    Range(isize),
    /// The chart, or its values as a table.
    Table,
    /// The values at the cursor to the clipboard.
    Copy,
}

/// What a key asks of the chart; none: another's (a search, leaving, the views).
pub(crate) fn asked_of(key: &Key) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        (_, Some('h')) | ("left", _) => Asked::By(-1),
        (_, Some('l')) | ("right", _) => Asked::By(1),
        (_, Some('H')) => Asked::By(-10),
        (_, Some('L')) => Asked::By(10),
        (_, Some('g')) | ("home", _) => Asked::First,
        (_, Some('G')) | ("end", _) => Asked::Last,
        (_, Some('-')) => Asked::Range(-1),
        (_, Some('+' | '=')) => Asked::Range(1),
        (_, Some('t')) => Asked::Table,
        (_, Some('y')) => Asked::Copy,
        // A series chosen, then shown or hidden (0.37): the digits are the parts', as in every part.
        (_, Some('n')) => Asked::Choose(1),
        (_, Some('N')) => Asked::Choose(-1),
        (_, Some(' ')) | ("space", _) => Asked::ToggleChosen,
        _ => return None,
    })
}

/// Whether the chart or its values show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    Drawn,
    Table,
}

/// The chart shown: its series as read, what is hidden, the cursor, the range.
#[derive(Debug, Clone)]
pub(crate) struct Chart {
    pub(crate) series: Vec<Series>,
    pub(crate) categories: Vec<String>,
    pub(crate) marks: Vec<ChartMark>,
    /// The series hidden, by id.
    pub(crate) hidden: BTreeSet<String>,
    /// The series chosen with `n` `N`, by id: Space shows or hides it, the list of series marks it.
    pub(crate) chosen: Option<String>,
    /// The x the cursor is on (not a place among the places: those change as points come and go,
    /// and as series are hidden); none: the newest, followed.
    pub(crate) cursor: Option<f64>,
    /// The range chosen, a place among the view's ranges.
    pub(crate) range: usize,
    pub(crate) look: Look,
    /// What it is the chart of (an action's `open` from a table's row); none: the plugin's own choice.
    pub(crate) item: Option<String>,
    /// How many reads were asked: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    pub(crate) asked_at: Option<Instant>,
}

impl Default for Chart {
    fn default() -> Self {
        Self {
            series: Vec::new(),
            categories: Vec::new(),
            marks: Vec::new(),
            hidden: BTreeSet::new(),
            chosen: None,
            cursor: None,
            range: 0,
            look: Look::Drawn,
            item: None,
            asked: 0,
            asked_at: None,
        }
    }
}

impl Chart {
    /// A chart for another view: nothing read; the count of what was asked goes on.
    pub(crate) fn fresh(&self) -> Self {
        Self { asked: self.asked, ..Self::default() }
    }

    /// The same chart, other series coming (another filter, or of another item): what was read goes
    /// at once, so that the series before never show under the new title; the range and whether the
    /// values show as a table stay. The cursor follows the newest again.
    pub(crate) fn other_series(&self, item: Option<String>) -> Self {
        Self { item, range: self.range, look: self.look, ..self.fresh() }
    }

    /// The series came: each in the order of its x; what was hidden of them stays hidden.
    pub(crate) fn read(&mut self, list: SeriesList) {
        self.series = list.series;
        for series in &mut self.series {
            series.points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        }
        self.categories = list.categories;
        self.marks = list.marks;
        let ids: BTreeSet<&str> = self.series.iter().map(|series| series.id.as_str()).collect();
        self.hidden.retain(|id| ids.contains(id.as_str()));
        self.chosen = self.chosen.take().filter(|id| ids.contains(id.as_str()));
    }

    /// New points came: each after its series' (a series not known is let go), the oldest going
    /// past [`KEPT_MOST`]; with `since`, the points before it go.
    pub(crate) fn push(&mut self, came: &[SeriesPoints], since: Option<f64>) {
        for new in came {
            if let Some(series) = self.series.iter_mut().find(|series| series.id == new.id) {
                series.points.extend(new.points.iter().copied());
                series.points.sort_by(|a, b| a[0].total_cmp(&b[0]));
                // Points that keep coming with no range to drop them: the oldest go past the most.
                let over = series.points.len().saturating_sub(KEPT_MOST);
                series.points.drain(..over);
            }
        }
        if let Some(since) = since {
            for series in &mut self.series {
                series.points.retain(|point| point[0] >= since);
            }
        }
    }

    /// The series shown, as places: not hidden, with `query` in their title (case aside).
    pub(crate) fn shown(&self, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        (0..self.series.len())
            .filter(|at| {
                let series = &self.series[*at];
                !self.hidden.contains(&series.id) && (query.is_empty() || series.title.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// The x places the cursor goes through: every x of the series `shown`, once, in order (for
    /// categories, each category).
    pub(crate) fn places(&self, x: XKind, shown: &[usize]) -> Vec<f64> {
        if x == XKind::Category {
            return (0..self.categories.len()).map(|at| f64::from(u32::try_from(at).unwrap_or(u32::MAX))).collect();
        }
        let mut places: Vec<f64> =
            shown.iter().flat_map(|at| self.series[*at].points.iter().map(|point| point[0])).collect();
        places.sort_by(f64::total_cmp);
        places.dedup();
        places
    }

    /// The cursor's place among `places`: the one nearest its x, else the newest.
    pub(crate) fn at(&self, places: &[f64]) -> Option<usize> {
        let last = places.len().checked_sub(1)?;
        let Some(x) = self.cursor else { return Some(last) };
        let after = places.partition_point(|place| *place < x).min(last);
        let before = after.saturating_sub(1);
        Some(if (x - places[before]).abs() <= (places[after] - x).abs() { before } else { after })
    }

    /// Does what a key asked that moves the cursor or changes what shows; the series listed are
    /// `listed` (their places, in order).
    pub(crate) fn take(&mut self, asked: Asked, places: &[f64], listed: &[usize], ranges: usize) {
        let last = places.len().saturating_sub(1);
        let at = self.at(places).unwrap_or(0);
        match asked {
            Asked::By(by) => {
                let to = at.saturating_add_signed(by).min(last);
                self.cursor = if to == last { None } else { places.get(to).copied() };
            }
            Asked::First => self.cursor = places.first().copied().filter(|_| last > 0),
            Asked::Last => self.cursor = None,
            Asked::Toggle(place) => {
                if let Some(series) = listed.get(place).map(|at| self.series[*at].id.clone()) {
                    self.chosen = Some(series.clone());
                    self.turn(series);
                }
            }
            Asked::Choose(by) => {
                let now = self.chosen_place(listed);
                let next = match now {
                    Some(at) => Some(at.saturating_add_signed(by).min(listed.len().saturating_sub(1))),
                    // None chosen: n begins at the first, N at the last.
                    None if by < 0 => listed.len().checked_sub(1),
                    None => (!listed.is_empty()).then_some(0),
                };
                self.chosen = next.and_then(|at| listed.get(at)).map(|at| self.series[*at].id.clone());
            }
            Asked::ToggleChosen => {
                let place = self.chosen_place(listed).unwrap_or(0);
                if let Some(series) = listed.get(place).map(|at| self.series[*at].id.clone()) {
                    self.chosen = Some(series.clone());
                    self.turn(series);
                }
            }
            Asked::Range(by) => {
                if ranges > 0 {
                    self.range = self.range.saturating_add_signed(by).min(ranges - 1);
                }
            }
            Asked::Table => self.look = if self.look == Look::Drawn { Look::Table } else { Look::Drawn },
            Asked::Copy => {}
        }
    }

    /// The series `id` hidden if shown, shown if hidden.
    fn turn(&mut self, id: String) {
        if !self.hidden.remove(&id) {
            self.hidden.insert(id);
        }
    }

    /// The place of the series chosen among those `listed`; none chosen, or not listed: none.
    pub(crate) fn chosen_place(&self, listed: &[usize]) -> Option<usize> {
        let chosen = self.chosen.as_deref()?;
        listed.iter().position(|at| self.series.get(*at).is_some_and(|series| series.id == chosen))
    }

    /// Whether a chart read again each `refresh` seconds is to be read now.
    pub(crate) fn due(&self, refresh: Option<u32>, now: Instant) -> bool {
        let Some(every) = refresh else { return false };
        self.asked_at.is_none_or(|at| now.saturating_duration_since(at).as_secs() >= u64::from(every))
    }

    /// The mark at or near `x` (within half the step to the next place).
    pub(crate) fn mark_near(&self, x: f64, step: f64) -> Option<&ChartMark> {
        self.marks.iter().find(|mark| (mark.x - x).abs() <= step / 2.)
    }
}

/// The value of `series` at `x`: its point nearest to it.
pub(crate) fn value_at(series: &Series, x: f64) -> Option<f64> {
    let points = &series.points;
    let after = points.partition_point(|point| point[0] < x);
    let near = [after.checked_sub(1), Some(after)]
        .into_iter()
        .flatten()
        .filter_map(|at| points.get(at))
        .min_by(|a, b| (a[0] - x).abs().total_cmp(&(b[0] - x).abs()))?;
    Some(near[1])
}

/// The bounds of y: the axis' own when given; else from 0 (or below, for a value under it) to a
/// little over the most. Stacked: the most of the sums at each place.
pub(crate) fn y_bounds(
    chart: &Chart,
    shown: &[usize],
    places: &[f64],
    spec: &unifyterm_plugin::manifest::Chart,
) -> (f64, f64) {
    let axis = &spec.y;
    let values: Vec<f64> = if spec.stacked {
        places.iter().map(|x| shown.iter().filter_map(|at| value_at(&chart.series[*at], *x)).sum()).collect()
    } else {
        shown.iter().flat_map(|at| chart.series[*at].points.iter().map(|point| point[1])).collect()
    };
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let low = axis.min.unwrap_or(if least < 0. { least } else { 0. });
    let high = axis.max.unwrap_or(if most.is_finite() { most * 1.05 } else { 1. });
    if high > low {
        return (low, high);
    }
    // One above; past 2^53 one is lost in the sum, and the axis would have no height.
    let above = low + 1.;
    if above > low { (low, above) } else { (low, low + low.abs()) }
}

/// Ticks between `low` and `high`, about `count`, at a round step (1, 2 or 5 times a power of ten).
pub(crate) fn ticks(low: f64, high: f64, count: u32) -> Vec<f64> {
    let span = high - low;
    if span <= 0. || !span.is_finite() || count == 0 {
        return vec![low];
    }
    let raw = span / f64::from(count);
    let power = 10f64.powf(raw.log10().floor());
    let step = match raw / power {
        f if f < 1.5 => 1.,
        f if f < 3.5 => 2.,
        f if f < 7.5 => 5.,
        _ => 10.,
    } * power;
    let mut tick = (low / step).ceil() * step;
    let mut all = Vec::new();
    while tick <= high + step * 1e-9 && all.len() < 50 {
        all.push(if tick.abs() < step * 1e-9 { 0. } else { tick });
        tick += step;
    }
    all
}

/// The units y's ticks may be written in, for its kind: how much one is, its name, and whether a
/// space goes before the name. The tick's unit is the largest not over a step (the first when none).
fn tick_units(kind: YKind) -> &'static [(f64, &'static str, bool)] {
    match kind {
        YKind::Bytes => &[
            (1., "B", true),
            (1024., "KiB", true),
            (1_048_576., "MiB", true),
            (1_073_741_824., "GiB", true),
            (1_099_511_627_776., "TiB", true),
        ],
        YKind::Duration => &[(1., "ms", true), (1000., "s", true), (60_000., "m", true)],
        YKind::Share => &[(0.01, "%", false)],
        YKind::Number | YKind::Unknown => &[(1., "", false), (1e3, "k", false), (1e6, "M", false), (1e9, "G", false)],
    }
}

/// The ticks of an axis of values (y, or a number x) with their words: at a round step of one unit (200 MiB, 0.5 s, 2k), written in it
/// with as many decimals as the step needs, so that no two ticks read the same (not ticks of a
/// thousand written as 191 MiB, 381 MiB, nor of 0.2 ms written as 0 ms, 0 ms, 1 ms).
pub(crate) fn value_ticks(kind: YKind, low: f64, high: f64, count: u32) -> Vec<(f64, String)> {
    let units = tick_units(kind);
    let raw = (high - low) / f64::from(count.max(1));
    let (unit, name, spaced) = units.iter().rev().find(|(unit, ..)| *unit <= raw).copied().unwrap_or(units[0]);
    let all = ticks(low / unit, high / unit, count);
    let step = all.windows(2).map(|pair| pair[1] - pair[0]).fold(f64::INFINITY, f64::min);
    let decimals = decimals_for(step);
    all.into_iter()
        .map(|tick| {
            let words = match (tick == 0., name) {
                (true, "" | "k" | "M" | "G") => "0".to_owned(),
                _ if spaced => format!("{tick:.decimals$} {name}"),
                _ => format!("{tick:.decimals$}{name}"),
            };
            (tick * unit, words)
        })
        .collect()
}

/// The most decimals a tick is written with: as many as an f64 holds.
const DECIMALS_MOST: usize = 17;
/// The steps a time axis may tick at, in milliseconds, and how a tick is written.
const TIME_STEPS: [(i64, &str); 11] = [
    (1_000, "%H:%M:%S"),
    (10_000, "%H:%M:%S"),
    (60_000, "%H:%M"),
    (300_000, "%H:%M"),
    (900_000, "%H:%M"),
    (1_800_000, "%H:%M"),
    (3_600_000, "%H:%M"),
    (10_800_000, "%H:%M"),
    (21_600_000, "%m-%d %H:%M"),
    (86_400_000, "%m-%d"),
    (604_800_000, "%m-%d"),
];

/// Ticks of a time axis from `from` to `to` (milliseconds), at most `most`, on round local times,
/// each with its words.
pub(crate) fn time_ticks(from: i64, to: i64, most: usize) -> Vec<(i64, String)> {
    use chrono::TimeZone as _;
    if to <= from || most == 0 {
        return Vec::new();
    }
    let (step, format) = TIME_STEPS
        .iter()
        .copied()
        .find(|(step, _)| usize::try_from((to - from) / step).unwrap_or(usize::MAX) < most)
        .unwrap_or(TIME_STEPS[TIME_STEPS.len() - 1]);
    // Round to the step in local time: the offset from UTC taken off before rounding.
    let offset = chrono::Local
        .timestamp_millis_opt(from)
        .single()
        .map_or(0, |at| i64::from(at.offset().local_minus_utc()) * 1000);
    let first = ((from + offset + step - 1).div_euclid(step)) * step - offset;
    (0..)
        .map(|n| first + n * step)
        .take_while(|tick| *tick <= to)
        .take(most)
        .map(|tick| {
            let words = chrono::Local.timestamp_millis_opt(tick).single().map(|at| at.format(format).to_string());
            (tick, words.unwrap_or_default())
        })
        .collect()
}

/// A value as y's kind writes it.
pub(crate) fn value_text(kind: YKind, value: f64) -> String {
    match kind {
        YKind::Share => format!("{:.0}%", value * 100.),
        YKind::Bytes => super::table::size(value),
        YKind::Duration => {
            let ms = value.abs();
            let sign = if value < 0. { "-" } else { "" };
            if ms < 1000. {
                format!("{sign}{ms:.0} ms")
            } else if ms < 60_000. {
                format!("{sign}{:.1} s", ms / 1000.)
            } else {
                format!("{sign}{:.1} m", ms / 60_000.)
            }
        }
        YKind::Number | YKind::Unknown => {
            let size = value.abs();
            if size >= 1e9 {
                format!("{:.1}G", value / 1e9)
            } else if size >= 1e6 {
                format!("{:.1}M", value / 1e6)
            } else if size >= 1e4 {
                format!("{:.1}k", value / 1e3)
            } else if value.fract() == 0. {
                format!("{value:.0}")
            } else if size >= 10. {
                format!("{value:.1}")
            } else {
                format!("{value:.2}")
            }
        }
    }
}

/// The words of an x place: a time as a clock (or a date), a category's name, a number.
/// `step` is the least gap between two places: the words are as fine as it, so that no two places
/// read the same (a time to the millisecond when two are within a second).
pub(crate) fn x_text(kind: XKind, x: f64, categories: &[String], step: f64) -> String {
    use chrono::TimeZone as _;
    match kind {
        XKind::Time => {
            let format = if step < 1000. { "%m-%d %H:%M:%S%.3f" } else { "%m-%d %H:%M:%S" };
            chrono::Local.timestamp_millis_opt(millis(x)).single().map_or_default(|at| at.format(format).to_string())
        }
        XKind::Category => {
            usize::try_from(millis(x)).ok().and_then(|at| categories.get(at)).cloned().unwrap_or_default()
        }
        // One place alone: as a value is written.
        XKind::Number | XKind::Unknown if !step.is_finite() => value_text(YKind::Number, x),
        XKind::Number | XKind::Unknown => {
            let decimals = decimals_for(step);
            format!("{x:.decimals$}")
        }
    }
}

/// The least gap between two places in order (infinite when there are fewer than two).
pub(crate) fn least_step(places: &[f64]) -> f64 {
    places.windows(2).map(|pair| pair[1] - pair[0]).filter(|gap| *gap > 0.).fold(f64::INFINITY, f64::min)
}

/// Decimals enough to tell apart numbers `step` apart: none from 1 up, one for 0.5 or 0.2, two for
/// 0.05, and so on.
fn decimals_for(step: f64) -> usize {
    let mut decimals = 0;
    let mut scaled = step;
    while scaled.is_finite() && scaled > 0. && scaled < 1. - 1e-9 && decimals < DECIMALS_MOST {
        scaled *= 10.;
        decimals += 1;
    }
    decimals
}

/// Milliseconds as a time x.
#[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "a moment: well within what f64 holds exactly")]
pub(crate) fn from_millis(millis: i64) -> f64 {
    millis as f64
}

/// A time x as milliseconds.
#[expect(clippy::cast_possible_truncation, clippy::as_conversions, reason = "a time or a place: whole and in range")]
pub(crate) fn millis(x: f64) -> i64 {
    x.round() as i64
}

/// The points of a series as drawn: at most `most`, chosen by "largest triangle, three buckets" so
/// the shape (its peaks and its dips) is kept; the first and the last always.
pub(crate) fn sample(points: &[[f64; 2]], most: usize) -> Vec<[f64; 2]> {
    if most < 3 || points.len() <= most {
        return points.to_vec();
    }
    let buckets = most - 2;
    let size = float(points.len() - 2) / float(buckets);
    let mut kept = Vec::with_capacity(most);
    kept.push(points[0]);
    let mut chosen = 0;
    for bucket in 0..buckets {
        let start = bucket_edge(bucket, size) + 1;
        let end = (bucket_edge(bucket + 1, size) + 1).min(points.len() - 1);
        // The next bucket's average: the third corner of each triangle.
        let next_start = end;
        let next_end = (bucket_edge(bucket + 2, size) + 1).min(points.len());
        let next = &points[next_start..next_end.max(next_start + 1).min(points.len())];
        let count = float(next.len().max(1));
        let average = next.iter().fold([0., 0.], |sum, point| [sum[0] + point[0], sum[1] + point[1]]);
        let (ax, ay) = (average[0] / count, average[1] / count);
        let a = points[chosen];
        let best = (start..end.max(start + 1).min(points.len() - 1))
            .max_by(|i, j| {
                let area = |p: [f64; 2]| ((a[0] - ax) * (p[1] - a[1]) - (a[0] - p[0]) * (ay - a[1])).abs();
                area(points[*i]).total_cmp(&area(points[*j]))
            })
            .unwrap_or(start);
        kept.push(points[best]);
        chosen = best;
    }
    kept.push(points[points.len() - 1]);
    kept
}

/// Where the bucket `bucket` of `size` points begins.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    reason = "a place among the points: whole, not negative, within them"
)]
fn bucket_edge(bucket: usize, size: f64) -> usize {
    (float(bucket) * size).floor() as usize
}

/// The rows of the values' table: one for each place, the newest first, a value for each series
/// shown (none where it has no point near).
pub(crate) fn table_rows(chart: &Chart, shown: &[usize], places: &[f64]) -> Vec<(f64, Vec<Option<f64>>)> {
    places.iter().rev().map(|x| (*x, shown.iter().map(|at| value_at(&chart.series[*at], *x)).collect())).collect()
}

/// The words copied at the cursor: its x, then each series shown and its value, a tab between.
pub(crate) fn copied(chart: &Chart, shown: &[usize], x: f64, kinds: (XKind, YKind), step: f64) -> String {
    let mut words = vec![x_text(kinds.0, x, &chart.categories, step)];
    for at in shown {
        let series = &chart.series[*at];
        let value = value_at(series, x).map_or_else(String::new, |value| value_text(kinds.1, value));
        words.push(format!("{}={value}", series.title));
    }
    words.join("\t")
}

/// The last `count` values of a series, for its line in the side column.
pub(crate) fn spark(series: &Series, count: usize) -> Vec<f64> {
    let from = series.points.len().saturating_sub(count);
    series.points[from..].iter().map(|point| point[1]).collect()
}

/// A count as a number to divide with.
#[expect(clippy::cast_precision_loss, clippy::as_conversions, reason = "a count of points or places: far below 2^52")]
pub(crate) fn float(count: usize) -> f64 {
    count as f64
}

/// Points of a line, in parts of the plot.
pub(crate) type Points = Vec<(f32, f32)>;
/// A band: its top line, its bottom line, its color.
pub(crate) type Band = (Points, Points, Hsla);

/// A value as a part of the plot (0 to 1), for drawing.
#[expect(clippy::cast_possible_truncation, clippy::as_conversions, reason = "a part of the plot, near 0 to 1")]
fn part(value: f64) -> f32 {
    value as f32
}

/// Where `value` is from `low` (0) to `high` (1). Halved first, so that the length between two
/// numbers far apart (-1e308 and 1e308) is a number too; halving is exact, so it is the same as
/// `(value - low) / (high - low)` wherever that has no overflow. No length: 0.
pub(crate) fn place_in(value: f64, (low, high): (f64, f64)) -> f64 {
    let length = high / 2. - low / 2.;
    if length > 0. { (value / 2. - low / 2.) / length } else { 0. }
}

/// What a chart draws, in parts of its plot (0 to 1, from the top left): so the drawing does not
/// depend on the plot's size, and is tested apart from it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Scene {
    /// The y of each tick's line.
    pub(crate) grid: Vec<f32>,
    /// A line through points, in a color.
    pub(crate) lines: Vec<(Points, Hsla)>,
    /// A band between a top line and a bottom line, in a color.
    pub(crate) bands: Vec<Band>,
    /// A bar: its left, top, right and bottom, in a color.
    pub(crate) bars: Vec<([f32; 4], Hsla)>,
    /// A point, in a color, and whether it is the one at the cursor.
    pub(crate) dots: Vec<((f32, f32), Hsla, Dot)>,
    /// A line from the top to the bottom at an x (a mark, the cursor), in a color.
    pub(crate) rules: Vec<(f32, Hsla)>,
    /// A line from the left to the right at a y (a step of y's rule), in a color.
    pub(crate) levels: Vec<(f32, Hsla)>,
}

/// How a point is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dot {
    Plain,
    AtCursor,
}

/// What is needed to draw a chart.
pub(crate) struct Drawing<'a> {
    pub(crate) spec: &'a unifyterm_plugin::manifest::Chart,
    pub(crate) chart: &'a Chart,
    pub(crate) shown: &'a [usize],
    pub(crate) places: &'a [f64],
    /// The x shown from and to: the range chosen, or the places' first and last.
    pub(crate) span: (f64, f64),
    /// The y from and to.
    pub(crate) bounds: (f64, f64),
    /// The rule y names, when the manifest has it (0.26).
    pub(crate) rule: Option<&'a unifyterm_plugin::manifest::Rule>,
}

/// The color of the series `at` (a place among all the chart's series): its own, else the theme's in turn.
pub(crate) fn color_of(chart: &Chart, at: usize, theme: &Theme) -> Hsla {
    let color = chart.series.get(at).and_then(|series| series.color).unwrap_or_else(|| turn_color(at));
    crate::accent_of(Some(color), theme).unwrap_or_else(|| crate::solid(theme.muted()))
}

/// The theme's color of the series `at` that names none, in turn.
pub(crate) fn turn_color(at: usize) -> unifyterm_plugin::types::Color {
    use unifyterm_plugin::types::Color;
    const TURN: [Color; 6] = [Color::Cyan, Color::Magenta, Color::Yellow, Color::Green, Color::Blue, Color::Red];
    TURN[at % TURN.len()]
}

/// The x a chart shows from and to: for a time axis with ranges, the range chosen up to `now`;
/// else the first place to the last (one place: a little either side).
pub(crate) fn span_of(
    spec: &unifyterm_plugin::manifest::Chart,
    chart: &Chart,
    places: &[f64],
    now_ms: i64,
) -> (f64, f64) {
    let ranged = (spec.x.kind == XKind::Time)
        .then(|| spec.ranges.get(chart.range).and_then(|range| unifyterm_plugin::manifest::range_of(range)))
        .flatten();
    if let Some(range) = ranged {
        let to = from_millis(now_ms);
        return (to - from_millis(i64::try_from(range.as_millis()).unwrap_or(i64::MAX)), to);
    }
    match (places.first(), places.last()) {
        (Some(first), Some(last)) if last > first => (*first, *last),
        (Some(only), _) => (only - 0.5, only + 0.5),
        _ => (0., 1.),
    }
}

/// A mark's color: its own, blue when it names none.
pub(crate) fn mark_color(mark: &ChartMark, theme: &Theme) -> Hsla {
    crate::accent_of(Some(mark.color.unwrap_or(unifyterm_plugin::types::Color::Blue)), theme)
        .unwrap_or_else(|| crate::solid(theme.rule()))
}

/// The scene of a chart, the cursor at `at` (a place among the places).
pub(crate) fn scene(theme: &Theme, drawing: &Drawing<'_>, at: Option<usize>) -> Scene {
    let Drawing { spec, chart, shown, places, span, bounds, rule } = drawing;
    let category = spec.x.kind == XKind::Category;
    let count = float(places.len().max(1));
    let x_of = |x: f64| -> f32 { if category { part((x + 0.5) / count) } else { part(place_in(x, *span)) } };
    let y_of = |y: f64| -> f32 { part(1. - place_in(y, *bounds)) };
    let grid = value_ticks(spec.y.kind, bounds.0, bounds.1, 5).into_iter().map(|(tick, _)| y_of(tick)).collect();
    let mut scene = Scene { grid, ..Scene::default() };
    if let Some(rule) = rule {
        steps(theme, rule, *bounds, &mut scene);
    }
    for mark in &chart.marks {
        scene.rules.push((x_of(mark.x), mark_color(mark, theme).opacity(0.7)));
    }
    let base = bounds.0.max(0.).min(bounds.1);
    match spec.kind {
        ChartKind::Bar => {
            let width = 0.6 / count;
            for (place, x) in places.iter().enumerate() {
                let mut below = base;
                let cursor = at == Some(place);
                for (layer, series_at) in shown.iter().enumerate() {
                    let Some(value) = value_at(&chart.series[*series_at], *x) else { continue };
                    let color = color_of(chart, *series_at, theme).opacity(if cursor { 1. } else { 0.8 });
                    let center = x_of(*x);
                    let (from, to) = if spec.stacked {
                        let top = below + value;
                        let pair = (below, top);
                        below = top;
                        pair
                    } else {
                        // Side by side within the bar's width.
                        let each = width / float(shown.len().max(1));
                        let left = f64::from(center) - width / 2. + each * float(layer);
                        scene.bars.push((
                            [part(left), y_of(value.max(base)), part(left + each * 0.9), y_of(base.min(value))],
                            color,
                        ));
                        continue;
                    };
                    scene
                        .bars
                        .push(([center - part(width / 2.), y_of(to), center + part(width / 2.), y_of(from)], color));
                }
            }
        }
        ChartKind::Area if spec.stacked => {
            let mut below: Vec<f64> = vec![base; places.len()];
            for series_at in *shown {
                let series = &chart.series[*series_at];
                let top: Vec<f64> =
                    places.iter().zip(&below).map(|(x, low)| low + value_at(series, *x).unwrap_or(0.)).collect();
                let color = color_of(chart, *series_at, theme);
                let line = |values: &[f64]| -> Vec<(f32, f32)> {
                    places.iter().zip(values).map(|(x, y)| (x_of(*x), y_of(*y))).collect()
                };
                scene.bands.push((line(&top), line(&below), color.opacity(0.28)));
                scene.lines.push((line(&top), color));
                below = top;
            }
        }
        ChartKind::Area | ChartKind::Line => {
            for series_at in *shown {
                let series = &chart.series[*series_at];
                let drawn: Vec<(f32, f32)> =
                    sample(&series.points, DRAWN_MOST).iter().map(|point| (x_of(point[0]), y_of(point[1]))).collect();
                let color = color_of(chart, *series_at, theme);
                if spec.kind == ChartKind::Area {
                    let floor: Vec<(f32, f32)> = drawn.iter().map(|(x, _)| (*x, y_of(base))).collect();
                    scene.bands.push((drawn.clone(), floor, color.opacity(0.2)));
                }
                scene.lines.push((drawn, color));
                if let Some(rule) = rule {
                    over_steps(theme, rule, &series.points, &|point| (x_of(point[0]), y_of(point[1])), &mut scene);
                }
            }
        }
        ChartKind::Scatter | ChartKind::Unknown => {
            for series_at in *shown {
                let color = color_of(chart, *series_at, theme);
                for point in sample(&chart.series[*series_at].points, DRAWN_MOST) {
                    scene.dots.push(((x_of(point[0]), y_of(point[1])), color.opacity(0.75), Dot::Plain));
                }
            }
        }
    }
    // The cursor: a line, and each series' point there.
    if let Some(x) = at.and_then(|at| places.get(at)).copied().filter(|_| spec.kind != ChartKind::Bar) {
        scene.rules.push((x_of(x), crate::solid(theme.muted())));
        let mut below = base;
        for series_at in *shown {
            let Some(value) = value_at(&chart.series[*series_at], x) else { continue };
            let y = if spec.stacked && spec.kind == ChartKind::Area {
                below += value;
                below
            } else {
                value
            };
            scene.dots.push(((x_of(x), y_of(y)), color_of(chart, *series_at, theme), Dot::AtCursor));
        }
    }
    scene
}

/// The steps of y's rule within `bounds`: a faint band from each step to the next (or the top), and
/// a line at each, in its color; the base has no band.
fn steps(theme: &Theme, rule: &unifyterm_plugin::manifest::Rule, bounds: (f64, f64), scene: &mut Scene) {
    let y_of = |y: f64| -> f32 { part(1. - place_in(y.clamp(bounds.0, bounds.1), bounds)) };
    for (at, step) in rule.steps.iter().enumerate() {
        let top = rule.steps.get(at + 1).map_or(bounds.1, |next| next.from);
        if step.from >= bounds.1 || top <= bounds.0 {
            continue;
        }
        let Some(color) = crate::shade_of(Some(step.color), theme) else { continue };
        let (upper, lower) = (y_of(top), y_of(step.from));
        scene.bands.push((vec![(0., upper), (1., upper)], vec![(0., lower), (1., lower)], color.opacity(0.08)));
        if step.from > bounds.0 {
            scene.levels.push((lower, color.opacity(0.7)));
        }
    }
}

/// Each of `points` at or over the rule's first step, a dot (at `at`) in its step's color.
fn over_steps(
    theme: &Theme,
    rule: &unifyterm_plugin::manifest::Rule,
    points: &[[f64; 2]],
    at: &dyn Fn([f64; 2]) -> (f32, f32),
    scene: &mut Scene,
) {
    let Some(first) = rule.steps.first() else { return };
    for point in sample(points, DRAWN_MOST).into_iter().filter(|point| point[1] >= first.from) {
        let Some(shade) = crate::shade_of(rule.of_value(point[1]), theme) else { continue };
        scene.dots.push((at(point), shade, Dot::Plain));
    }
}

/// Paints `scene` in `bounds`: its grid, bands, lines, bars, rules and points.
fn paint(scene: &Scene, bounds: Bounds<Pixels>, grid: Hsla, window: &mut Window) {
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let at = |(x, y): (f32, f32)| point(px(left + x * width), px(top + y * height));
    for y in &scene.grid {
        window.paint_quad(fill(Bounds::new(point(px(left), px(top + y * height)), size(px(width), px(1.))), grid));
    }
    for (upper, lower, color) in &scene.bands {
        let mut path = PathBuilder::fill();
        let Some(first) = upper.first() else { continue };
        path.move_to(at(*first));
        for corner in upper.iter().skip(1).chain(lower.iter().rev()) {
            path.line_to(at(*corner));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, *color);
        }
    }
    for ([x0, y0, x1, y1], color) in &scene.bars {
        let corner = at((*x0, *y0));
        let far = at((*x1, *y1));
        window.paint_quad(fill(Bounds::from_corners(corner, far), *color));
    }
    for (line, color) in &scene.lines {
        let Some(first) = line.first() else { continue };
        let mut path = PathBuilder::stroke(px(1.6));
        path.move_to(at(*first));
        for corner in line.iter().skip(1) {
            path.line_to(at(*corner));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, *color);
        }
    }
    // On a whole pixel of the screen: a line between two would be drawn half in each, its color faded.
    let scale = window.scale_factor();
    for (y, color) in &scene.levels {
        let at = ((top + y * height) * scale).round() / scale;
        window.paint_quad(fill(Bounds::new(point(px(left), px(at)), size(px(width), px(1.))), *color));
    }
    for (x, color) in &scene.rules {
        let at = ((left + x * width) * scale).round() / scale;
        window.paint_quad(fill(Bounds::new(point(px(at), px(top)), size(px(1.), px(height))), *color));
    }
    for (center, color, dot) in &scene.dots {
        let radius = if *dot == Dot::AtCursor { 3.5 } else { 2.5 };
        let middle = at(*center);
        let corner = point(middle.x - px(radius), middle.y - px(radius));
        window.paint_quad(
            fill(Bounds::new(corner, size(px(radius * 2.), px(radius * 2.))), *color).corner_radii(px(radius)),
        );
    }
}

/// A series' last values as a small line in `color`, `width` by `height` pixels (the side column's).
pub(crate) fn spark_line(values: &[f64], color: Hsla, width: f32, height: f32) -> gpui::Div {
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let count = float(values.len().saturating_sub(1).max(1));
    // All the same: along the bottom.
    let line: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(at, value)| (part(float(at) / count), part(0.9 - place_in(*value, (least, most)) * 0.8)))
        .collect();
    let scene = Scene { lines: vec![(line, color)], ..Scene::default() };
    let canvas =
        gpui::canvas(|_, _, _| {}, move |bounds, (), window, _| paint(&scene, bounds, color, window)).size_full();
    div().w(px(width)).h(px(height)).flex_none().child(canvas)
}

/// The room around the plot for the axes' words.
const AXIS_LEFT: f32 = 62.;
const AXIS_BOTTOM: f32 = 24.;

/// The plot: the scene drawn, the axes' words, and what the cursor reads.
pub(crate) fn plot(theme: &Theme, drawing: &Drawing<'_>, at: Option<usize>, font: &str) -> gpui::Div {
    let colors = Colors::of(theme);
    let scene = scene(theme, drawing, at);
    let grid = colors.rule.opacity(0.6);
    let canvas =
        gpui::canvas(|_, _, _| {}, move |bounds, (), window, _| paint(&scene, bounds, grid, window)).size_full();
    let Drawing { spec, chart, places, span, bounds, .. } = drawing;
    let y_of = |y: f64| part(1. - place_in(y, *bounds));
    let y_words = value_ticks(spec.y.kind, bounds.0, bounds.1, 5).into_iter().map(|(tick, words)| {
        div()
            .absolute()
            .left(px(-AXIS_LEFT))
            .w(px(AXIS_LEFT - 8.))
            .top(relative(y_of(tick)))
            .mt(px(-7.))
            .flex()
            .justify_end()
            .text_size(px(10.5))
            .font_family(SharedString::from(font.to_owned()))
            .text_color(colors.muted)
            .child(SharedString::from(words))
    });
    let x_part = |x: f64| part(place_in(x, *span));
    let x_ticks: Vec<(f32, String)> = match spec.x.kind {
        XKind::Time => time_ticks(millis(span.0), millis(span.1), 6)
            .into_iter()
            .map(|(at, words)| (x_part(from_millis(at)), words))
            .collect(),
        XKind::Category => {
            let count = float(places.len().max(1));
            chart
                .categories
                .iter()
                .enumerate()
                .map(|(at, name)| (part((float(at) + 0.5) / count), name.clone()))
                .collect()
        }
        XKind::Number | XKind::Unknown => value_ticks(YKind::Number, span.0, span.1, 6)
            .into_iter()
            .map(|(tick, words)| (x_part(tick), words))
            .collect(),
    };
    let x_words = x_ticks.into_iter().filter(|(at, _)| (0. ..=1.).contains(at)).map(|(at, words)| {
        div()
            .absolute()
            .left(relative(at))
            .ml(px(-60.))
            .w(px(120.))
            .bottom(px(-AXIS_BOTTOM + 4.))
            .flex()
            .justify_center()
            .text_size(px(10.5))
            .font_family(SharedString::from(font.to_owned()))
            .text_color(colors.muted)
            .child(SharedString::from(words))
    });
    // Each mark's words at the top of its line, on the side with room.
    let mark_words = (spec.x.kind != XKind::Category)
        .then_some(chart.marks.iter())
        .into_iter()
        .flatten()
        .map(|mark| (x_part(mark.x), mark))
        .filter(|(at, _)| (0. ..=1.).contains(at))
        .map(|(at, mark)| {
            let words = div()
                .absolute()
                .top(px(2.))
                .max_w(px(160.))
                .truncate()
                .text_size(px(10.5))
                .text_color(mark_color(mark, theme))
                .child(SharedString::from(mark.text.clone()));
            if at > 0.75 { words.right(relative(1. - at)).mr(px(5.)) } else { words.left(relative(at)).ml(px(5.)) }
        });
    // What y is, above its words.
    let y_title = (!spec.y.title.is_empty()).then(|| {
        div()
            .absolute()
            .top(px(-26.))
            .left(px(-AXIS_LEFT))
            .w(px(AXIS_LEFT - 8.))
            .flex()
            .justify_end()
            .truncate()
            .text_size(px(10.5))
            .text_color(colors.muted)
            .child(SharedString::from(spec.y.title.clone()))
    });
    let readout = readout(theme, drawing, at, font);
    div().flex_1().min_h_0().relative().child(
        div()
            .absolute()
            .top(px(if spec.y.title.is_empty() { 14. } else { 28. }))
            .bottom(px(AXIS_BOTTOM + 4.))
            .left(px(AXIS_LEFT))
            .right(px(18.))
            .child(canvas)
            .children(y_title)
            .children(y_words)
            .children(x_words)
            .children(mark_words)
            .children(readout),
    )
}

/// The most of the drawing's height the cursor's card takes.
const CARD_SHARE: f32 = 0.85;

/// What the cursor reads: its x (and a mark near it), and each series shown's value there.
fn readout(theme: &Theme, drawing: &Drawing<'_>, at: Option<usize>, font: &str) -> Option<gpui::Div> {
    let colors = Colors::of(theme);
    let Drawing { spec, chart, places, shown, .. } = drawing;
    at.and_then(|at| places.get(at)).map(|x| {
        let step = least_step(places);
        let mark = chart.mark_near(*x, if step.is_finite() { step } else { 0. }).map(|mark| mark.text.clone());
        let mut head = x_text(spec.x.kind, *x, &chart.categories, step);
        // What x is, for a number or a category (a time says itself).
        if spec.x.kind != XKind::Time && !spec.x.title.is_empty() {
            head = format!("{}: {head}", spec.x.title);
        }
        if let Some(mark) = mark {
            head = format!("{head} · {mark}");
        }
        let rows = shown.iter().map(|series_at| {
            let series = &chart.series[*series_at];
            let value = value_at(series, *x).map_or_else(|| "–".to_owned(), |value| value_text(spec.y.kind, value));
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(div().size(px(8.)).rounded(px(2.)).bg(color_of(chart, *series_at, theme)))
                .child(div().flex_1().truncate().child(SharedString::from(series.title.clone())))
                .child(div().font_family(SharedString::from(font.to_owned())).child(SharedString::from(value)))
        });
        let right_half = places.len() > 1 && at.is_some_and(|at| at * 2 > places.len());
        div()
            .absolute()
            .top(px(8.))
            .when(right_half, |card| card.left(px(10.)))
            .when(!right_half, |card| card.right(px(10.)))
            .w(px(220.))
            // Within the drawing, however short (a chart under a table): what does not fit is cut;
            // each series' value is at the side too.
            .max_h(gpui::relative(CARD_SHARE))
            .overflow_hidden()
            .p_2()
            .rounded(px(8.))
            .bg(colors.panel)
            .border_1()
            .border_color(colors.edge)
            .text_size(px(12.))
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(colors.muted).child(SharedString::from(head)))
            .children(rows)
    })
}

/// The values as a table: a row for each place, the newest first.
pub(crate) fn values(
    theme: &Theme,
    drawing: &Drawing<'_>,
    at: Option<usize>,
    scroll: &ScrollHandle,
    font: &str,
) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::of(theme);
    let Drawing { spec, chart, shown, places, .. } = drawing;
    let cell = || div().w(px(120.)).flex_none().px_2().py(px(3.)).flex().justify_end();
    let head = div()
        .flex()
        .border_b_1()
        .border_color(colors.rule)
        .text_color(colors.muted)
        .text_size(px(12.))
        .child(div().w(px(170.)).flex_none().px_2().py(px(4.)).child(SharedString::from(spec.x.title.clone())))
        .children(
            shown.iter().map(|series_at| cell().child(SharedString::from(chart.series[*series_at].title.clone()))),
        );
    let newest = places.len().saturating_sub(1);
    let step = least_step(places);
    let rows = table_rows(chart, shown, places).into_iter().enumerate().map(|(place, (x, values))| {
        let cursor = at == Some(newest.saturating_sub(place));
        div()
            .flex()
            .text_size(px(12.5))
            .font_family(SharedString::from(font.to_owned()))
            .when(cursor, |row| row.bg(colors.well))
            .child(div().w(px(170.)).flex_none().px_2().py(px(3.)).child(SharedString::from(x_text(
                spec.x.kind,
                x,
                &chart.categories,
                step,
            ))))
            .children(values.into_iter().map(|value| {
                cell().child(SharedString::from(
                    value.map_or_else(|| "–".to_owned(), |value| value_text(spec.y.kind, value)),
                ))
            }))
    });
    div().id("chart-values").flex_1().min_h_0().overflow_y_scroll().track_scroll(scroll).child(head).children(rows)
}

#[cfg(test)]
mod tests;

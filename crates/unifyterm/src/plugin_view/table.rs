//! A plugin's `table` view (`docs/plan-plugins.md`, `table`): rows of the columns the view names,
//! as the plugin gives them (`rows/list`); sorted, searched and marked here; the row at the cursor
//! shown beside it when the view has details (`row/get`). What the keys do, how each kind of cell
//! is shown and sorted, and which columns fit are here, apart from the window, and tested.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use gpui::{FontWeight, Hsla, ScrollHandle, SharedString, div, prelude::*, px};
use serde_json::Value;
use unifyterm_plugin::manifest::{Column, ColumnKind};
use unifyterm_plugin::types::{Color, RowDetails, RowTone, RowsList, Tag};

use super::agenda::Click;
use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The width the details take beside the table.
pub(crate) const DETAILS_WIDTH: f32 = 300.;
/// The width a character takes in the table, about.
const CHAR_WIDTH: f32 = 7.5;
/// What a cell takes beside its words: its padding.
const CELL_PADDING: f32 = 20.;
/// The narrowest a growing column is drawn.
const GROW_LEAST: f32 = 160.;
/// A share's bar.
const BAR_WIDTH: f32 = 56.;

/// A move the keys ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    By(isize),
    First,
    Last,
}

/// What a key on the table asks for, when it asks for something of the table's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    Move(Move),
    /// The next column to sort by.
    Sort,
    /// The other way round.
    Reverse,
    /// The row at the cursor marked (or not), the cursor down.
    Mark,
    /// The details shown, or not.
    Details,
    /// The marks cleared.
    Unmark,
}

/// What a key asks of the table, `marked` rows being marked; none: another's (a search, the
/// plugin's actions, leaving).
pub(crate) fn asked_of(key: &Key, marked: usize) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        (_, Some('j')) | ("down", _) => Asked::Move(Move::By(1)),
        (_, Some('k')) | ("up", _) => Asked::Move(Move::By(-1)),
        (_, Some('g')) | ("home", _) => Asked::Move(Move::First),
        (_, Some('G')) | ("end", _) => Asked::Move(Move::Last),
        ("pagedown", _) => Asked::Move(Move::By(20)),
        ("pageup", _) => Asked::Move(Move::By(-20)),
        (_, Some('s')) => Asked::Sort,
        (_, Some('S')) => Asked::Reverse,
        (_, Some(' ')) | ("space", _) => Asked::Mark,
        ("enter", _) => Asked::Details,
        ("escape", _) if marked > 0 => Asked::Unmark,
        _ => return None,
    })
}

/// Which way a sort goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    Up,
    Down,
}

/// Whether the details show beside the table (when the view has them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Open {
    Shown,
    Hidden,
}

/// Which page is read: the first (the rows read anew), one more after the rows already read, or
/// the first again by itself (a refresh: the rows of the pages after it stay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    First,
    More,
    Again,
}

/// The table shown: its rows as read, the sort, the cursor, the marks, the details.
#[derive(Debug, Clone)]
pub(crate) struct Table {
    pub(crate) rows: Vec<unifyterm_plugin::types::Row>,
    /// There are more rows: the cursor for them.
    pub(crate) next: Option<String>,
    /// The row at the cursor, by its id: it stays on that row as rows are read again and sorted.
    cursor: Option<String>,
    /// The cursor's place among the rows shown, for when its row has gone.
    at: usize,
    /// The column sorted by (its place among the view's), and which way.
    pub(crate) sort: Option<(usize, Order)>,
    pub(crate) marked: BTreeSet<String>,
    /// The details of a row, as the plugin gave them.
    pub(crate) details: Option<(String, RowDetails)>,
    pub(crate) open: Open,
    /// How many pages and details were asked for: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    pub(crate) details_asked: u64,
    /// When the rows were last asked for: a table read again by itself is asked again after its wait.
    pub(crate) asked_at: Option<Instant>,
    /// How many rows the first page brought: a refresh replaces those, and keeps the rest.
    first_page: usize,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            next: None,
            cursor: None,
            at: 0,
            sort: None,
            marked: BTreeSet::new(),
            details: None,
            open: Open::Shown,
            asked: 0,
            details_asked: 0,
            asked_at: None,
            first_page: 0,
        }
    }
}

impl Table {
    /// A table for another view: nothing read, nothing chosen; the counts of what was asked go on,
    /// so that an answer to the view before is never taken for this one's.
    pub(crate) fn fresh(&self) -> Self {
        Self { asked: self.asked, details_asked: self.details_asked, ..Self::default() }
    }

    /// The same table, other rows coming (another filter): what was read goes at once, so that the
    /// rows of the filter before never show under this one; the sort, the cursor's row, the marks
    /// (let go as the rows come, those not among them) and the counts stay.
    pub(crate) fn other_rows(&self) -> Self {
        Self { rows: Vec::new(), next: None, details: None, first_page: 0, ..self.clone() }
    }

    /// The rows shown, as places among the rows read: those with `query` in a cell (case aside),
    /// in the order of the sort (the plugin's when none, or between rows equal by it).
    pub(crate) fn shown(&self, columns: &[Column], query: &str, now_ms: i64) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let mut shown: Vec<usize> = (0..self.rows.len())
            .filter(|at| {
                query.is_empty()
                    || columns.iter().any(|column| {
                        let cell = self.rows[*at].cells.get(&column.id).unwrap_or(&Value::Null);
                        cell_text(column.kind, cell, now_ms).to_lowercase().contains(&query)
                    })
            })
            .collect();
        if let Some((column, order)) = self.sort
            && let Some(column) = columns.get(column)
        {
            let key = |at: &usize| sort_key(column.kind, self.rows[*at].cells.get(&column.id).unwrap_or(&Value::Null));
            shown.sort_by(|a, b| {
                let ordered = key(a).cmp(&key(b));
                if order == Order::Down { ordered.reverse() } else { ordered }
            });
        }
        shown
    }

    /// The cursor's place among `shown`: its row's, else where it was (within the rows).
    pub(crate) fn at(&self, shown: &[usize]) -> usize {
        self.cursor
            .as_ref()
            .and_then(|id| shown.iter().position(|row| self.rows[*row].id == *id))
            .unwrap_or_else(|| self.at.min(shown.len().saturating_sub(1)))
    }

    /// The place among `shown` of the cursor's row, when `shown` has it.
    pub(crate) fn cursor_place(&self, shown: &[usize]) -> Option<usize> {
        self.cursor.as_ref().and_then(|id| shown.iter().position(|row| self.rows[*row].id == *id))
    }

    /// The row at the cursor.
    pub(crate) fn current<'a>(&'a self, shown: &[usize]) -> Option<&'a unifyterm_plugin::types::Row> {
        shown.get(self.at(shown)).map(|row| &self.rows[*row])
    }

    /// The cursor on the row at `place` among `shown`.
    pub(crate) fn put(&mut self, shown: &[usize], place: usize) {
        self.at = place.min(shown.len().saturating_sub(1));
        self.cursor = shown.get(self.at).map(|row| self.rows[*row].id.clone());
    }

    /// The cursor on the row `id`: there once the rows read have it.
    pub(crate) fn aim(&mut self, id: String) {
        self.cursor = Some(id);
    }

    /// Moves the cursor as `step` says among `shown`.
    pub(crate) fn step(&mut self, step: Move, shown: &[usize]) {
        let last = shown.len().saturating_sub(1);
        let place = match step {
            Move::By(by) => self.at(shown).saturating_add_signed(by).min(last),
            Move::First => 0,
            Move::Last => last,
        };
        self.put(shown, place);
    }

    /// A page came: the first replaces the rows, one more is added after them. The cursor stays on
    /// its row (or its place, the row gone); a mark of a row gone goes.
    pub(crate) fn read(&mut self, page: RowsList, which: Page) {
        match which {
            Page::First => {
                self.first_page = page.rows.len();
                self.rows = page.rows;
                self.next = page.next;
            }
            Page::More => {
                let known: BTreeSet<String> = self.rows.iter().map(|row| row.id.clone()).collect();
                self.rows.extend(page.rows.into_iter().filter(|row| !known.contains(&row.id)));
                self.next = page.next;
            }
            Page::Again => {
                // The first page anew; the rows of the pages read after it stay, and so does
                // where the next page begins.
                let new: BTreeSet<String> = page.rows.iter().map(|row| row.id.clone()).collect();
                let later: Vec<_> = self
                    .rows
                    .split_off(self.first_page.min(self.rows.len()))
                    .into_iter()
                    .filter(|row| !new.contains(&row.id))
                    .collect();
                let more_read = !later.is_empty();
                self.first_page = page.rows.len();
                self.rows = page.rows;
                self.rows.extend(later);
                if !more_read {
                    self.next = page.next;
                }
            }
        }
        let ids: BTreeSet<&str> = self.rows.iter().map(|row| row.id.as_str()).collect();
        self.marked.retain(|id| ids.contains(id.as_str()));
        if self.cursor.as_ref().is_some_and(|id| !ids.contains(id.as_str())) {
            self.cursor = None;
        }
    }

    /// The row at the cursor marked, or no longer; the cursor down.
    pub(crate) fn mark(&mut self, shown: &[usize]) {
        let Some(id) = self.current(shown).map(|row| row.id.clone()) else { return };
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
        self.step(Move::By(1), shown);
    }

    /// The next column of `count` to sort by: the first at first, after the last none again.
    pub(crate) fn sort_next(&mut self, count: usize) {
        self.sort = match self.sort {
            None if count > 0 => Some((0, Order::Up)),
            Some((column, _)) if column + 1 < count => Some((column + 1, Order::Up)),
            _ => None,
        };
    }

    /// The sort the other way round (by the first column when there was none).
    pub(crate) fn reverse(&mut self) {
        self.sort = match self.sort {
            Some((column, Order::Up)) => Some((column, Order::Down)),
            Some((column, Order::Down)) => Some((column, Order::Up)),
            None => Some((0, Order::Down)),
        };
    }

    /// Whether a table read again each `refresh` seconds is to be read now.
    pub(crate) fn due(&self, refresh: Option<u32>, now: Instant) -> bool {
        let Some(every) = refresh else { return false };
        self.asked_at.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(u64::from(every)))
    }

    /// Whether the cursor is on the last row of `shown` and the plugin has more.
    pub(crate) fn wants_more(&self, shown: &[usize]) -> bool {
        self.next.is_some() && !shown.is_empty() && self.at(shown) + 1 == shown.len()
    }
}

/// How a cell is sorted: numbers by number, words case aside; an empty cell last.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SortKey {
    Number(f64),
    Text(String),
    Empty,
}

impl Eq for SortKey {}

impl PartialOrd for SortKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SortKey {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Empty, Self::Empty) => Ordering::Equal,
            // An empty cell after anything; a number before words.
            (Self::Empty, _) | (Self::Text(_), Self::Number(_)) => Ordering::Greater,
            (_, Self::Empty) | (Self::Number(_), Self::Text(_)) => Ordering::Less,
        }
    }
}

/// A cell's number: a number, or words that are one.
fn number_of(cell: &Value) -> Option<f64> {
    match cell {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// A time cell: milliseconds since 1970, as a whole number or words that are one.
fn millis_of(cell: &Value) -> Option<i64> {
    match cell {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// A share from 0 to 1 as a width's part.
#[expect(clippy::cast_possible_truncation, clippy::as_conversions, reason = "kept from 0 to 1")]
fn share_part(share: f64) -> f32 {
    share.clamp(0., 1.) as f32
}

/// A tag cell: a word, or `{text, color}`.
pub(crate) fn tag_of(cell: &Value) -> Option<Tag> {
    match cell {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        other => serde_json::from_value(other.clone()).ok(),
    }
}

pub(crate) fn sort_key(kind: ColumnKind, cell: &Value) -> SortKey {
    match kind {
        ColumnKind::Number | ColumnKind::Time | ColumnKind::Bytes | ColumnKind::Share => {
            number_of(cell).map_or(SortKey::Empty, SortKey::Number)
        }
        ColumnKind::Tag => tag_of(cell).map_or(SortKey::Empty, |tag| SortKey::Text(tag.text.to_lowercase())),
        ColumnKind::Text | ColumnKind::Unknown => match cell {
            Value::String(text) if !text.is_empty() => SortKey::Text(text.to_lowercase()),
            Value::Number(number) => number.as_f64().map_or(SortKey::Empty, SortKey::Number),
            Value::Bool(yes) => SortKey::Text(yes.to_string()),
            Value::Null | Value::String(_) | Value::Array(_) | Value::Object(_) => SortKey::Empty,
        },
    }
}

/// How long ago `then` was at `now` (milliseconds): "12s", "3m", "5h", "4d"; one to come is "0s".
pub(crate) fn ago(then: i64, now: i64) -> String {
    let seconds = now.saturating_sub(then).max(0) / 1000;
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        3600..172_800 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// A size: "512 B", "1.5 KiB", "214 MiB", "2.1 GiB" (a decimal below ten).
pub(crate) fn size(bytes: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes.max(0.);
    let mut unit = 0;
    while value >= 1024. && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 || value >= 10. {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// A number as words: whole ones without a point.
fn number_text(number: f64) -> String {
    if number.fract() == 0. && number.abs() < 1e15 { format!("{number:.0}") } else { format!("{number}") }
}

/// A cell as the words shown: what cannot be read as its column's kind, nothing.
pub(crate) fn cell_text(kind: ColumnKind, cell: &Value, now_ms: i64) -> String {
    match kind {
        ColumnKind::Number => number_of(cell).map(number_text).unwrap_or_default(),
        ColumnKind::Time => millis_of(cell).map(|then| ago(then, now_ms)).unwrap_or_default(),
        ColumnKind::Bytes => number_of(cell).map(size).unwrap_or_default(),
        ColumnKind::Share => {
            number_of(cell).map(|share| format!("{:.0}%", share.clamp(0., 1.) * 100.)).unwrap_or_default()
        }
        ColumnKind::Tag => tag_of(cell).map(|tag| tag.text).unwrap_or_default(),
        ColumnKind::Text | ColumnKind::Unknown => match cell {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.as_f64().map(number_text).unwrap_or_default(),
            Value::Bool(yes) => yes.to_string(),
            Value::Null | Value::Array(_) | Value::Object(_) => String::new(),
        },
    }
}

/// Whether a column takes the width left over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    Grows,
    Fixed,
}

/// The width a column is drawn at, about: its title's or what its kind needs; a growing column
/// at least [`GROW_LEAST`].
fn width_of(column: &Column, fit: Fit) -> f32 {
    let letters = u16::try_from(column.title.chars().count()).map_or(f32::MAX, f32::from);
    let title = letters.mul_add(CHAR_WIDTH, CELL_PADDING);
    let content = match column.kind {
        ColumnKind::Number => 60.,
        ColumnKind::Time => 56.,
        ColumnKind::Bytes => 80.,
        ColumnKind::Share => BAR_WIDTH + 52.,
        ColumnKind::Tag => 110.,
        ColumnKind::Text | ColumnKind::Unknown => 120.,
    };
    let width = title.max(content);
    if fit == Fit::Grows { width.max(GROW_LEAST) } else { width }
}

/// How the column `at` of `columns` fits, `grows` being the growing one's place.
fn fit_of(at: usize, grows: usize) -> Fit {
    if at == grows { Fit::Grows } else { Fit::Fixed }
}

/// The column that takes the width left over: the first that says it grows, else the first.
pub(crate) fn growing(columns: &[Column]) -> usize {
    columns.iter().position(|column| column.grow).unwrap_or(0)
}

/// The columns drawn in `width` pixels, in order, and how many are not: the last go first, never
/// the first nor the growing one.
pub(crate) fn fitting(columns: &[Column], width: f32) -> (Vec<usize>, usize) {
    let grows = growing(columns);
    let mut kept: Vec<usize> = (0..columns.len()).collect();
    let total = |kept: &[usize]| kept.iter().map(|at| width_of(&columns[*at], fit_of(*at, grows))).sum::<f32>();
    while total(&kept) > width {
        let Some(place) = kept.iter().rposition(|at| *at != 0 && *at != grows) else { break };
        kept.remove(place);
    }
    let hidden = columns.len() - kept.len();
    (kept, hidden)
}

/// A row of a table in the side column: its first cell, its first tag, how it is marked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SideRow {
    pub(crate) id: String,
    pub(crate) first: String,
    pub(crate) tag: Option<Tag>,
    pub(crate) tone: Option<RowTone>,
}

/// The side column's rows of a table: those marked with a color first, the faint last, the rest
/// in the plugin's order.
pub(crate) fn side_rows(rows: &[unifyterm_plugin::types::Row], columns: &[Column], now_ms: i64) -> Vec<SideRow> {
    let tag_column = columns.iter().find(|column| column.kind == ColumnKind::Tag);
    let mut side: Vec<SideRow> = rows
        .iter()
        .map(|row| SideRow {
            id: row.id.clone(),
            first: columns
                .first()
                .map(|column| cell_text(column.kind, row.cells.get(&column.id).unwrap_or(&Value::Null), now_ms))
                .unwrap_or_default(),
            tag: tag_column.and_then(|column| row.cells.get(&column.id)).and_then(tag_of),
            tone: row.tone,
        })
        .collect();
    let rank = |row: &SideRow| match row.tone {
        Some(RowTone::Color(_)) => 0,
        None => 1,
        Some(RowTone::Faint) => 2,
    };
    side.sort_by_key(rank);
    side
}

/// How a table is drawn now.
pub(crate) struct Look<'a> {
    pub(crate) columns: &'a [Column],
    pub(crate) shown: &'a [usize],
    pub(crate) query: &'a str,
    pub(crate) now_ms: i64,
    /// The width the table has.
    pub(crate) width: f32,
    /// The keys are on the table (its edge shows).
    pub(crate) focused: bool,
    /// The rows marked.
    pub(crate) marked: &'a BTreeSet<String>,
    pub(crate) note: Option<(String, Hsla)>,
}

/// A tag's color: the theme's of its name; none, the muted one.
fn color_of(color: Option<Color>, theme: &Theme) -> Hsla {
    crate::accent_of(color, theme).unwrap_or_else(|| crate::solid(theme.muted()))
}

/// The words beside the table's title: how many rows, how many marked, which columns are hidden.
fn head_words(table: &Table, look: &Look<'_>, kept: &[usize]) -> String {
    use std::fmt::Write as _;
    let mut words = if look.shown.len() == table.rows.len() {
        format!("{} rows", look.shown.len())
    } else {
        format!("{} of {} rows", look.shown.len(), table.rows.len())
    };
    if !table.marked.is_empty() {
        let _ = write!(words, " · {} marked", table.marked.len());
    }
    let hidden: Vec<&str> =
        (0..look.columns.len()).filter(|at| !kept.contains(at)).map(|at| look.columns[at].title.as_str()).collect();
    if !hidden.is_empty() {
        let _ = write!(words, " · {} columns hidden: {}", hidden.len(), hidden.join(", "));
    }
    words
}

/// The box of a cell of the column `column`: as wide as its column, a number at the right.
fn cell_box(look: &Look<'_>, column: usize, grows: usize) -> gpui::Div {
    let kind = look.columns[column].kind;
    let cell = div().px(px(10.)).py(px(5.)).overflow_hidden().whitespace_nowrap().text_ellipsis();
    let cell = if column == grows {
        cell.flex_1().min_w(px(GROW_LEAST))
    } else {
        cell.flex_none().w(px(width_of(&look.columns[column], Fit::Fixed)))
    };
    if matches!(kind, ColumnKind::Number | ColumnKind::Time | ColumnKind::Bytes | ColumnKind::Share) {
        cell.flex().justify_end()
    } else {
        cell
    }
}

/// A cell drawn: a tag in its color, a share as a bar and a percentage, words otherwise (the
/// first cell in the row's color, marked rows with a dot).
fn cell(theme: &Theme, look: &Look<'_>, row: &unifyterm_plugin::types::Row, column: usize, grows: usize) -> gpui::Div {
    let colors = Colors::of(theme);
    let spec = &look.columns[column];
    let value = row.cells.get(&spec.id).unwrap_or(&Value::Null);
    let shown = cell_box(look, column, grows).text_size(px(13.));
    match spec.kind {
        ColumnKind::Tag => match tag_of(value) {
            Some(tag) => {
                let color = color_of(tag.color, theme);
                // The tag as wide as its words, not as its column.
                shown.flex().items_center().child(
                    div()
                        .px(px(7.))
                        .rounded(px(4.))
                        .text_size(px(12.))
                        .bg(color.opacity(0.16))
                        .text_color(color)
                        .child(SharedString::from(tag.text)),
                )
            }
            None => shown,
        },
        ColumnKind::Share => {
            let share = share_part(number_of(value).unwrap_or(0.));
            let fill = if share > 0.8 {
                colors.wrong
            } else if share > 0.5 {
                colors.waiting
            } else {
                colors.fine
            };
            let bar = div()
                .w(px(BAR_WIDTH))
                .h(px(6.))
                .rounded(px(3.))
                .bg(colors.well)
                .child(div().h_full().w(px(BAR_WIDTH * share)).rounded(px(3.)).bg(fill));
            shown.gap_2().items_center().child(bar).child(SharedString::from(cell_text(spec.kind, value, look.now_ms)))
        }
        _ => {
            let mut words = cell_text(spec.kind, value, look.now_ms);
            let first = column == 0;
            if first && look.marked.contains(&row.id) {
                words = format!("● {words}");
            }
            let ink = match row.tone {
                _ if spec.kind == ColumnKind::Time => colors.muted,
                Some(RowTone::Color(color)) if first => crate::accent_of(Some(color), theme).unwrap_or(colors.ink),
                _ => colors.ink,
            };
            shown.text_color(ink).child(SharedString::from(words))
        }
    }
}

/// The table: its head (the view's title, how many rows, the sort, what is hidden), the columns'
/// titles, then the rows.
pub(crate) fn table(
    theme: &Theme,
    table: &Table,
    title: &str,
    look: &Look<'_>,
    click: &dyn Fn(usize) -> Click,
    scroll: &ScrollHandle,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let (kept, _) = fitting(look.columns, look.width);
    let grows = growing(look.columns);
    let at = table.at(look.shown);
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(colors.rule)
        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(SharedString::from(title.to_owned())))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .text_color(colors.muted)
                .child(SharedString::from(head_words(table, look, &kept))),
        )
        .children(look.note.clone().map(|(text, color)| {
            div().ml_auto().min_w_0().truncate().text_size(px(12.)).text_color(color).child(SharedString::from(text))
        }));
    let titles = kept.iter().map(|column| {
        let sorted = table.sort.filter(|(by, _)| by == column);
        let arrow = match sorted {
            Some((_, Order::Up)) => " ↑",
            Some((_, Order::Down)) => " ↓",
            None => "",
        };
        cell_box(look, *column, grows)
            .text_size(px(12.))
            .text_color(if sorted.is_some() { colors.ink } else { colors.muted })
            .child(SharedString::from(format!("{}{arrow}", look.columns[*column].title)))
    });
    let title_row = div().flex().flex_none().border_b_1().border_color(colors.rule).children(titles);
    let rows = look.shown.iter().enumerate().map(|(place, row_at)| {
        let row = &table.rows[*row_at];
        div()
            .id(("table-row", place))
            .flex()
            .border_b_1()
            .border_color(colors.rule.opacity(0.5))
            .when(place == at, |line| line.bg(colors.well))
            .when(place == at && look.focused, |line| line.border_l_2().border_color(colors.accent))
            .when(row.tone == Some(RowTone::Faint), |line| line.opacity(0.5))
            .on_click(click(place))
            .children(kept.iter().map(|column| cell(theme, look, row, *column, grows)))
    });
    let empty = look.shown.is_empty().then(|| {
        let words = if table.rows.is_empty() {
            "No rows.".to_owned()
        } else {
            format!("No row has “{}”.", look.query.trim())
        };
        div().px_3().py_4().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(words))
    });
    let more = table.next.is_some().then(|| {
        div().px_3().py_2().text_size(px(12.)).text_color(colors.muted).child("More rows: the last row asks for them.")
    });
    div().flex_1().min_w_0().min_h_0().flex().flex_col().child(head).child(title_row).child(
        div()
            .id("table-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .border_1()
            .border_color(if look.focused { colors.accent.opacity(0.5) } else { gpui::transparent_black() })
            .children(rows)
            .children(empty)
            .children(more),
    )
}

/// The details of the row at the cursor, beside the table: its fields, its text.
pub(crate) fn details(theme: &Theme, table: &Table, current: Option<&str>, font: &str) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::of(theme);
    let shown = table.details.as_ref().filter(|(id, _)| Some(id.as_str()) == current).map(|(_, details)| details);
    let body = match shown {
        None => div().text_size(px(12.5)).text_color(colors.muted).child(if current.is_some() {
            "Reading…"
        } else {
            "No row chosen."
        }),
        Some(details) => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.))
                    .child(SharedString::from(details.title.clone())),
            )
            .children(details.fields.iter().map(|field| {
                div()
                    .flex()
                    .gap_2()
                    .text_size(px(12.5))
                    .child(
                        div()
                            .w(px(82.))
                            .flex_none()
                            .text_color(colors.muted)
                            .child(SharedString::from(field.label.clone())),
                    )
                    .child(div().min_w_0().child(SharedString::from(field.value.clone())))
            }))
            .children((!details.text.is_empty()).then(|| {
                div()
                    .mt_1()
                    .p_2()
                    .rounded(px(6.))
                    .bg(colors.well)
                    .text_size(px(11.5))
                    .font_family(SharedString::from(font.to_owned()))
                    .text_color(colors.muted)
                    .child(SharedString::from(details.text.clone()))
            })),
    };
    div()
        .id("table-details")
        .w(px(DETAILS_WIDTH))
        .flex_none()
        .h_full()
        .p_3()
        .overflow_y_scroll()
        .border_l_1()
        .border_color(colors.rule)
        .child(body)
}

#[cfg(test)]
mod tests;

//! A plugin's `table` view (`docs/plan-plugins.md`, `table`): rows of the columns the view names,
//! as the plugin gives them (`rows/list`); sorted, searched and marked here; the row at the cursor
//! shown beside it when the view has details (`row/get`). What the keys do, how each kind of cell
//! is shown and sorted, and which columns fit are here, apart from the window, and tested.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use std::ops::Range;

use gpui::{FontWeight, Hsla, SharedString, div, prelude::*, px};
use serde_json::Value;
use unifyterm_plugin::manifest::{Column, ColumnKind, Rule};
use unifyterm_plugin::types::{Color, RowDetails, RowTone, RowsList, TREND_MOST, Tag, TextCell};

use super::agenda::Click;
use crate::inbox::keys::Key;
use crate::inbox::look::Colors;
use crate::theme::Theme;

/// The widest the details are beside the table, when no share is given or chosen.
pub(crate) const DETAILS_WIDTH: f32 = 300.;
/// The most of the room those details take: in a narrow window the table keeps the other half.
const DETAILS_SHARE: f32 = 0.5;
/// How far `<` and `>` move the line between the table and its details (0.40): a twentieth of
/// the room.
const SHARE_STEP: f64 = 0.05;
/// A row's height: a line of 13 px words, the cells' padding and the rule under it. Every row is
/// this high, so the list draws only the rows in sight.
pub(crate) const ROW_HEIGHT: f32 = 32.;
/// The width a character takes in the table, about.
const CHAR_WIDTH: f32 = 7.5;
/// What a cell takes beside its words: its padding.
const CELL_PADDING: f32 = 20.;
/// The narrowest a growing column is drawn.
const GROW_LEAST: f32 = 160.;
/// A share's bar.
const BAR_WIDTH: f32 = 56.;
/// The widest a text cell's icon is drawn (0.38): a glyph or two; more is cut.
const ICON_WIDTH: f32 = 32.;
/// A trend cell's small line (0.26): its width and height.
const TREND_WIDTH: f32 = 84.;
const TREND_HEIGHT: f32 = 16.;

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
    /// The line between the table and its details moved by so many steps (0.40): one to the left
    /// (`<`, the details wider), or to the right (`>`, -1).
    Line(i8),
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
        (_, Some('<')) => Asked::Line(1),
        (_, Some('>')) => Asked::Line(-1),
        ("escape", _) if marked > 0 => Asked::Unmark,
        _ => return None,
    })
}

/// What a key asks of a table drawn as a tree (0.25).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Folding {
    /// The row at the cursor folded or opened; on a row with no rows under it, its parent folded.
    Row,
    /// Every row with rows under it folded; when every one is folded already, every row opened.
    All,
    /// A tree, or the rows flat.
    Shape,
}

/// What a key asks of a table drawn as a tree, when it is a folding key (`o`, `O`, `t`).
pub(crate) fn folding_of(key: &Key) -> Option<Folding> {
    if key.ctrl {
        return None;
    }
    match key.typed {
        Some('o') => Some(Folding::Row),
        Some('O') => Some(Folding::All),
        Some('t') => Some(Folding::Shape),
        _ => None,
    }
}

/// How a view says its table's rows are: flat, a tree (`"tree": true`), or a tree that opens flat
/// (`"tree": "flat"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rows {
    Flat,
    Tree,
    TreeOpenedFlat,
}

impl Rows {
    pub(crate) fn is_tree(self) -> bool {
        self != Self::Flat
    }
}

/// Whether a tree's rows are shown as one, or flat (`t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Tree,
    Flat,
}

/// The deepest a row is set in; deeper ones are set in as far.
pub(crate) const DEPTH_MOST: usize = 32;
/// How far a row is set in for each row above it.
pub(crate) const DEPTH_INDENT: f32 = 14.;

/// The rows read as a tree, as places among them: each row's parent, its children and the roots,
/// in the plugin's order. A row whose parent is not among the rows is a root (no row is lost); a
/// row whose parents come round to it is one too (a cycle is cut at its row read first).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Forest {
    pub(crate) parent: Vec<Option<usize>>,
    pub(crate) children: Vec<Vec<usize>>,
    pub(crate) roots: Vec<usize>,
    /// How many rows are above each.
    depths: Vec<usize>,
}

pub(crate) fn forest(rows: &[unifyterm_plugin::types::Row]) -> Forest {
    let links: Vec<(&str, Option<&str>)> = rows.iter().map(|row| (row.id.as_str(), row.parent.as_deref())).collect();
    forest_of(&links)
}

/// The rows read as a tree from each row's id and its parent's (a table's, a timeline's).
pub(crate) fn forest_of(links: &[(&str, Option<&str>)]) -> Forest {
    let rows = links;
    let mut place: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for (at, (id, _)) in rows.iter().enumerate() {
        place.entry(id).or_insert(at);
    }
    let mut parent: Vec<Option<usize>> = rows
        .iter()
        .enumerate()
        .map(|(at, (_, above))| above.and_then(|id| place.get(id).copied()).filter(|above| *above != at))
        .collect();
    // Each cycle cut at its row read first; every row walked up once (a chain of 5000 rows is
    // drawn each frame).
    let mut walk = vec![Walk::New; rows.len()];
    let mut path = Vec::new();
    for start in 0..rows.len() {
        let mut up = Some(start);
        while let Some(at) = up.filter(|at| walk[*at] == Walk::New) {
            walk[at] = Walk::OnPath;
            path.push(at);
            up = parent[at];
        }
        if let Some(seen) = up.filter(|at| walk[*at] == Walk::OnPath)
            && let Some(from) = path.iter().position(|at| *at == seen)
            && let Some(first) = path[from..].iter().min().copied()
        {
            parent[first] = None;
        }
        for at in path.drain(..) {
            walk[at] = Walk::Done;
        }
    }
    let mut children = vec![Vec::new(); rows.len()];
    let mut roots = Vec::new();
    for (at, above) in parent.iter().enumerate() {
        match above {
            Some(above) => children[*above].push(at),
            None => roots.push(at),
        }
    }
    let mut depths = vec![0; rows.len()];
    let mut left = roots.clone();
    while let Some(at) = left.pop() {
        for child in &children[at] {
            depths[*child] = depths[at] + 1;
            left.push(*child);
        }
    }
    Forest { parent, children, roots, depths }
}

/// Where a row is in [`forest`]'s walk up its parents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    New,
    OnPath,
    Done,
}

impl Forest {
    /// How many rows are above the row `at`.
    pub(crate) fn depth(&self, at: usize) -> usize {
        self.depths[at]
    }

    /// The row at the top of the row `at`'s tree.
    fn root(&self, at: usize) -> usize {
        std::iter::successors(Some(at), |above| self.parent[*above]).last().unwrap_or(at)
    }

    /// How many rows are under the row `at`, at any depth.
    pub(crate) fn under(&self, at: usize) -> usize {
        let mut count = 0;
        let mut left: Vec<usize> = self.children[at].clone();
        while let Some(next) = left.pop() {
            count += 1;
            left.extend(&self.children[next]);
        }
        count
    }
}

/// How a row of a tree is drawn: how deep, and whether rows are under it, open or folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outline {
    pub(crate) depth: usize,
    pub(crate) fold: Fold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    /// No row is under it.
    Leaf,
    Open,
    /// Folded, with so many rows under it.
    Folded(usize),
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
    /// The name the file the details name is kept under among the pictures (0.38): its path,
    /// when it last changed, and (0.40) how many pixels wide it was drawn, as read when the details
    /// came.
    pub(crate) details_file: Option<String>,
    /// How many pixels wide the file the details name was last asked to be drawn (0.40): drawn
    /// again when the details are made wider or narrower past a step.
    pub(crate) details_pixels: u32,
    pub(crate) open: Open,
    /// How many pages and details were asked for: an answer to one asked before the last is let go.
    pub(crate) asked: u64,
    pub(crate) details_asked: u64,
    /// When the rows were last asked for: a table read again by itself is asked again after its wait.
    pub(crate) asked_at: Option<Instant>,
    /// How many rows the first page brought: a refresh replaces those, and keeps the rest.
    first_page: usize,
    /// In a tree, the rows folded, by id: kept as rows are read again and filters change.
    pub(crate) folded: BTreeSet<String>,
    /// In a tree, whether `t` laid it flat or made it one; none: as the view says.
    pub(crate) shape: Option<Shape>,
    /// How many rows each filter keeps, by its name, as the first page last said (0.32): kept as
    /// another filter's rows come, so the chips do not blink.
    pub(crate) counts: BTreeMap<String, u64>,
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
            details_file: None,
            details_pixels: 0,
            open: Open::Shown,
            asked: 0,
            details_asked: 0,
            asked_at: None,
            first_page: 0,
            folded: BTreeSet::new(),
            shape: None,
            counts: BTreeMap::new(),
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
        Self { rows: Vec::new(), next: None, details: None, details_file: None, first_page: 0, ..self.clone() }
    }

    /// Whether a tree shows as one or flat now: as `t` left it, else as the view says.
    pub(crate) fn shape(&self, rows: Rows) -> Shape {
        self.shape.unwrap_or(if rows == Rows::TreeOpenedFlat { Shape::Flat } else { Shape::Tree })
    }

    /// Whether its rows show as a tree now: the view says they are one, and they are not flat now.
    pub(crate) fn as_tree(&self, rows: Rows) -> bool {
        rows.is_tree() && self.shape(rows) == Shape::Tree
    }

    /// The rows shown, as places among the rows read: those with `query` in a cell (case aside),
    /// in the order of the sort (the plugin's when none, or between rows equal by it). As a tree,
    /// each row under its parent, rows sorted among their siblings, those under a folded row left
    /// out; while searching, the rows found and the rows above them, none folded.
    pub(crate) fn shown(&self, columns: &[Column], query: &str, now_ms: i64, rows: Rows) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let found = |at: &usize| {
            query.is_empty()
                || columns.iter().any(|column| {
                    let cell = self.rows[*at].cells.get(&column.id).unwrap_or(&Value::Null);
                    cell_text(column.kind, cell, now_ms).to_lowercase().contains(&query)
                })
        };
        if !self.as_tree(rows) {
            let mut shown: Vec<usize> = (0..self.rows.len()).filter(found).collect();
            self.sort_places(&mut shown, columns);
            return shown;
        }
        let forest = forest(&self.rows);
        let searching = !query.is_empty();
        let mut kept = vec![!searching; self.rows.len()];
        if searching {
            for at in (0..self.rows.len()).filter(found) {
                for above in std::iter::successors(Some(at), |at| forest.parent[*at]) {
                    if std::mem::replace(&mut kept[above], true) {
                        break;
                    }
                }
            }
        }
        let ordered = |places: &[usize]| {
            let mut places: Vec<usize> = places.iter().copied().filter(|at| kept[*at]).collect();
            self.sort_places(&mut places, columns);
            places.reverse();
            places
        };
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

    /// `places` in the order of the sort; rows equal by it, or no sort, in the plugin's order.
    fn sort_places(&self, places: &mut [usize], columns: &[Column]) {
        if let Some((column, order)) = self.sort
            && let Some(column) = columns.get(column)
        {
            let key = |at: &usize| sort_key(column.kind, self.rows[*at].cells.get(&column.id).unwrap_or(&Value::Null));
            places.sort_by(|a, b| {
                let ordered = key(a).cmp(&key(b));
                if order == Order::Down { ordered.reverse() } else { ordered }
            });
        }
    }

    /// How each row of `shown` is drawn as a tree: how deep, open or folded (none folded while
    /// `query` is searched for).
    pub(crate) fn outline(&self, shown: &[usize], query: &str) -> Vec<Outline> {
        let forest = forest(&self.rows);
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

    /// The row at the cursor folded, or opened; on a row with none under it, the row above it
    /// folded and the cursor put there.
    pub(crate) fn fold(&mut self, shown: &[usize]) {
        let Some(at) = shown.get(self.at(shown)).copied() else { return };
        let forest = forest(&self.rows);
        if !forest.children[at].is_empty() {
            let id = self.rows[at].id.clone();
            if !self.folded.remove(&id) {
                self.folded.insert(id);
            }
        } else if let Some(above) = forest.parent[at] {
            let id = self.rows[above].id.clone();
            self.folded.insert(id.clone());
            self.cursor = Some(id);
        }
    }

    /// Every row with rows under it folded, the cursor put on the top of its tree; when every such
    /// row is folded already, every row opened.
    pub(crate) fn fold_all(&mut self, shown: &[usize]) {
        let forest = forest(&self.rows);
        let parents: BTreeSet<String> = (0..self.rows.len())
            .filter(|at| !forest.children[*at].is_empty())
            .map(|at| self.rows[at].id.clone())
            .collect();
        if parents.is_subset(&self.folded) {
            self.folded.clear();
            return;
        }
        self.folded.extend(parents);
        if let Some(at) = shown.get(self.at(shown)).copied() {
            self.cursor = Some(self.rows[forest.root(at)].id.clone());
        }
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
                self.counts = page.counts;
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
                self.counts = page.counts;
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
pub(crate) fn number_of(cell: &Value) -> Option<f64> {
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

/// A trend cell (0.26): its numbers, the last [`TREND_MOST`]; none for what is not numbers, or
/// fewer than two.
pub(crate) fn trend_of(cell: &Value) -> Option<Vec<f64>> {
    let Value::Array(all) = cell else { return None };
    let numbers: Option<Vec<f64>> = all.iter().skip(all.len().saturating_sub(TREND_MOST)).map(Value::as_f64).collect();
    numbers.filter(|numbers| numbers.len() >= 2 && numbers.iter().all(|number| number.is_finite()))
}

/// The number a cell's color is ruled by: a trend's last, else the cell as a number.
fn ruled_number(kind: ColumnKind, cell: &Value) -> Option<f64> {
    match kind {
        ColumnKind::Trend => trend_of(cell).and_then(|numbers| numbers.last().copied()),
        _ => number_of(cell),
    }
}

/// A tag cell: a word, or `{text, color}`.
pub(crate) fn tag_of(cell: &Value) -> Option<Tag> {
    match cell {
        Value::Null => None,
        Value::String(text) if text.is_empty() => None,
        other => serde_json::from_value(other.clone()).ok(),
    }
}

/// A text cell written as an object (0.38): its words, and its icon in its color. None for any
/// other cell, or an object without `text`.
pub(crate) fn text_cell_of(cell: &Value) -> Option<TextCell> {
    match cell {
        Value::Object(_) => serde_json::from_value(cell.clone()).ok(),
        _ => None,
    }
}

pub(crate) fn sort_key(kind: ColumnKind, cell: &Value) -> SortKey {
    match kind {
        ColumnKind::Number | ColumnKind::Time | ColumnKind::Bytes | ColumnKind::Share => {
            number_of(cell).map_or(SortKey::Empty, SortKey::Number)
        }
        ColumnKind::Tag => tag_of(cell).map_or(SortKey::Empty, |tag| SortKey::Text(tag.text.to_lowercase())),
        ColumnKind::Trend => ruled_number(kind, cell).map_or(SortKey::Empty, SortKey::Number),
        ColumnKind::Text | ColumnKind::Unknown => match cell {
            Value::String(text) if !text.is_empty() => SortKey::Text(text.to_lowercase()),
            Value::Number(number) => number.as_f64().map_or(SortKey::Empty, SortKey::Number),
            Value::Bool(yes) => SortKey::Text(yes.to_string()),
            Value::Object(_) => text_cell_of(cell)
                .filter(|written| !written.text.is_empty())
                .map_or(SortKey::Empty, |written| SortKey::Text(written.text.to_lowercase())),
            Value::Null | Value::String(_) | Value::Array(_) => SortKey::Empty,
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
        ColumnKind::Number => number_of(cell).map_or_default(number_text),
        ColumnKind::Time => millis_of(cell).map_or_default(|then| ago(then, now_ms)),
        ColumnKind::Bytes => number_of(cell).map_or_default(size),
        ColumnKind::Share => number_of(cell).map_or_default(|share| format!("{:.0}%", share.clamp(0., 1.) * 100.)),
        ColumnKind::Tag => tag_of(cell).map_or_default(|tag| tag.text),
        ColumnKind::Trend => ruled_number(kind, cell).map_or_default(number_text),
        ColumnKind::Text | ColumnKind::Unknown => match cell {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.as_f64().map_or_default(number_text),
            Value::Bool(yes) => yes.to_string(),
            // The words only: the icon is drawn, not searched, sorted or copied.
            Value::Object(_) => text_cell_of(cell).map_or_default(|written| written.text),
            Value::Null | Value::Array(_) => String::new(),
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
        ColumnKind::Trend => TREND_WIDTH + CELL_PADDING,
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

/// The width the details take beside a table that has `room` pixels with them: their `share` of
/// it (0.40: the person's, or the view's), kept within bounds; with none, at most
/// [`DETAILS_WIDTH`], at most half the room, as before.
pub(crate) fn details_width(room: f32, share: Option<f64>) -> f32 {
    let room = room.max(0.);
    match share {
        None => DETAILS_WIDTH.min(room * DETAILS_SHARE),
        #[expect(clippy::cast_possible_truncation, clippy::as_conversions, reason = "a share, within 0.2 to 0.8")]
        Some(share) => room * share_kept(share) as f32,
    }
}

/// `share` within the bounds a share of the room is kept in.
fn share_kept(share: f64) -> f64 {
    use unifyterm_plugin::manifest::{DETAILS_SHARE_LEAST, DETAILS_SHARE_MOST};
    if share.is_nan() { DETAILS_SHARE_LEAST } else { share.clamp(DETAILS_SHARE_LEAST, DETAILS_SHARE_MOST) }
}

/// The share the details take once `<` or `>` moved the line `by` steps from where it is, at `width`
/// of `room`: on the next step of [`SHARE_STEP`] that way, kept within bounds; the steps land on
/// round shares (0.45, 0.5), whatever the line was at.
pub(crate) fn share_moved(width: f32, room: f32, by: i8) -> f64 {
    let now = if room > 0. { f64::from(width / room) } else { 0.5 };
    let steps = now / SHARE_STEP;
    // The next step that way, not the one the line is on: from 0.47, `<` goes to 0.5, `>` to 0.45.
    let near = if by > 0 { (steps + 1e-6).floor() } else { (steps - 1e-6).ceil() };
    share_kept((near + f64::from(by)) * SHARE_STEP)
}

/// The share the details take when the line between them and the table is dragged to `x`, the two
/// taking the room from `left`, `room` wide; none while there is no room.
pub(crate) fn share_at(x: f32, left: f32, room: f32) -> Option<f64> {
    (room > 0.).then(|| share_kept(f64::from((left + room - x) / room)))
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
            first: columns.first().map_or_default(|column| {
                cell_text(column.kind, row.cells.get(&column.id).unwrap_or(&Value::Null), now_ms)
            }),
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
    /// As a tree: how each row shown is drawn (by its place among `shown`).
    pub(crate) outline: Option<&'a [Outline]>,
    /// The manifest's rules, which columns name (0.26).
    pub(crate) rules: &'a BTreeMap<String, Rule>,
}

/// What a table is drawn with in one frame, owned: the list that draws only the rows in sight
/// asks for them after the window has drawn the rest.
pub(crate) struct Frame {
    pub(crate) columns: Vec<Column>,
    pub(crate) shown: Vec<usize>,
    pub(crate) query: String,
    pub(crate) outline: Option<Vec<Outline>>,
    pub(crate) now_ms: i64,
    pub(crate) width: f32,
    pub(crate) focused: bool,
}

impl Frame {
    /// How the table is drawn in this frame.
    pub(crate) fn look<'a>(
        &'a self,
        marked: &'a BTreeSet<String>,
        rules: &'a BTreeMap<String, Rule>,
        note: Option<(String, Hsla)>,
    ) -> Look<'a> {
        Look {
            columns: &self.columns,
            shown: &self.shown,
            query: &self.query,
            now_ms: self.now_ms,
            width: self.width,
            focused: self.focused,
            marked,
            note,
            outline: self.outline.as_deref(),
            rules,
        }
    }
}

impl Look<'_> {
    /// The color the rule of `column` gives `cell`; none: no rule, or no number.
    fn ruled(&self, theme: &Theme, column: &Column, cell: &Value) -> Option<Hsla> {
        let rule = column.rule.as_ref().and_then(|name| self.rules.get(name))?;
        crate::ruled(Some(rule), ruled_number(column.kind, cell)?, theme)
    }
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
fn cell(
    theme: &Theme,
    look: &Look<'_>,
    row: &unifyterm_plugin::types::Row,
    (column, grows): (usize, usize),
    outline: Option<Outline>,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let spec = &look.columns[column];
    let value = row.cells.get(&spec.id).unwrap_or(&Value::Null);
    let shown = cell_box(look, column, grows).text_size(px(13.));
    // As a tree, the first cell is set in by its depth, after whether rows are under it.
    if let (0, Some(outline)) = (column, outline) {
        let depth = u16::try_from(outline.depth).map_or(f32::MAX, f32::from);
        let (marker, folded) = match outline.fold {
            Fold::Leaf => ("", None),
            Fold::Open => ("▾", None),
            Fold::Folded(under) => ("▸", Some(under)),
        };
        let ink = match row.tone {
            Some(RowTone::Color(color)) => crate::accent_of(Some(color), theme).unwrap_or(colors.ink),
            _ => colors.ink,
        };
        let dot = look.marked.contains(&row.id).then(|| div().flex_none().text_color(ink).child("● "));
        return shown
            .flex()
            .items_center()
            .pl(px(depth.mul_add(DEPTH_INDENT, 10.)))
            .child(div().flex_none().w(px(DEPTH_INDENT)).text_color(colors.muted).child(marker))
            .children(dot)
            .children(icon(theme, spec.kind, value, ink))
            .child(div().min_w_0().truncate().text_color(ink).child(SharedString::from(cell_text(
                spec.kind,
                value,
                look.now_ms,
            ))))
            .children(folded.map(|under| {
                div().flex_none().ml_1().text_size(px(11.5)).text_color(colors.muted).child(format!("+{under}"))
            }));
    }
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
        ColumnKind::Trend => match trend_of(value) {
            Some(numbers) => {
                let ink = look.ruled(theme, spec, value).unwrap_or(colors.ink);
                shown.flex().items_center().child(super::chart::spark_line(&numbers, ink, TREND_WIDTH, TREND_HEIGHT))
            }
            None => shown,
        },
        ColumnKind::Share => {
            let share = share_part(number_of(value).unwrap_or(0.));
            let ruled = look.ruled(theme, spec, value);
            let fill = ruled.unwrap_or(if share > 0.8 {
                colors.wrong
            } else if share > 0.5 {
                colors.waiting
            } else {
                colors.fine
            });
            let bar = div()
                .w(px(BAR_WIDTH))
                .h(px(6.))
                .rounded(px(3.))
                .bg(colors.well)
                .child(div().h_full().w(px(BAR_WIDTH * share)).rounded(px(3.)).bg(fill));
            let words = div().when_some(ruled, gpui::Styled::text_color);
            shown.gap_2().items_center().child(bar).child(words.child(SharedString::from(cell_text(
                spec.kind,
                value,
                look.now_ms,
            ))))
        }
        _ => words_cell(theme, look, row, column, shown),
    }
}

/// A cell of words (text, a number, a time, a size): the first in the row's color and with a dot
/// when the row is marked; a text cell's icon (0.38) in its color between the dot and the words,
/// which are cut, not it.
fn words_cell(
    theme: &Theme,
    look: &Look<'_>,
    row: &unifyterm_plugin::types::Row,
    column: usize,
    shown: gpui::Div,
) -> gpui::Div {
    let colors = Colors::of(theme);
    let spec = &look.columns[column];
    let value = row.cells.get(&spec.id).unwrap_or(&Value::Null);
    let words = cell_text(spec.kind, value, look.now_ms);
    let first = column == 0;
    let dot = first && look.marked.contains(&row.id);
    let ink = match row.tone {
        _ if spec.kind == ColumnKind::Time => colors.muted,
        Some(RowTone::Color(color)) if first => crate::accent_of(Some(color), theme).unwrap_or(colors.ink),
        _ if matches!(spec.kind, ColumnKind::Number | ColumnKind::Bytes) => {
            look.ruled(theme, spec, value).unwrap_or(colors.ink)
        }
        _ => colors.ink,
    };
    let Some(icon) = icon(theme, spec.kind, value, ink) else {
        let words = if dot { format!("● {words}") } else { words };
        return shown.text_color(ink).child(SharedString::from(words));
    };
    shown
        .flex()
        .items_center()
        .text_color(ink)
        .children(dot.then(|| div().flex_none().child("● ")))
        .child(icon)
        .child(div().min_w_0().truncate().child(SharedString::from(words)))
}

/// A text cell's icon (0.38), drawn before its words in its color (none: `ink`, the words'),
/// at most [`ICON_WIDTH`] wide; none for a cell without one.
fn icon(theme: &Theme, kind: ColumnKind, cell: &Value, ink: Hsla) -> Option<gpui::Div> {
    if !matches!(kind, ColumnKind::Text | ColumnKind::Unknown) {
        return None;
    }
    let written = text_cell_of(cell)?;
    let glyph = written.icon.filter(|icon| !icon.trim().is_empty())?;
    let color = crate::accent_of(written.icon_color, theme).unwrap_or(ink);
    Some(
        div()
            .flex_none()
            .max_w(px(ICON_WIDTH))
            .overflow_hidden()
            .whitespace_nowrap()
            .mr(px(6.))
            .text_color(color)
            .child(SharedString::from(glyph)),
    )
}

/// How many lines the table's list has: the rows shown, then a line when more rows can be read.
pub(crate) fn line_count(table: &Table, look: &Look<'_>) -> usize {
    look.shown.len() + usize::from(table.next.is_some())
}

/// The lines at `places` of the table's list ([`line_count`]): the rows there, and after the
/// rows the line that says more can be read.
pub(crate) fn lines(
    theme: &Theme,
    table: &Table,
    look: &Look<'_>,
    places: Range<usize>,
    click: &dyn Fn(usize) -> Click,
) -> Vec<gpui::AnyElement> {
    let (kept, _) = fitting(look.columns, look.width);
    let grows = growing(look.columns);
    let at = table.at(look.shown);
    places
        .map(|place| match look.shown.get(place) {
            Some(row_at) => match table.rows.get(*row_at) {
                Some(row) => row_line(theme, look, row, (place, at), (&kept, grows), click).into_any_element(),
                None => div().w_full().h(px(ROW_HEIGHT)).into_any_element(),
            },
            None => more_line(theme).into_any_element(),
        })
        .collect()
}

/// The row `row` at `place` among those shown (the cursor at `at`), its `kept` columns drawn.
fn row_line(
    theme: &Theme,
    look: &Look<'_>,
    row: &unifyterm_plugin::types::Row,
    (place, at): (usize, usize),
    (kept, grows): (&[usize], usize),
    click: &dyn Fn(usize) -> Click,
) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::of(theme);
    let outline = look.outline.and_then(|outline| outline.get(place)).copied();
    div()
        .id(("table-row", place))
        .flex()
        .w_full()
        .h(px(ROW_HEIGHT))
        .border_b_1()
        .border_color(colors.rule.opacity(0.5))
        .when(place == at, |line| line.bg(colors.well))
        .when(place == at && look.focused, |line| line.border_l_2().border_color(colors.accent))
        .when(row.tone == Some(RowTone::Faint), |line| line.opacity(0.5))
        .on_click(click(place))
        .children(kept.iter().map(|column| cell(theme, look, row, (*column, grows), outline)))
}

/// The line after the rows when the plugin has more.
fn more_line(theme: &Theme) -> gpui::Div {
    div()
        .w_full()
        .h(px(ROW_HEIGHT))
        .flex()
        .items_center()
        .px_3()
        .text_size(px(12.))
        .text_color(Colors::of(theme).muted)
        .child("More rows: the last row asks for them.")
}

/// The table: its head (the view's title, how many rows, the sort, what is hidden), the columns'
/// titles, then the rows: `rows`, the list that draws those in sight with [`lines`].
pub(crate) fn table(theme: &Theme, table: &Table, title: &str, look: &Look<'_>, rows: gpui::UniformList) -> gpui::Div {
    let colors = Colors::of(theme);
    let (kept, _) = fitting(look.columns, look.width);
    let grows = growing(look.columns);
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
    let edge = if look.focused { colors.accent.opacity(0.5) } else { gpui::transparent_black() };
    let body = if look.shown.is_empty() {
        let words = if table.rows.is_empty() {
            "No rows.".to_owned()
        } else {
            format!("No row has “{}”.", look.query.trim())
        };
        div()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(edge)
            .child(div().px_3().py_4().text_size(px(12.5)).text_color(colors.muted).child(SharedString::from(words)))
            .children(table.next.is_some().then(|| more_line(theme)))
            .into_any_element()
    } else {
        rows.flex_1().min_h_0().border_1().border_color(edge).into_any_element()
    };
    // A row wider than the table is cut at its edge, not drawn under the details.
    div().flex_1().min_w_0().min_h_0().overflow_hidden().flex().flex_col().child(head).child(title_row).child(body)
}

/// What is dragged when the line between a table and its details is (0.40): the view moves the
/// line as it is dragged ([`share_at`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct DetailsLine;

/// What follows the pointer while the line is dragged: nothing, the line itself moves.
struct Dragged;

impl Render for Dragged {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// How wide the line between a table and its details is to the pointer, which drags it.
const LINE_WIDTH: f32 = 5.;

/// The details of the row at the cursor, beside the table, `width` wide: its fields, then `body`
/// (its file or its text, which the view draws: [`crate::plugin_view`]); at their left the line
/// between them and the table, which the pointer drags (0.40).
pub(crate) fn details(
    theme: &Theme,
    table: &Table,
    current: Option<&str>,
    body: Option<gpui::AnyElement>,
    width: f32,
) -> gpui::Stateful<gpui::Div> {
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
            .children(body),
    };
    let line = div()
        .id("details-line")
        .w(px(LINE_WIDTH))
        .h_full()
        .flex_none()
        .cursor_col_resize()
        .on_drag(DetailsLine, |_, _, _, cx| cx.new(|_| Dragged));
    let pane = div()
        .id("table-details")
        .flex_1()
        .min_w_0()
        .h_full()
        .p_3()
        .overflow_y_scroll()
        .border_l_1()
        .border_color(colors.rule)
        .child(body);
    div().id("details-beside").w(px(width)).flex_none().h_full().flex().child(line).child(pane)
}

/// The room inside the details for what they draw (a picture, a page), at `width`: less the line
/// and the padding.
pub(crate) fn details_inside(width: f32) -> f32 {
    (width - LINE_WIDTH - 24.).max(0.)
}

#[cfg(test)]
mod tests;

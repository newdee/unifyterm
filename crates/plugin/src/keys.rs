//! The keys UnifyTerm takes before a plugin's actions. An action's key is pressed in the parts of
//! a view its `on` names ([`parts`]): an item's on the rows, a thread's or a message's in the
//! conversation, a view's in every part (after that part's own actions). There UnifyTerm's own
//! keys come first ([`taken_at`]); an action whose key is taken in every part it is pressed in never
//! runs in that view ([`taken`]).
//!
//! This is the one list: UnifyTerm's keys are tested against it, `ut plugin check` and the window
//! say an action's key that is taken, and a plugin's tests can ask [`taken_in`]. A change to it is
//! said in UnifyTerm's release notes: a key that was free may stop running an action.

use std::fmt;

use crate::manifest::{Manifest, Scope, View, ViewKind};

/// A key UnifyTerm takes before a plugin's action, and what it does there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub key: char,
    pub does: &'static str,
}

const fn key(key: char, does: &'static str) -> Taken {
    Taken { key, does }
}

/// In every part of every view: leaving, help, the search, the filters, the parts, the views.
pub const EVERYWHERE: [Taken; 11] = [
    key('q', "leave"),
    key('?', "help"),
    key('/', "search"),
    key('f', "next filter"),
    key('F', "filter before"),
    key('1', "to the views"),
    key('2', "to the list"),
    key('3', "to the conversation"),
    key('4', "to the writing"),
    key('[', "view before"),
    key(']', "next view"),
];

/// Left, to the list, where there is a part to the left of it: the conversation. On the list itself
/// nothing is to its left, and `h` is the plugin's there (0.36: files' "up a folder", beside `l`
/// "into the folder"); where the part's own keys move left (a chart's cursor, a calendar's day
/// before, a timeline's time cursor, the row of views) they take it first.
const LEFT: [Taken; 1] = [key('h', "left: to the list")];

/// Moving in a list: of rows, of messages.
const MOVES: [Taken; 4] =
    [key('j', "move down"), key('k', "move up"), key('g', "to the first"), key('G', "to the last")];

/// Where the inbox's own keys come before a plugin's (all but a table's, a log's, a chart's and a
/// calendar's rows): to the conversation, something new.
const INBOX: [Taken; 2] = [key('l', "to the conversation"), key('c', "write something new")];

/// The views, a row of pills: the one beside shows at once, `j` goes down to the list.
const VIEWS: [Taken; 6] = [
    key('h', "view before"),
    key('l', "next view"),
    key('g', "first view"),
    key('G', "last view"),
    key('j', "down to the list"),
    key('k', "nothing (the views are a row)"),
];

/// A sources view's entries: moving, and adding, changing and removing one (UnifyTerm draws the forms).
const SOURCES: [Taken; 9] = [
    key('j', "move down"),
    key('k', "move up"),
    key('g', "first entry"),
    key('G', "last entry"),
    key('a', "add an entry"),
    key('e', "change the entry"),
    key('x', "remove the entry"),
    key('y', "take an agent's proposal"),
    key('n', "decline an agent's proposal"),
];

/// A table with a chart under it (0.23): the part with the keys fills the view, or no longer.
const ZOOM: [Taken; 1] = [key('z', "the part fills the view, or no longer")];

const TABLE_ROWS: [Taken; 9] = [
    key('j', "move down"),
    key('k', "move up"),
    key('g', "first row"),
    key('G', "last row"),
    key('s', "sort"),
    key('S', "sort the other way"),
    key(' ', "mark the row"),
    // 0.40: the line between the table and its details moves left or right (ut-plugins 2026-12-10).
    key('<', "details wider"),
    key('>', "details narrower"),
];

/// A table drawn as a tree (0.25): folding, and the tree or the rows flat.
const TREE: [Taken; 3] =
    [key('o', "fold or open the row"), key('O', "fold or open every row"), key('t', "a tree or flat rows")];

/// A timeline's rows (0.26): moving, folding, and the cursor of time.
const TIMELINE: [Taken; 10] = [
    key('j', "move down"),
    key('k', "move up"),
    key('g', "first row"),
    key('G', "last row"),
    key('o', "fold or open the row"),
    key('O', "fold or open every row"),
    key('h', "time cursor left"),
    key('l', "time cursor right"),
    key('H', "time cursor 10 left"),
    key('L', "time cursor 10 right"),
];

/// A log with its volume over it (0.26): a stretch of time before or after.
const VOLUME: [Taken; 2] = [key('H', "stretch of time before"), key('L', "next stretch of time")];

const LOG_LINES: [Taken; 13] = [
    key(' ', "pause"),
    key('G', "follow the end"),
    key('g', "to the top"),
    key('n', "next hit"),
    key('N', "hit before"),
    // 0.37: & as in less; f is the next filter, as everywhere.
    key('&', "only the lines found"),
    key('v', "least level"),
    key('t', "times"),
    key('w', "wrap"),
    key('y', "copy"),
    key('o', "open again"),
    key('j', "line down"),
    key('k', "line up"),
];

const CHART: [Taken; 14] = [
    key('h', "cursor left"),
    key('l', "cursor right"),
    key('H', "cursor 10 left"),
    key('L', "cursor 10 right"),
    key('g', "to the first"),
    key('G', "to the last"),
    key('t', "values as a table"),
    key('y', "copy"),
    key('-', "shorter range"),
    key('+', "longer range"),
    key('=', "longer range"),
    // 0.37: a series is chosen and shown or hidden so, not by its number: 1-4 are the parts' keys.
    key('n', "next series"),
    key('N', "series before"),
    key(' ', "the series shown or hidden"),
];

const EVENTS: [Taken; 13] = [
    // 0.38: the days move as in the small month (j k a week, h l a day); the events as a log's hits.
    key('j', "a week on"),
    key('k', "a week back"),
    key('l', "next day"),
    key('h', "day before"),
    key('n', "next event"),
    key('N', "event before"),
    // 0.37: capitals a big step, as a timeline's and a log's; [ ] are the views, as everywhere.
    key('L', "next week"),
    key('H', "week before"),
    key('t', "today"),
    key('w', "day or week"),
    key('g', "first event"),
    key('G', "last event"),
    // The one key of every part a part takes for something else, on purpose: there is nothing to
    // search in a calendar ([`ON_PURPOSE`]).
    key('/', "nothing (a calendar is not searched)"),
];

/// The keys of every part ([`EVERYWHERE`]) a part's own list takes for something else, on purpose:
/// a calendar's `/`. Any other is a mistake: the key would do one thing in every part but that one
/// (0.37, ut-plugins 2026-12-09: `[` `]` moved a calendar's week and never switched the view).
pub const ON_PURPOSE: [char; 1] = ['/'];

const CONVERSATION: [Taken; 10] = [
    key('j', "next message"),
    key('k', "message before"),
    key('g', "first message"),
    key('G', "last message"),
    key('o', "quoted text shown or hidden"),
    key('y', "copy the message"),
    key('v', "select"),
    key('V', "select lines"),
    key('>', "quote into the answer"),
    key('t', "the files"),
];

/// A part of a view, where a key is pressed: the list of views, what the view lists (an inbox's
/// list, a table's rows, a log's lines, a chart, a calendar's events), the conversation (an inbox's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Views,
    Rows,
    Conversation,
    /// A sources view's entries (0.21).
    Sources,
    /// The chart under a table (0.23).
    Chart,
}

impl Part {
    /// The part as a sentence names it.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Views => "the list of views",
            Self::Rows => "the rows",
            Self::Conversation => "the conversation",
            Self::Sources => "the entries",
            Self::Chart => "the chart",
        }
    }
}

/// The parts of a view of `kind` where an action that is `on` this is pressed: an item's on the
/// rows, a thread's or a message's in the conversation (an inbox's only), a view's in every part
/// (after that part's own actions). None in a kind this version does not know.
#[must_use]
pub fn parts(kind: ViewKind, on: Scope) -> &'static [Part] {
    match (kind, on) {
        (ViewKind::Unknown, _)
        | (
            ViewKind::Agenda
            | ViewKind::Table
            | ViewKind::Log
            | ViewKind::Chart
            | ViewKind::Timeline
            | ViewKind::Sources,
            Scope::Thread | Scope::Message,
        ) => &[],
        (ViewKind::Sources, Scope::Item) => &[Part::Sources],
        (ViewKind::Sources, Scope::View) => &[Part::Views, Part::Sources],
        (_, Scope::Item) => &[Part::Rows],
        (ViewKind::Inbox, Scope::Thread | Scope::Message) => &[Part::Conversation],
        (ViewKind::Inbox, Scope::View) => &[Part::Views, Part::Rows, Part::Conversation],
        (ViewKind::Agenda | ViewKind::Table | ViewKind::Log | ViewKind::Chart | ViewKind::Timeline, Scope::View) => {
            &[Part::Views, Part::Rows]
        }
    }
}

/// The keys UnifyTerm takes first in `part` of a view of `kind`, each once: the part's own first
/// (what it does there), then the ones of every part. None in a part the kind has not.
#[must_use]
pub fn taken_at(kind: ViewKind, part: Part) -> Vec<Taken> {
    let lists: &[&[Taken]] = match (kind, part) {
        (ViewKind::Unknown, _)
        | (
            ViewKind::Agenda
            | ViewKind::Table
            | ViewKind::Log
            | ViewKind::Chart
            | ViewKind::Timeline
            | ViewKind::Sources,
            Part::Conversation,
        )
        | (ViewKind::Sources, Part::Rows)
        | (
            ViewKind::Inbox | ViewKind::Agenda | ViewKind::Table | ViewKind::Log | ViewKind::Chart | ViewKind::Timeline,
            Part::Sources,
        )
        | (_, Part::Chart) => &[],
        (_, Part::Views) => &[&VIEWS, &INBOX, &EVERYWHERE, &LEFT],
        (ViewKind::Sources, Part::Sources) => &[&SOURCES, &EVERYWHERE],
        (ViewKind::Inbox, Part::Rows) => &[&MOVES, &INBOX, &EVERYWHERE],
        (ViewKind::Inbox, Part::Conversation) => &[&CONVERSATION, &INBOX, &EVERYWHERE, &LEFT],
        (ViewKind::Agenda, Part::Rows) => &[&EVENTS, &EVERYWHERE],
        (ViewKind::Table, Part::Rows) => &[&TABLE_ROWS, &EVERYWHERE],
        (ViewKind::Log, Part::Rows) => &[&LOG_LINES, &EVERYWHERE],
        (ViewKind::Chart, Part::Rows) => &[&CHART, &EVERYWHERE],
        (ViewKind::Timeline, Part::Rows) => &[&TIMELINE, &EVERYWHERE],
    };
    each_once(lists)
}

/// The keys of `lists`, in order, each once.
fn each_once(lists: &[&[Taken]]) -> Vec<Taken> {
    let mut keys: Vec<Taken> = Vec::new();
    for key in lists.iter().flat_map(|list| list.iter()) {
        if !keys.iter().any(|kept| kept.key == key.key) {
            keys.push(*key);
        }
    }
    keys
}

/// The parts of `view` where an action that is `on` this is pressed: as [`parts`] for its kind,
/// and for a table with a chart under it (0.23) the chart too, where only the view's actions are.
#[must_use]
pub fn parts_of(view: &View, on: Scope) -> &'static [Part] {
    if view.chart_below().is_none() {
        return parts(view.kind, on);
    }
    match on {
        Scope::Item => &[Part::Rows],
        Scope::View => &[Part::Views, Part::Rows, Part::Chart],
        Scope::Thread | Scope::Message => &[],
    }
}

/// The keys UnifyTerm takes first in `part` of `view`: as [`taken_at`] for its kind; in a table with
/// a chart under it, the table's on the rows and the chart's on the chart, each with `z`; on the
/// rows of a table drawn as a tree, folding (0.25); on a log with its volume, its stretches (0.26).
#[must_use]
pub fn taken_at_of(view: &View, part: Part) -> Vec<Taken> {
    if view.log_volume() && part == Part::Rows {
        return each_once(&[&LOG_LINES, &VOLUME, &EVERYWHERE]);
    }
    let tree: &[Taken] = if view.tree() && part == Part::Rows { &TREE } else { &[] };
    if view.chart_below().is_none() {
        if tree.is_empty() {
            return taken_at(view.kind, part);
        }
        return each_once(&[&TABLE_ROWS, tree, &EVERYWHERE]);
    }
    let lists: &[&[Taken]] = match part {
        Part::Views => &[&VIEWS, &INBOX, &EVERYWHERE, &LEFT],
        Part::Rows => &[&TABLE_ROWS, tree, &ZOOM, &EVERYWHERE],
        Part::Chart => &[&CHART, &ZOOM, &EVERYWHERE, &LEFT],
        Part::Conversation | Part::Sources => &[],
    };
    each_once(lists)
}

/// The keys UnifyTerm takes first in every part of `view` where an action that is `on` this is
/// pressed: an action on one of them never runs in that view.
#[must_use]
pub fn taken_of(view: &View, on: Scope) -> Vec<Taken> {
    let parts = parts_of(view, on);
    let Some((first, rest)) = parts.split_first() else { return Vec::new() };
    taken_at_of(view, *first)
        .into_iter()
        .filter(|key| rest.iter().all(|part| taken_at_of(view, *part).iter().any(|other| other.key == key.key)))
        .collect()
}

/// The keys UnifyTerm takes first in every part where an action that is `on` this is pressed, in a
/// view of `kind`: an action on one of them never runs in that view. What each does is as in the
/// first of those parts. None where the action is never offered (a thread's in a table).
#[must_use]
pub fn taken(kind: ViewKind, on: Scope) -> Vec<Taken> {
    let parts = parts(kind, on);
    let Some((first, rest)) = parts.split_first() else { return Vec::new() };
    taken_at(kind, *first)
        .into_iter()
        .filter(|key| rest.iter().all(|part| taken_at(kind, *part).iter().any(|other| other.key == key.key)))
        .collect()
}

/// An action's key that UnifyTerm takes first in a part of a view the action stands on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub action: String,
    pub key: char,
    pub view: String,
    pub kind: ViewKind,
    /// Where it is taken; a view's action may still run in its view's other parts.
    pub part: Part,
    /// Whether the action is pressed in that part only: then it never runs in the view.
    pub everywhere: bool,
    pub does: &'static str,
}

impl fmt::Display for Clash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.kind {
            ViewKind::Inbox => "inbox",
            ViewKind::Agenda => "agenda",
            ViewKind::Table => "table",
            ViewKind::Log => "log",
            ViewKind::Chart => "chart",
            ViewKind::Timeline => "timeline",
            ViewKind::Sources => "sources",
            ViewKind::Unknown => "?",
        };
        let key = if self.key == ' ' { "space".to_owned() } else { self.key.to_string() };
        let part = if self.everywhere { String::new() } else { format!(", in {}", self.part.words()) };
        write!(f, "action {}: {key} is taken in view {} ({kind}){part}: {}", self.action, self.view, self.does)
    }
}

/// Each action key of `manifest` that UnifyTerm takes first, in each view the action stands on
/// (an action naming no views stands on every view) and each part of it where the action is
/// pressed, in the manifest's order.
#[must_use]
pub fn taken_in(manifest: &Manifest) -> Vec<Clash> {
    let mut clashes = Vec::new();
    for action in &manifest.actions {
        for key in action.every_key().filter_map(one_char) {
            taken_for(manifest, action, key, &mut clashes);
        }
    }
    clashes
}

/// The clashes of `action`'s key `key`, in each view and part it stands on, added to `clashes`.
fn taken_for(manifest: &Manifest, action: &crate::manifest::Action, key: char, clashes: &mut Vec<Clash>) {
    let stands_on = manifest.views.iter().filter(|view| action.views.is_empty() || action.views.contains(&view.id));
    for view in stands_on {
        let parts = parts_of(view, action.on);
        for part in parts {
            if let Some(found) = taken_at_of(view, *part).into_iter().find(|taken| taken.key == key) {
                clashes.push(Clash {
                    action: action.id.clone(),
                    key,
                    view: view.id.clone(),
                    kind: view.kind,
                    part: *part,
                    everywhere: parts.len() == 1,
                    does: found.does,
                });
            }
        }
    }
}

fn one_char(key: &str) -> Option<char> {
    let mut chars = key.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(views: &serde_json::Value, actions: &serde_json::Value) -> Manifest {
        serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "procs", "title": "Procs", "version": "0.1.0",
            "views": views, "actions": actions,
        }))
        .expect("a manifest")
    }

    #[test]
    fn an_item_s_key_a_table_moves_with_is_said() {
        let m = manifest(
            &serde_json::json!([{"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}]}]),
            &serde_json::json!([
                {"id": "end", "title": "End", "key": "k", "on": "item"},
                {"id": "force", "title": "Force end", "key": "K", "on": "item"},
                {"id": "none", "title": "No key", "on": "item"},
            ]),
        );
        let clashes = taken_in(&m);
        assert_eq!(clashes.len(), 1, "K is free, a keyless action is nothing: {clashes:?}");
        assert_eq!(clashes[0].to_string(), "action end: k is taken in view procs (table): move up");
    }

    #[test]
    fn an_action_naming_no_views_stands_on_every_view() {
        let m = manifest(
            &serde_json::json!([
                {"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}]},
                {"id": "out", "kind": "log", "title": "Output"},
                {"id": "cpu", "kind": "chart", "title": "CPU", "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "number"}}},
            ]),
            &serde_json::json!([
                {"id": "next", "title": "Next", "key": "n", "on": "item"},
                {"id": "only", "title": "Only", "key": "n", "on": "item", "views": ["procs"]},
            ]),
        );
        let said: Vec<String> = taken_in(&m).iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "action next: n is taken in view out (log): next hit",
                "action next: n is taken in view cpu (chart): next series"
            ],
            "n is free in a table; a chart chooses its series with it (0.37)"
        );
    }

    #[test]
    fn a_view_s_action_is_pressed_in_every_part_and_said_where_its_key_is_taken() {
        let m = manifest(
            &serde_json::json!([{"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}]}]),
            &serde_json::json!([
                {"id": "sweep", "title": "Sweep", "key": "s", "on": "view"},
                {"id": "close", "title": "Close", "key": "c", "on": "view"},
                {"id": "home", "title": "Home", "key": "g", "on": "view"},
            ]),
        );
        let said: Vec<String> = taken_in(&m).iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "action sweep: s is taken in view procs (table), in the rows: sort",
                "action close: c is taken in view procs (table), in the list of views: write something new",
                "action home: g is taken in view procs (table), in the list of views: first view",
                "action home: g is taken in view procs (table), in the rows: first row",
            ],
            "each part named: s and c still run in the other part"
        );
        let taken_everywhere = |key| taken(ViewKind::Table, Scope::View).iter().any(|taken| taken.key == key);
        assert!(taken_everywhere('g') && !taken_everywhere('s') && !taken_everywhere('c'), "only g runs nowhere");
        assert_eq!(parts(ViewKind::Inbox, Scope::View), [Part::Views, Part::Rows, Part::Conversation]);
        assert!(parts(ViewKind::Table, Scope::Thread).is_empty(), "never offered in a table");
    }
    #[test]
    fn each_key_is_listed_once_with_what_its_part_does() {
        let chart = taken(ViewKind::Chart, Scope::Item);
        assert_eq!(chart.iter().find(|taken| taken.key == 'h').map(|taken| taken.does), Some("cursor left"));
        assert_eq!(
            chart.iter().find(|taken| taken.key == '1').map(|taken| taken.does),
            Some("to the views"),
            "the part's key"
        );
        let log = taken(ViewKind::Log, Scope::Item);
        assert_eq!(log.iter().find(|taken| taken.key == 'f').map(|taken| taken.does), Some("next filter"));
        assert_eq!(log.iter().find(|taken| taken.key == '&').map(|taken| taken.does), Some("only the lines found"));
        assert!(taken(ViewKind::Table, Scope::Thread).is_empty(), "never offered in a table");
        assert_eq!(taken(ViewKind::Unknown, Scope::Item), []);
    }

    #[test]
    fn a_log_with_its_volume_takes_its_stretches_and_a_timeline_its_cursor_of_time() {
        // Kinds written, as a checked manifest has them.
        let volume = serde_json::json!([
            {"id": "out", "kind": "log", "title": "Out", "components": [{"type": "log", "volume": true}]},
            {"id": "plain", "kind": "log", "title": "Plain", "components": [{"type": "log"}]},
            {"id": "runs", "kind": "timeline", "title": "Runs", "components": [{"type": "timeline"}]}]);
        let keys = serde_json::json!([{"id": "late", "title": "Later", "key": "L", "on": "item"},
            {"id": "logs", "title": "Logs", "key": "l", "on": "item"}]);
        let said: Vec<String> = taken_in(&manifest(&volume, &keys)).iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "action late: L is taken in view out (log): next stretch of time",
                "action late: L is taken in view runs (timeline): time cursor 10 right",
                "action logs: l is taken in view runs (timeline): time cursor right",
            ],
            "a log without its volume leaves L to the plugin"
        );
    }

    #[test]
    fn the_edges_say_only_what_is_so() {
        let table =
            serde_json::json!({"id": "t", "kind": "table", "title": "T", "columns": [{"id": "a", "title": "A"}]});
        let space = serde_json::json!([{"id": "mark", "title": "Mark", "key": " ", "on": "item"}]);
        assert!(taken_in(&manifest(&serde_json::json!([]), &space)).is_empty(), "no views: it stands on none");
        let elsewhere = serde_json::json!([{"id": "a", "title": "A", "key": "k", "on": "item", "views": ["gone"]}]);
        assert!(taken_in(&manifest(&serde_json::json!([table]), &elsewhere)).is_empty(), "a view not there");
        let said: Vec<String> =
            taken_in(&manifest(&serde_json::json!([table]), &space)).iter().map(ToString::to_string).collect();
        assert_eq!(said, ["action mark: space is taken in view t (table): mark the row"]);
        let odd = serde_json::json!([{"id": "o", "kind": "map", "title": "Map"},
            {"id": "row", "kind": "log", "title": "Row", "opened": "from-item"}]);
        let both = serde_json::json!([{"id": "a", "title": "A", "key": "j", "on": "item"},
            {"id": "b", "title": "B", "key": "J", "on": "item"}]);
        let said: Vec<String> = taken_in(&manifest(&odd, &both)).iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            ["action a: j is taken in view row (log): line down"],
            "a kind not known takes nothing; J is not j"
        );
    }

    /// The whole list. A change here is a change plugins feel: say it in the release notes.
    #[test]
    fn the_list_as_released() {
        let shown = |kind, on| -> String { taken(kind, on).iter().map(|taken| taken.key).collect() };
        assert_eq!(shown(ViewKind::Table, Scope::Item), "jkgGsS <>q?/fF1234[]");
        assert_eq!(shown(ViewKind::Log, Scope::Item), " GgnN&vtwyojkq?/fF1234[]");
        assert_eq!(shown(ViewKind::Chart, Scope::Item), "hlHLgGty-+=nN q?/fF1234[]");
        assert_eq!(shown(ViewKind::Timeline, Scope::Item), "jkgGoOhlHLq?/fF1234[]");
        assert_eq!(shown(ViewKind::Agenda, Scope::Item), "jklhnNLHtwgG/q?fF1234[]");
        assert_eq!(shown(ViewKind::Agenda, Scope::View), "hlgGjkq?/fF1234[]");
        assert_eq!(shown(ViewKind::Inbox, Scope::Item), "jkgGlcq?/fF1234[]");
        assert_eq!(shown(ViewKind::Table, Scope::View), "gGjkq?/fF1234[]");
        assert_eq!(shown(ViewKind::Inbox, Scope::View), "lgGjkcq?/fF1234[]", "taken in all three parts");
        assert_eq!(shown(ViewKind::Inbox, Scope::Thread), "jkgGoyvV>tlcq?/fF1234[]h");
        assert_eq!(shown(ViewKind::Sources, Scope::Item), "jkgGaexynq?/fF1234[]");
        assert_eq!(shown(ViewKind::Sources, Scope::View), "gGjkq?/fF1234[]", "in the list of views and the entries");
        assert_eq!(shown(ViewKind::Sources, Scope::Thread), "", "a sources view has no conversation");
        assert_eq!(parts(ViewKind::Sources, Scope::View), [Part::Views, Part::Sources]);
    }

    /// Every key of every part means the same in each part: no part's own list takes one of
    /// [`EVERYWHERE`], but the ones in [`ON_PURPOSE`] (0.37).
    #[test]
    fn no_part_takes_a_key_of_every_part_for_something_else() {
        let parts: [(&str, &[Taken]); 14] = [
            ("MOVES", &MOVES),
            ("INBOX", &INBOX),
            ("VIEWS", &VIEWS),
            ("SOURCES", &SOURCES),
            ("ZOOM", &ZOOM),
            ("TABLE_ROWS", &TABLE_ROWS),
            ("TREE", &TREE),
            ("TIMELINE", &TIMELINE),
            ("VOLUME", &VOLUME),
            ("LOG_LINES", &LOG_LINES),
            ("CHART", &CHART),
            ("EVENTS", &EVENTS),
            ("CONVERSATION", &CONVERSATION),
            ("LEFT", &LEFT),
        ];
        let clashes: Vec<String> = parts
            .iter()
            .flat_map(|(name, keys)| keys.iter().map(move |taken| (name, taken)))
            .filter(|(_, taken)| EVERYWHERE.iter().any(|every| every.key == taken.key))
            .filter(|(_, taken)| !ON_PURPOSE.contains(&taken.key))
            .map(|(name, taken)| format!("{name}: {} ({})", taken.key, taken.does))
            .collect();
        assert!(clashes.is_empty(), "a part takes a key of every part: {clashes:?}");
        // And what is on purpose is so: the calendar's / only.
        assert!(EVENTS.iter().any(|taken| taken.key == '/'), "the calendar takes / on purpose");
    }

    #[test]
    fn a_table_with_a_chart_under_it_has_three_parts_and_z_in_two() {
        let with_chart: View = serde_json::from_value(serde_json::json!({
            "id": "procs", "title": "Processes", "kind": "table", "columns": [{"id": "a", "title": "A"}],
            "components": [{"type": "table"}, {"type": "detail"}, {"type": "chart", "follows": "row"}],
            "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}
        }))
        .expect("a view");
        let shown = |part| -> String { taken_at_of(&with_chart, part).iter().map(|taken| taken.key).collect() };
        assert_eq!(shown(Part::Rows), "jkgGsS <>zq?/fF1234[]");
        assert_eq!(shown(Part::Chart), "hlHLgGty-+=nN zq?/fF1234[]");
        assert_eq!(parts_of(&with_chart, Scope::View), [Part::Views, Part::Rows, Part::Chart]);
        assert_eq!(parts_of(&with_chart, Scope::Item), [Part::Rows], "an item's actions on the rows only");
        let on_view: String = taken_of(&with_chart, Scope::View).iter().map(|taken| taken.key).collect();
        assert_eq!(on_view, "gGq?/fF1234[]", "taken in all three");
        // The same table without its chart is as before.
        let mut plain = with_chart.clone();
        plain.components.clear();
        assert_eq!(taken_of(&plain, Scope::Item), taken(ViewKind::Table, Scope::Item));
        assert!(taken_at(ViewKind::Table, Part::Chart).is_empty(), "a part a kind has not");
    }

    #[test]
    fn every_key_of_an_action_is_checked_not_only_its_first() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "procs", "title": "Procs", "version": "0",
            "views": [{"id": "procs", "title": "Processes", "kind": "table", "columns": [{"id": "a", "title": "A"}],
                       "components": [{"type": "table"}, {"type": "chart"}],
                       "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}}],
            "actions": [{"id": "zero", "title": "Zero", "key": "q", "keys": ["q", "z"], "on": "view"}]
        }))
        .expect("a manifest");
        let (manifest, _) = manifest.check().expect("used");
        let keys: Vec<char> = taken_in(&manifest).iter().map(|clash| clash.key).collect();
        assert!(keys.contains(&'z'), "z, its second key, is said taken: {keys:?}");
    }

    #[test]
    fn a_view_action_on_z_is_said_taken_in_a_table_s_rows_and_chart() {
        let manifest: Manifest = serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "procs", "title": "Procs", "version": "0",
            "views": [{"id": "procs", "title": "Processes", "kind": "table", "columns": [{"id": "a", "title": "A"}],
                       "components": [{"type": "table"}, {"type": "chart"}],
                       "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}}],
            "actions": [{"id": "zero", "title": "Zero", "key": "z", "on": "view"}]
        }))
        .expect("a manifest");
        let parts: Vec<Part> = taken_in(&manifest).iter().map(|clash| clash.part).collect();
        assert_eq!(parts, [Part::Rows, Part::Chart], "taken there, free in the list of views");
        assert!(taken_in(&manifest).iter().all(|clash| !clash.everywhere));
    }

    #[test]
    fn a_tree_takes_o_big_o_and_t_on_its_rows_only_and_other_tables_do_not() {
        let columns = serde_json::json!([{"id": "a", "title": "A"}]);
        let chart = serde_json::json!({"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}});
        let m = manifest(
            &serde_json::json!([
                {"id": "tree", "title": "Tree", "kind": "table", "columns": columns,
                 "components": [{"type": "table", "tree": true}]},
                {"id": "both", "title": "Both", "kind": "table", "columns": columns, "chart": chart,
                 "components": [{"type": "stats"}, {"type": "table", "tree": true}, {"type": "chart"}]},
                {"id": "flat", "title": "Flat", "kind": "table", "columns": columns}
            ]),
            &serde_json::json!([
                {"id": "open", "title": "Open", "key": "o", "on": "item"},
                {"id": "top", "title": "Top", "key": "t", "on": "view"},
            ]),
        );
        let m = m.check().expect("used").0;
        let [tree, both, flat] = [&m.views[0], &m.views[1], &m.views[2]];
        let keys = |view: &View, part| -> String { taken_at_of(view, part).iter().map(|taken| taken.key).collect() };
        for key in ['o', 'O', 't'] {
            assert!(
                keys(tree, Part::Rows).contains(key) && keys(both, Part::Rows).contains(key),
                "{key} on a tree's rows"
            );
            assert!(!keys(flat, Part::Rows).contains(key), "{key}: free in a flat table");
            assert!(!keys(tree, Part::Views).contains(key), "{key}: not in the list of views");
        }
        assert!(keys(both, Part::Chart).contains('t'), "the chart's own t, as before");
        assert!(!keys(both, Part::Chart).contains('o'), "o is free on the chart");
        // The flat table's lists are as released, the tree's are them and its three.
        assert_eq!(
            keys(flat, Part::Rows),
            taken_at(ViewKind::Table, Part::Rows).iter().map(|taken| taken.key).collect::<String>()
        );
        let said: Vec<String> = taken_in(&m).iter().map(ToString::to_string).collect();
        assert!(
            said.contains(&"action open: o is taken in view tree (table): fold or open the row".to_owned()),
            "{said:?}"
        );
        assert!(said.iter().all(|line| !line.contains("view flat")), "{said:?}");
        // A view's t: taken on a tree's rows only; it still runs in the list of views.
        assert!(
            said.iter().any(|line| line.starts_with("action top: t is taken in view tree (table), in the rows")),
            "{said:?}"
        );
    }
}

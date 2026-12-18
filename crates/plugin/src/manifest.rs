//! What a plugin says it offers (its answer to `initialize`), and the rules UnifyTerm holds it
//! to before using any of it. A plugin that breaks a rule of the whole (its protocol, its name,
//! two views of one id) is not used; a single action or view that breaks one is left out, and
//! the plugin is told why in UnifyTerm's log and `ut plugin check`.

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::types::RowTone;

/// The longest a plugin's name may be: it names a settings table and a part of the secrets.
const NAME_MOST: usize = 32;
/// The longest a tool's name may be: with the plugin's name and `_` before it, agents' tools may
/// be named at most 64 characters.
const TOOL_NAME_MOST: usize = 31;
/// The most characters of a plugin's icon in the row of tabs ("飞", "📅", "GH").
const ICON_MOST: usize = 2;
/// The most keys a view may give itself.
pub const VIEW_KEYS_MOST: usize = 2;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub protocol: u32,
    /// Small letters, digits and `-`: `[plugins.NAME]`, the secrets' part, the tools' prefix.
    pub name: String,
    /// As shown: "Feishu".
    pub title: String,
    pub version: String,
    /// Its mark in the row of tabs: one or two characters. None (or too long): the title's first.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Its color, one of the theme's: the mark and what is chosen in its views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<crate::types::Color>,
    #[serde(default)]
    pub views: Vec<View>,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// Rules of colors by name (0.26): a table's columns, a chart's y, the line of numbers and a
    /// timeline name one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Rule>,
    /// What it was started for, said back (0.41): only `web` is read, and a plugin started for the
    /// web that does not say it is not used there (it would run as if checked: no rows, and the
    /// window's files written).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_for: Option<crate::types::StartedFor>,
}

/// A rule of colors (0.26): a value's color by the step it reaches, or a state's by its word.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    /// Below the first step; none: the plain ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<RowTone>,
    /// From each step's `from` up, its color: kept in the order of `from`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// Words of a state and their colors, from the least pressing to the most (a timeline's).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<StateColor>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub from: f64,
    pub color: RowTone,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StateColor {
    pub state: String,
    pub color: RowTone,
}

impl Rule {
    /// The color of `value`: the highest step it reaches, else the base; none: the plain ink.
    #[must_use]
    pub fn of_value(&self, value: f64) -> Option<RowTone> {
        self.steps.iter().rev().find(|step| value >= step.from).map(|step| step.color).or(self.base)
    }

    /// The color of a state's word; none for a word not named.
    #[must_use]
    pub fn of_state(&self, state: &str) -> Option<RowTone> {
        self.states.iter().find(|named| named.state == state).map(|named| named.color)
    }

    /// How pressing a state is: its place among the states (the last the most); a word not named
    /// is the least.
    #[must_use]
    pub fn weight(&self, state: &str) -> usize {
        self.states.iter().position(|named| named.state == state).map_or(0, |at| at + 1)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    /// How it is drawn. May be left out where `components` is given (0.21); an older UnifyTerm
    /// needs it, so a plugin for them writes it all the same.
    #[serde(default)]
    pub kind: ViewKind,
    pub title: String,
    /// What it is made of (0.21): drawn as one of the layouts [`Manifest::check`] knows, else as its
    /// kind. None: as its kind, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Component>,
    /// The filters, in order ("All", "Unread", "@me"); the first is shown first. None: no row of filters.
    #[serde(default)]
    pub filters: Vec<String>,
    /// Each row begins with a circle holding its title's first character (people, chats).
    #[serde(default)]
    pub initials: bool,
    /// Where it may be shown: in place of the terminal only, or also in the narrow column at its
    /// right while the terminal is used.
    #[serde(default)]
    pub place: Place,
    /// The keys that open it, as the plugin would have them (`ctrl-alt-f`): only Ctrl-Alt with a
    /// letter or digit, or F1 to F12, at most [`VIEW_KEYS_MOST`]; the settings may change them
    /// (`[plugins.NAME.view_keys]`), and one another command has is not given.
    #[serde(default)]
    pub keys: Vec<String>,
    /// A table's columns, in order: what each row's cells are read as.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<Column>,
    /// A table: the row chosen is shown beside it (`row/get`).
    #[serde(default)]
    pub details: bool,
    /// A table with details (0.40): the share of the room beside the table they take,
    /// [`DETAILS_SHARE_LEAST`] to [`DETAILS_SHARE_MOST`] (0.5: half), for details that are the
    /// thing itself (a picture, a page); none: 300 px at most, at most half, as before. The person
    /// moves the line between them (`<` `>`, or by dragging it), and that is kept for the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details_share: Option<f64>,
    /// A table: read again each so many seconds while it shows ([`REFRESH_LEAST`] to
    /// [`REFRESH_MOST`]); none: when the plugin says it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<u32>,
    /// A chart: what it draws and how its axes read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<Chart>,
    /// How it is reached: directly (the plugins' panel, its keys, the list of views), or only from
    /// a row by an action's `open`, for a view of one item (a container's log, its CPU).
    #[serde(default)]
    pub opened: Opened,
    /// What agents may do with it (0.22): read it through the made `<plugin>_read`, or nothing.
    #[serde(default, skip_serializing_if = "ViewAgents::is_none")]
    pub agents: ViewAgents,
}

/// Whether agents may read a view. A word this version does not know is nothing, and said.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ViewAgents {
    #[default]
    None,
    Read,
    #[serde(other)]
    Unknown,
}

impl ViewAgents {
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

impl View {
    /// Whether it is listed (the plugins' panel, the list of views, keys of its own): not one opened
    /// only from a row.
    pub fn listed(&self) -> bool {
        self.opened == Opened::Directly
    }

    /// Whether it has a writing part, where its components say: `Some` when it names them (a
    /// composer or none), `None` when it does not (as its kind and its actions have it).
    #[must_use]
    pub fn composer(&self) -> Option<bool> {
        (!self.components.is_empty()).then(|| self.components.contains(&Component::Composer))
    }

    /// What the chart under its table is of, when it is a table with a chart under it (0.23).
    #[must_use]
    pub fn chart_below(&self) -> Option<Follows> {
        if self.kind != ViewKind::Table {
            return None;
        }
        self.components.iter().find_map(|component| match component {
            Component::Chart { follows } => Some(*follows),
            _ => None,
        })
    }

    /// Whether its table's rows are drawn as a tree (0.25): a table that says so, whether it opens
    /// as one or flat.
    #[must_use]
    pub fn tree(&self) -> bool {
        self.kind == ViewKind::Table
            && self
                .components
                .iter()
                .any(|component| matches!(component, Component::Table { tree } if *tree != Tree::No))
    }

    /// Whether its tree opens flat (`"tree": "flat"`): rows sorted over the whole table first.
    #[must_use]
    pub fn opens_flat(&self) -> bool {
        self.tree() && self.components.contains(&Component::Table { tree: Tree::Flat })
    }

    /// Whether its log has the volume of its lines over it (0.26).
    #[must_use]
    pub fn log_volume(&self) -> bool {
        self.kind == ViewKind::Log && self.components.contains(&Component::Log { volume: true })
    }

    /// The rule whose states color its timeline, when it is one that names one (0.26).
    #[must_use]
    pub fn timeline_states(&self) -> Option<&str> {
        self.components.iter().find_map(|component| match component {
            Component::Timeline { states } => states.as_deref(),
            _ => None,
        })
    }

    /// What the line of numbers over it is of, when it has one (0.25).
    #[must_use]
    pub fn stats(&self) -> Option<Follows> {
        self.components.iter().find_map(|component| match component {
            Component::Stats { follows } => Some(*follows),
            _ => None,
        })
    }

    /// Whether agents may propose its entries (a sources view that says so).
    #[must_use]
    pub fn proposals(&self) -> bool {
        self.components.iter().any(|component| matches!(component, Component::Sources { proposals: true, .. }))
    }

    /// The fields of its sources and those that may be changed, when it is a sources view.
    #[must_use]
    pub fn sources(&self) -> Option<(&[Field], &[String])> {
        self.components.iter().find_map(|component| match component {
            Component::Sources { fields, editable, .. } => Some((fields.as_slice(), editable.as_slice())),
            _ => None,
        })
    }
}

/// A part a view is made of (0.21). A type this version does not know is read, and the view drawn
/// as its kind.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Component {
    /// A line an entry (`items/list`).
    List,
    /// The entry chosen (`thread/get`, or `row/get` beside a table).
    Detail,
    /// Writing, for an action whose input is `compose`.
    Composer,
    /// Rows of the view's columns (`rows/list`).
    Table {
        /// Its rows as a tree, each under the row its `parent` names (0.25).
        #[serde(default, skip_serializing_if = "Tree::is_no")]
        tree: Tree,
    },
    /// A line of numbers over the rest (`stats/get`; 0.25): first, before one of the layouts.
    Stats {
        /// What the numbers are of: the whole view, or the row at the cursor of its table.
        #[serde(default)]
        follows: Follows,
    },
    /// The person's own entries: listed, added, changed, removed (`sources/*`).
    Sources {
        fields: Vec<Field>,
        /// The fields that may be changed; none: an entry is removed and added again.
        #[serde(default)]
        editable: Vec<String>,
        /// Agents may propose entries, which the person takes or not (0.22).
        #[serde(default)]
        proposals: bool,
    },
    /// Series drawn as the view's `chart` says (`series/list`, `chart/points`; 0.23).
    Chart {
        /// What the chart is of: the whole view, or the row at the cursor of the table above it.
        #[serde(default)]
        follows: Follows,
    },
    /// Lines that keep coming (`log/open`; 0.23).
    Log {
        /// Over the lines, how many came in each stretch of time, by level (0.26).
        #[serde(default)]
        volume: bool,
    },
    /// Rows of segments of states over time (`spans/list`; 0.26).
    Timeline {
        /// The rule whose states color the segments.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        states: Option<String>,
    },
    /// The events of a day or a week (`events/list`; 0.23).
    Calendar,
    #[serde(other)]
    Unknown,
}

/// Whether a table's rows are a tree (0.25), and how it opens: written `true` (a tree), `"flat"` (a
/// tree, shown flat first: the busiest rows of the whole table first) or `false`. Another word is a
/// tree, and said.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(from = "TreeWritten", into = "TreeWritten")]
pub enum Tree {
    #[default]
    No,
    Shown,
    Flat,
    Unknown,
}

impl Tree {
    #[expect(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
    fn is_no(&self) -> bool {
        *self == Self::No
    }
}

/// How `tree` is written: yes or no, or a word.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum TreeWritten {
    Yes(bool),
    Word(String),
}

impl From<TreeWritten> for Tree {
    fn from(written: TreeWritten) -> Self {
        match written {
            TreeWritten::Yes(true) => Self::Shown,
            TreeWritten::Yes(false) => Self::No,
            TreeWritten::Word(word) if word == "flat" => Self::Flat,
            TreeWritten::Word(_) => Self::Unknown,
        }
    }
}

impl From<Tree> for TreeWritten {
    fn from(tree: Tree) -> Self {
        match tree {
            Tree::No => Self::Yes(false),
            Tree::Shown | Tree::Unknown => Self::Yes(true),
            Tree::Flat => Self::Word("flat".to_owned()),
        }
    }
}

/// What a chart under a table is of (0.23), or a line of numbers (0.25). A word this version does
/// not know is the whole view, and said.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Follows {
    #[default]
    View,
    /// The row at the cursor: read again as it moves.
    Row,
    #[serde(other)]
    Unknown,
}

/// How a view is reached. A way this version does not know is read as directly, and said.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Opened {
    #[default]
    Directly,
    /// Only from a row, by an action's `open {view, item}`: it shows that item (a container's log).
    FromItem,
    #[serde(other)]
    Unknown,
}

/// What a chart view draws: its type, its axes, whether its series stack, the time ranges the
/// person may choose between.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Chart {
    #[serde(rename = "type")]
    pub kind: ChartKind,
    #[serde(default)]
    pub x: XAxis,
    #[serde(default)]
    pub y: YAxis,
    /// Each series on the ones before it (an area, a bar).
    #[serde(default)]
    pub stacked: bool,
    /// The ranges of a time axis (`15m`, `1h`, `7d`), the first shown first; none: what the plugin gives.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Line,
    Area,
    Bar,
    Scatter,
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct XAxis {
    #[serde(default)]
    pub kind: XKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// What a chart's x is.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum XKind {
    /// A moment, milliseconds since 1970.
    #[default]
    Time,
    Number,
    /// A place among the answer's `categories`.
    Category,
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct YAxis {
    #[serde(default)]
    pub kind: YKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// The rule drawn as lines and bands across the chart (0.26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// What a chart's y is, and so how its values are written.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum YKind {
    #[default]
    Number,
    /// Bytes: KiB, MiB, GiB.
    Bytes,
    /// From 0 to 1: a percentage.
    Share,
    /// Milliseconds: ms, s, m.
    Duration,
    #[serde(other)]
    Unknown,
}

/// A time range as a chart's `ranges` write it (`15m`, `1h`, `6h`, `24h`, `7d`): a whole number
/// and s, m, h or d. None: not one.
#[must_use]
pub fn range_of(text: &str) -> Option<std::time::Duration> {
    let (number, unit) = text.split_at(text.len().checked_sub(1)?);
    let number: u64 = number.parse().ok().filter(|number| *number > 0)?;
    let seconds = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return None,
    };
    Some(std::time::Duration::from_secs(number.checked_mul(seconds)?))
}

/// The least and the most of the room beside a table its details take, when a share is given or
/// chosen ([`View::details_share`]): each keeps a fifth at least.
pub const DETAILS_SHARE_LEAST: f64 = 0.2;
pub const DETAILS_SHARE_MOST: f64 = 0.8;

/// The shortest and the longest wait between two reads of a table that is read again by itself.
pub const REFRESH_LEAST: u32 = 2;
pub const REFRESH_MOST: u32 = 600;

/// A column of a table.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// Its name in each row's cells.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub kind: ColumnKind,
    /// It takes the width left over (none says so: the first does).
    #[serde(default)]
    pub grow: bool,
    /// The rule coloring a number, a share, a size or a trend (0.26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// What a column's cells are, and so how they are shown and sorted.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ColumnKind {
    /// Words, sorted as words.
    #[default]
    Text,
    /// A number, at the right, sorted as a number.
    Number,
    /// A moment (milliseconds since 1970), shown as how long ago ("3m"), sorted by time.
    Time,
    /// A size in bytes, shown in KiB, MiB, GiB.
    Bytes,
    /// A share from 0 to 1, drawn as a small bar and a percentage.
    Share,
    /// A tag: a word, or a word in one of the theme's colors.
    Tag,
    /// Numbers drawn as a small line in the cell, sorted by the last (0.26).
    Trend,
    /// One this version does not know: shown as words.
    #[serde(other)]
    Unknown,
}

/// Where a view may be shown.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// In place of the terminal, as the mail.
    #[default]
    Main,
    /// Also in the column at the terminal's right (new messages, a build's state), as the agents'
    /// sidebar; its whole view opens from there.
    Side,
}

/// How UnifyTerm draws a view. A kind this version does not know is read, and the view left out.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ViewKind {
    /// A list and the conversation of the row chosen, as the mail.
    Inbox,
    /// A calendar: the events of a day, or of a week.
    Agenda,
    /// Rows of the columns the view names: containers, pods, jobs.
    Table,
    /// Lines that keep coming: a container's, a pod's, several merged.
    Log,
    /// Series drawn as lines, areas, bars or points.
    Chart,
    /// Rows of segments of states over time (0.26).
    Timeline,
    /// The person's own entries (0.21): a table to list, add, change and remove them.
    Sources,
    /// Not given (a view of components only), or a kind this version does not know.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub id: String,
    pub title: String,
    /// A key that runs it, in the part `on` names. Once checked, the first of [`Action::keys`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Keys that run it (0.41), each as `key`: `["-", "h"]`. Once checked, every key of the action,
    /// `key` first, each once; an older UnifyTerm reads `key` only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    pub on: Scope,
    /// The views it is for; none: every view of the plugin.
    #[serde(default)]
    pub views: Vec<String>,
    /// It sends something (a message, an answer): then it must ask first.
    #[serde(default)]
    pub sends: bool,
    /// The question asked before it runs; `y` runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Input>,
    /// In a table, it acts on every row marked at once (`action/run`'s `items`); without it, on
    /// the row at the cursor only.
    #[serde(default)]
    pub many: bool,
}

/// What an action acts on.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    View,
    Item,
    Thread,
    Message,
}

/// What UnifyTerm asks for before the action runs: `"compose"`, or `{"form": {...}}`. One this
/// version does not know is read, and the action left out.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase", from = "serde_json::Value")]
pub enum Input {
    /// The part to write in: the people it goes to, the words.
    Compose,
    /// A form of fields, drawn over the view; what they are given goes in `action/run`'s `form`.
    Form(Form),
    /// One this version does not know, or a form it cannot read: why.
    #[serde(skip_serializing)]
    Unknown(String),
}

impl From<serde_json::Value> for Input {
    fn from(value: serde_json::Value) -> Self {
        if value.as_str() == Some("compose") {
            return Self::Compose;
        }
        match value.get("form") {
            Some(form) => match serde_json::from_value(form.clone()) {
                Ok(form) => Self::Form(form),
                Err(error) => Self::Unknown(format!("its form cannot be read: {error}")),
            },
            None => Self::Unknown(format!("its input {value} is not one this UnifyTerm asks for")),
        }
    }
}

/// A form: what a sign-in, a setting or a new event asks for. UnifyTerm draws it; the plugin gets
/// what each field was given.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    pub title: String,
    pub fields: Vec<Field>,
    /// The button's word ("Sign in", "Create"); none: the action's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submit: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Its name in what the plugin gets.
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    /// It must be given something before the form goes.
    #[serde(default)]
    pub required: bool,
    /// What it holds at first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<crate::types::FormValue>,
    /// The choices of a `choice` field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// Shown in it while it is empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
}

/// What a field takes.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    /// A line of text.
    #[default]
    Text,
    /// A line shown as dots (a password, a secret): given to the plugin, kept by UnifyTerm nowhere.
    Secret,
    /// Lines of text.
    Multiline,
    /// People, found as they are typed (`people/suggest`): their addresses go to the plugin.
    People,
    /// One of `choices`.
    Choice,
    /// A day, `YYYY-MM-DD`.
    Date,
    /// A time of day, `HH:MM`.
    Time,
    #[serde(other)]
    Unknown,
}

/// A tool for agents, given through `ut mcp` as `<plugin>_<name>`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub title: String,
    /// It only reads.
    #[serde(default)]
    pub read_only: bool,
    /// It writes a draft, which the person sends (or not).
    #[serde(default)]
    pub draft: bool,
    /// It sends something: given to agents only where the person allows it (`agents = "send"`).
    #[serde(default)]
    pub sends: bool,
    #[serde(default)]
    pub input_schema: serde_json::Value,
    /// How long a call of it may take, in seconds, from 1 to [`TOOL_WAIT_MOST`]; not said:
    /// [`crate::client::CALL_WAIT`] (0.30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_seconds: Option<u64>,
}

/// The longest a tool may say a call of it takes (`waitSeconds`).
pub const TOOL_WAIT_MOST: u64 = 300;

/// What agents may do through a plugin, or with a mailbox: the person's choice in the settings.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Agents {
    /// Read, and write drafts the person sends.
    #[default]
    Draft,
    /// Also send, within the hour's most.
    Send,
}

impl Tool {
    /// Whether agents are given it where they may do `allowed`.
    #[must_use]
    pub fn given(&self, allowed: Agents) -> bool {
        self.read_only || self.draft || (self.sends && allowed == Agents::Send)
    }

    /// How long a call of it is waited for.
    #[must_use]
    pub fn wait(&self) -> std::time::Duration {
        self.wait_seconds.map_or(crate::client::CALL_WAIT, std::time::Duration::from_secs)
    }
}

impl Manifest {
    /// The manifest as UnifyTerm uses it, and a sentence for each thing left out of it; an error
    /// when the plugin as a whole cannot be used.
    pub fn check(mut self) -> Result<(Self, Vec<String>)> {
        if self.protocol != crate::PROTOCOL {
            bail!("{} speaks the plugin protocol {}, and this UnifyTerm {}", self.name, self.protocol, crate::PROTOCOL);
        }
        if !is_name(&self.name) {
            bail!("the name {:?} is not small letters, digits and -, at most {NAME_MOST}", self.name);
        }
        let mut said = Vec::new();
        let icon_size = self.icon.chars().count();
        if icon_size == 0 || icon_size > ICON_MOST || self.icon.chars().any(char::is_control) {
            if !self.icon.is_empty() {
                said.push(format!("icon {:?}: not one or two characters; the title's first is used", self.icon));
            }
            self.icon = self.title.chars().find(|c| !c.is_whitespace()).map_or_else(|| "?".into(), String::from);
        }
        for (at, view) in self.views.iter().enumerate() {
            if self.views[..at].iter().any(|before| before.id == view.id) {
                bail!("two views are named {:?}", view.id);
            }
        }
        for view in &mut self.views {
            take_components(view, &mut said);
        }
        self.views.retain(|view| {
            let why = match view.kind {
                ViewKind::Unknown => Some("its kind is not one this UnifyTerm draws".to_owned()),
                ViewKind::Table => table_refusal(&view.columns),
                ViewKind::Chart => chart_refusal(view.chart.as_ref()),
                ViewKind::Sources => sources_refusal(view),
                ViewKind::Inbox | ViewKind::Agenda | ViewKind::Log | ViewKind::Timeline => None,
            };
            if let Some(why) = &why {
                said.push(format!("view {:?}: {why}", view.id));
            }
            why.is_none()
        });
        mend_rules(&mut self.rules, &mut said);
        for view in &mut self.views {
            mend_view(view, &mut said);
            mend_rule_names(view, &self.rules, &mut said);
        }
        let views: Vec<String> = self.views.iter().map(|view| view.id.clone()).collect();
        let mut kept: Vec<Action> = Vec::new();
        for mut action in std::mem::take(&mut self.actions) {
            gather_keys(&mut action);
            match refusal(&action, &kept, &views) {
                Some(why) => said.push(format!("action {:?}: {why}", action.id)),
                None => kept.push(action),
            }
        }
        self.actions = kept;
        // Its components name the parts: writing for an action is where they name a composer. Said
        // for a view the action names; one for every view is offered only where there is writing.
        for action in self.actions.iter().filter(|action| action.input == Some(Input::Compose)) {
            for view in self.views.iter().filter(|view| action.views.contains(&view.id)) {
                if view.composer() == Some(false) {
                    said.push(format!(
                        "action {:?}: it takes something written, and view {:?} names no composer; it is not offered there",
                        action.id, view.id
                    ));
                }
            }
        }
        // The made tools' names are UnifyTerm's where it makes them.
        let mut made: Vec<&str> = Vec::new();
        if self.views.iter().any(|view| view.agents == ViewAgents::Read) {
            made.push(READ_TOOL);
        }
        if self.views.iter().any(View::proposals) {
            made.push(PROPOSE_TOOL);
        }
        let mut tools: Vec<Tool> = Vec::new();
        for tool in std::mem::take(&mut self.tools) {
            if made.contains(&tool.name.as_str()) {
                said.push(format!("tool {:?}: UnifyTerm makes the tool of that name for this plugin", tool.name));
            } else if !is_tool_name(&tool.name) {
                said.push(format!(
                    "tool {:?}: its name is not small letters, digits and _, at most {TOOL_NAME_MOST}",
                    tool.name
                ));
            } else if tools.iter().any(|before| before.name == tool.name) {
                said.push(format!("tool {:?}: a second of that name", tool.name));
            } else if tool.wait_seconds.is_some_and(|wait| !(1..=TOOL_WAIT_MOST).contains(&wait)) {
                said.push(format!("tool {:?}: its waitSeconds is not from 1 to {TOOL_WAIT_MOST}", tool.name));
            } else {
                tools.push(tool);
            }
        }
        self.tools = tools;
        Ok((self, said))
    }

    /// The tools agents are given: those that only read or only draft, and, where the person lets
    /// agents send (`allowed`), those that send.
    pub fn agents_tools(&self, allowed: Agents) -> impl Iterator<Item = &Tool> {
        self.tools.iter().filter(move |tool| tool.given(allowed))
    }
}

/// The tool UnifyTerm makes for agents to read the views that let them (`<plugin>_read`).
pub const READ_TOOL: &str = "read";
/// The tool UnifyTerm makes for agents to propose entries (`<plugin>_propose`).
pub const PROPOSE_TOOL: &str = "propose";

/// Puts every key of `action` in its `keys`, `key` first, each once, and makes `key` the first of
/// them: what follows reads `keys` only.
fn gather_keys(action: &mut Action) {
    let keys: Vec<String> = action.every_key().map(str::to_owned).collect();
    action.key = keys.first().cloned();
    action.keys = keys;
}

impl Action {
    /// Every key that runs it, `key` first, each once: as checked or not.
    pub fn every_key(&self) -> impl Iterator<Item = &str> {
        let mut seen: Vec<&str> = Vec::new();
        self.key.iter().chain(&self.keys).map(String::as_str).filter(move |key| {
            let new = !seen.contains(key);
            seen.push(key);
            new
        })
    }

    /// Whether `typed` runs it.
    #[must_use]
    pub fn runs_on(&self, typed: &str) -> bool {
        self.every_key().any(|key| key == typed)
    }
}

/// Why an action is left out, if it is: the rules each action keeps to.
fn refusal(action: &Action, kept: &[Action], views: &[String]) -> Option<String> {
    if action.id.trim().is_empty() {
        return Some("it has no id".into());
    }
    if kept.iter().any(|before| before.id == action.id) {
        return Some("a second action of that id".into());
    }
    // Nothing is sent without the person saying yes to it.
    if action.sends && action.confirm.as_deref().is_none_or(|ask| ask.trim().is_empty()) {
        return Some("it sends, and asks nothing first (give it confirm)".into());
    }
    if let Some(key) = action.keys.iter().find(|key| key.chars().count() != 1) {
        return Some(format!("its key {key:?} is not one key"));
    }
    if let Some(missing) = action.views.iter().find(|view| !views.contains(view)) {
        return Some(format!("it is for the view {missing:?}, which the plugin does not have"));
    }
    match &action.input {
        Some(Input::Unknown(why)) => Some(why.clone()),
        Some(Input::Form(form)) => form_refusal(form),
        Some(Input::Compose) | None => None,
    }
}

/// What of a view can be mended is: ranges that cannot be read go, a refresh or a details share
/// out of bounds is brought into them, a view of one item has no keys and no place at the side, keys that are not
/// view keys go; each said in `said`.
fn mend_view(view: &mut View, said: &mut Vec<String>) {
    if let Some(chart) = &mut view.chart {
        chart.ranges.retain(|range| {
            let read = range_of(range).is_some();
            if !read {
                said.push(format!("view {:?}: its range {range:?} is not a number and s, m, h or d", view.id));
            }
            read
        });
    }
    if let Some(asked) = view.refresh {
        let kept = asked.clamp(REFRESH_LEAST, REFRESH_MOST);
        if kept != asked {
            said.push(format!(
                "view {:?}: refresh {asked} is not {REFRESH_LEAST} to {REFRESH_MOST} seconds; {kept} is used",
                view.id
            ));
            view.refresh = Some(kept);
        }
    }
    // JSON has no number that is not finite: a share is always one that can be brought in.
    if let Some(asked) = view.details_share {
        let kept = asked.clamp(DETAILS_SHARE_LEAST, DETAILS_SHARE_MOST);
        if kept.total_cmp(&asked).is_ne() {
            said.push(format!(
                "view {:?}: detailsShare {asked} is not {DETAILS_SHARE_LEAST} to {DETAILS_SHARE_MOST}; {kept} is used",
                view.id
            ));
            view.details_share = Some(kept);
        }
    }
    if view.opened == Opened::Unknown {
        said.push(format!("view {:?}: opened is not directly or from-item; it is opened directly", view.id));
        view.opened = Opened::Directly;
    }
    // A view of one item is reached from its row only: no keys of its own, not at the side.
    if view.opened == Opened::FromItem {
        if !view.keys.is_empty() {
            said.push(format!("view {:?}: it is opened from a row; its keys are left out", view.id));
            view.keys.clear();
        }
        if view.place == Place::Side {
            said.push(format!("view {:?}: it is opened from a row; it is not shown at the side", view.id));
            view.place = Place::Main;
        }
    }
    match (view.agents, view.kind) {
        (ViewAgents::Unknown, _) => {
            said.push(format!("view {:?}: agents is not read; agents do not read it", view.id));
            view.agents = ViewAgents::None;
        }
        (ViewAgents::Read, ViewKind::Log | ViewKind::Chart) => {
            said.push(format!("view {:?}: agents read no log or chart in this UnifyTerm", view.id));
            view.agents = ViewAgents::None;
        }
        _ => {}
    }
    // The person's entries are changed in the whole view; the narrow column has no forms.
    // A timeline's rows of time need the width of the whole view (0.26).
    let narrow_no = match view.kind {
        ViewKind::Sources => Some("a sources view"),
        ViewKind::Timeline => Some("a timeline"),
        _ => None,
    };
    if let Some(what) = narrow_no.filter(|_| view.place == Place::Side) {
        said.push(format!("view {:?}: {what} is not shown at the side", view.id));
        view.place = Place::Main;
    }
    let mut kept: Vec<String> = Vec::new();
    for key in std::mem::take(&mut view.keys) {
        if !is_view_key(&key) {
            said.push(format!(
                "view {:?}: its key {key:?} is not ctrl-alt and a letter or digit, or f1 to f12",
                view.id
            ));
        } else if kept.len() == VIEW_KEYS_MOST {
            said.push(format!("view {:?}: its key {key:?} is one more than {VIEW_KEYS_MOST}", view.id));
        } else if !kept.contains(&key) {
            kept.push(key);
        }
    }
    view.keys = kept;
}

/// The rules kept in order: steps not in the order of `from` are put in it, a state named twice
/// keeps its first color; each said.
fn mend_rules(rules: &mut BTreeMap<String, Rule>, said: &mut Vec<String>) {
    for (name, rule) in rules {
        if rule.steps.windows(2).any(|pair| pair[0].from > pair[1].from) {
            said.push(format!("rule {name:?}: its steps are not in the order of from; put in it"));
            rule.steps.sort_by(|a, b| a.from.total_cmp(&b.from));
        }
        let mut kept: Vec<StateColor> = Vec::new();
        for named in std::mem::take(&mut rule.states) {
            if kept.iter().any(|before| before.state == named.state) {
                said.push(format!(
                    "rule {name:?}: the state {:?} is named twice; its first color is used",
                    named.state
                ));
            } else {
                kept.push(named);
            }
        }
        rule.states = kept;
    }
}

/// A rule a view names that the manifest has not goes, said: a column's, its chart's y's, its timeline's.
fn mend_rule_names(view: &mut View, rules: &BTreeMap<String, Rule>, said: &mut Vec<String>) {
    let id = view.id.clone();
    let mut check = |name: &mut Option<String>, what: &str| {
        if let Some(missing) = name.take_if(|name| !rules.contains_key(name)) {
            said.push(format!("view {id:?}: {what} names the rule {missing:?}, which the plugin does not have"));
        }
    };
    for column in &mut view.columns {
        let what = format!("its column {:?}", column.id);
        check(&mut column.rule, &what);
    }
    if let Some(chart) = &mut view.chart {
        check(&mut chart.y.rule, "its chart");
    }
    for component in &mut view.components {
        if let Component::Timeline { states } = component {
            check(states, "its timeline");
        }
    }
}

/// Why a chart cannot be drawn, if it cannot: it says what it draws, of a type this version draws.
fn chart_refusal(chart: Option<&Chart>) -> Option<String> {
    match chart {
        None => Some("a chart that says nothing of what it draws (give it chart)".into()),
        Some(chart) if chart.kind == ChartKind::Unknown => {
            Some("its chart is of a type this UnifyTerm does not draw".into())
        }
        Some(chart) if chart.x.kind == XKind::Unknown => {
            Some("its chart's x is of a kind this UnifyTerm does not read".into())
        }
        Some(_) => None,
    }
}

/// Why a table cannot be drawn, if it cannot: it has columns, each named once.
fn table_refusal(columns: &[Column]) -> Option<String> {
    if columns.is_empty() {
        return Some("a table with no columns".into());
    }
    for (at, column) in columns.iter().enumerate() {
        if column.id.trim().is_empty() {
            return Some("a column of its table has no id".into());
        }
        if columns[..at].iter().any(|before| before.id == column.id) {
            return Some(format!("its table has two columns {:?}", column.id));
        }
    }
    None
}

/// Why a form cannot be drawn, if it cannot: each field named once, of a kind this version draws,
/// a choice with choices.
fn form_refusal(form: &Form) -> Option<String> {
    fields_refusal(&form.fields, "form")
}

/// Why `fields` (of a form, of sources: `what`) cannot be drawn, if they cannot.
fn fields_refusal(fields: &[Field], what: &str) -> Option<String> {
    if fields.is_empty() {
        return Some(format!("its {what} has no field"));
    }
    for (at, field) in fields.iter().enumerate() {
        if field.id.trim().is_empty() {
            return Some(format!("a field of its {what} has no id"));
        }
        if fields[..at].iter().any(|before| before.id == field.id) {
            return Some(format!("its {what} has two fields {:?}", field.id));
        }
        if field.kind == FieldKind::Unknown {
            return Some(format!("its {what}'s field {:?} is of a kind this UnifyTerm does not draw", field.id));
        }
        if field.kind == FieldKind::Choice && field.choices.is_empty() {
            return Some(format!("its {what}'s field {:?} is a choice of nothing", field.id));
        }
    }
    None
}

/// Why a sources view cannot be drawn, if it cannot: its fields, as a form's.
fn sources_refusal(view: &View) -> Option<String> {
    match view.sources() {
        Some((fields, _)) => fields_refusal(fields, "sources"),
        None => Some("a sources view names its fields in a sources component".into()),
    }
}

/// A view's components, read: one of the layouts this version draws gives its kind (and whether a
/// table has details); another is said and the view is drawn as its kind; the fields named as
/// editable that its sources have not go, said.
fn take_components(view: &mut View, said: &mut Vec<String>) {
    use Component::{Calendar, Composer, Detail, List, Log, Table, Timeline};
    if view.components.is_empty() {
        return;
    }
    // A line of numbers comes first, before one of the layouts (0.25).
    let rest = match view.components.as_slice() {
        [Component::Stats { .. }, rest @ ..] => rest,
        all => all,
    };
    let layout = match rest {
        [List, Detail] | [List, Detail, Composer] => Some((ViewKind::Inbox, view.details)),
        [Table { .. }] | [Table { .. }, Component::Chart { .. }] => Some((ViewKind::Table, false)),
        [Table { .. }, Detail] | [Table { .. }, Detail, Component::Chart { .. }] => Some((ViewKind::Table, true)),
        [Component::Sources { .. }] => Some((ViewKind::Sources, false)),
        [Component::Chart { .. }] => Some((ViewKind::Chart, false)),
        [Log { .. }] => Some((ViewKind::Log, false)),
        [Timeline { .. }] => Some((ViewKind::Timeline, false)),
        [Calendar] | [Calendar, Detail] => Some((ViewKind::Agenda, false)),
        _ => None,
    };
    if let Some((kind, details)) = layout {
        (view.kind, view.details) = (kind, details);
    } else {
        said.push(format!(
            "view {:?}: its components are not a layout this UnifyTerm draws; drawn as its kind",
            view.id
        ));
        view.components.clear();
    }
    // A chart under a table is drawn as the view's chart says: none that can be drawn, no chart.
    if view.kind == ViewKind::Table
        && view.components.iter().any(|component| matches!(component, Component::Chart { .. }))
        && let Some(why) = chart_refusal(view.chart.as_ref())
    {
        said.push(format!("view {:?}: its chart is left out: {why}", view.id));
        view.components.retain(|component| !matches!(component, Component::Chart { .. }));
    }
    let id = view.id.clone();
    let table = view.kind == ViewKind::Table;
    for component in &mut view.components {
        if let Component::Chart { follows } = component
            && *follows == Follows::Unknown
        {
            said.push(format!("view {id:?}: its chart follows something this UnifyTerm does not know; the whole view"));
            *follows = Follows::View;
        }
        if let Component::Table { tree } = component
            && *tree == Tree::Unknown
        {
            said.push(format!("view {id:?}: its tree opens in a way this UnifyTerm does not know; as a tree"));
            *tree = Tree::Shown;
        }
        if let Component::Stats { follows } = component {
            match *follows {
                Follows::Unknown => {
                    said.push(format!(
                        "view {id:?}: its stats follow something this UnifyTerm does not know; the whole view"
                    ));
                    *follows = Follows::View;
                }
                Follows::Row if !table => {
                    said.push(format!("view {id:?}: its stats follow the row, and it has no table; the whole view"));
                    *follows = Follows::View;
                }
                Follows::Row | Follows::View => {}
            }
        }
        if let Component::Sources { fields, editable, .. } = component {
            editable.retain(|name| {
                let known = fields.iter().any(|field| field.id == *name);
                if !known {
                    said.push(format!("view {id:?}: it names {name:?} as editable, a field its sources have not"));
                }
                known
            });
        }
    }
}

/// A key a plugin may give one of its views, written as the settings write keys: `ctrl-alt-` and a
/// small letter or a digit, or `f1` to `f12`. The rest (Ctrl-R, Ctrl-Shift-T) belong to the shell,
/// the programs in it and the window.
#[must_use]
pub fn is_view_key(key: &str) -> bool {
    if let Some(last) = key.strip_prefix("ctrl-alt-") {
        let mut chars = last.chars();
        return matches!((chars.next(), chars.next()), (Some(c), None) if c.is_ascii_lowercase() || c.is_ascii_digit());
    }
    key.strip_prefix('f').and_then(|number| number.parse::<u8>().ok()).is_some_and(|number| (1..=12).contains(&number))
        && !key[1..].starts_with('0')
}

/// A plugin's name, in its manifest and in the settings (`[plugins.NAME]`): small letters, digits
/// and `-`, at most 32, not starting with `-` (it is typed after a command, and names files and
/// agents' tools).
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MOST
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

fn is_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= TOOL_NAME_MOST
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feishu() -> serde_json::Value {
        serde_json::json!({
            "protocol": 1, "name": "feishu", "title": "Feishu", "version": "0.1.0", "icon": "飞", "accent": "blue",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats", "filters": ["All", "Unread"], "initials": true}],
            "actions": [
                {"id": "reply", "title": "Reply", "key": "r", "on": "thread", "sends": true,
                 "confirm": "Send this reply?", "input": "compose"},
                {"id": "read", "title": "Mark read", "key": "U", "on": "item"}
            ],
            "tools": [
                {"name": "chats", "title": "Recent chats", "readOnly": true},
                {"name": "draft_reply", "title": "Draft a reply", "draft": true},
                {"name": "send", "title": "Send", "sends": true},
                {"name": "unsaid", "title": "Says nothing of itself"}
            ]
        })
    }

    fn checked(json: serde_json::Value) -> Result<(Manifest, Vec<String>)> {
        serde_json::from_value::<Manifest>(json).expect("a manifest").check()
    }

    #[test]
    fn an_action_s_keys_are_gathered_its_first_key_first_and_each_once() {
        let mut json = feishu();
        json["actions"][0]["key"] = serde_json::json!("r");
        json["actions"][0]["keys"] = serde_json::json!(["R", "r", "e"]);
        json["actions"][1]["keys"] = serde_json::json!(["x"]);
        json["actions"][1].as_object_mut().expect("an action").remove("key");
        let (manifest, said) = checked(json).expect("used");
        assert!(said.is_empty(), "{said:?}");
        let (reply, other) = (&manifest.actions[0], &manifest.actions[1]);
        assert_eq!((reply.key.as_deref(), reply.keys.clone()), (Some("r"), vec!["r".into(), "R".into(), "e".into()]));
        assert!(reply.runs_on("R") && reply.runs_on("e") && !reply.runs_on("x"));
        assert_eq!(other.key.as_deref(), Some("x"), "an older UnifyTerm reads key: the first of keys");
        let written = serde_json::to_value(reply).expect("written");
        assert_eq!(written["keys"], serde_json::json!(["r", "R", "e"]));
    }

    #[test]
    fn an_action_whose_keys_has_one_that_is_not_one_key_is_left_out() {
        let mut json = feishu();
        json["actions"][0]["keys"] = serde_json::json!(["r", "ctrl-r"]);
        let (manifest, said) = checked(json).expect("used");
        assert_eq!(manifest.actions.len(), 1, "{said:?}");
        assert!(said.iter().any(|line| line.contains("\"ctrl-r\" is not one key")), "{said:?}");
    }

    #[test]
    fn a_plugin_that_keeps_the_rules_is_used_as_it_is() {
        let (manifest, said) = checked(feishu()).expect("used");
        assert!(said.is_empty(), "{said:?}");
        assert_eq!((manifest.views.len(), manifest.actions.len(), manifest.tools.len()), (1, 2, 4));
        assert!(!manifest.tools[3].given(Agents::Send), "a tool that says neither is given to no agent");
        assert_eq!(manifest.actions[0].input, Some(Input::Compose));
        let given: Vec<&str> = manifest.agents_tools(Agents::Draft).map(|tool| tool.name.as_str()).collect();
        assert_eq!(given, ["chats", "draft_reply"], "agents read and draft; sending is the person's");
        let allowed: Vec<&str> = manifest.agents_tools(Agents::Send).map(|tool| tool.name.as_str()).collect();
        assert_eq!(allowed, ["chats", "draft_reply", "send"], "where the person lets agents send");
        assert_eq!((manifest.icon.as_str(), manifest.accent), ("飞", Some(crate::types::Color::Blue)));
        assert!(manifest.views[0].initials);
    }

    #[test]
    fn an_icon_is_one_or_two_characters_or_the_title_s_first() {
        let icon = |given: serde_json::Value, title: &str| {
            let mut json = feishu();
            json["icon"] = given;
            json["title"] = title.into();
            let (manifest, said) = checked(json).expect("used");
            (manifest.icon, said.len())
        };
        assert_eq!(icon("GH".into(), "GitHub"), ("GH".into(), 0));
        assert_eq!(icon("📅".into(), "Calendar"), ("📅".into(), 0));
        assert_eq!(icon("".into(), "Feishu"), ("F".into(), 0), "none given: the title's first, nothing to say");
        assert_eq!(icon("Feishu".into(), "Feishu"), ("F".into(), 1), "too long: said");
        assert_eq!(icon("\u{1b}[".into(), " 飞书"), ("飞".into(), 1), "a control character is no icon");
        assert_eq!(icon("".into(), " "), ("?".into(), 0), "a title of nothing: a question mark");
    }

    #[test]
    fn an_agenda_a_side_view_and_forms_are_read_and_a_form_that_cannot_be_drawn_is_left_out() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "Chats", "place": "side"},
            {"id": "cal", "kind": "agenda", "title": "Calendar", "filters": ["Work", "Personal"]}
        ]);
        let form = |fields: serde_json::Value| serde_json::json!({"form": {"title": "New event", "fields": fields}});
        let good = form(serde_json::json!([
            {"id": "title", "label": "Title", "kind": "text", "required": true},
            {"id": "calendar", "label": "Calendar", "kind": "choice", "choices": ["Work", "Personal"], "value": "Work"},
            {"id": "people", "label": "People", "kind": "people", "value": ["lin@example.com"]},
            {"id": "secret", "label": "App secret", "kind": "secret"}
        ]));
        let actions = json["actions"].as_array_mut().expect("actions");
        actions.push(serde_json::json!({"id": "new", "title": "New event", "key": "n", "on": "view", "views": ["cal"], "input": good}));
        for (id, input) in [
            ("none", form(serde_json::json!([]))),
            (
                "twice",
                form(
                    serde_json::json!([{"id": "a", "label": "A", "kind": "text"}, {"id": "a", "label": "B", "kind": "date"}]),
                ),
            ),
            ("odd", form(serde_json::json!([{"id": "a", "label": "A", "kind": "colour"}]))),
            ("empty-choice", form(serde_json::json!([{"id": "a", "label": "A", "kind": "choice"}]))),
            ("unreadable", serde_json::json!({"form": {"fields": 3}})),
            ("later", serde_json::json!("upload")),
        ] {
            actions.push(serde_json::json!({"id": id, "title": id, "on": "view", "input": input}));
        }
        let (manifest, said) = checked(json).expect("used");
        assert_eq!((manifest.views[0].place, manifest.views[1].kind), (Place::Side, ViewKind::Agenda));
        assert_eq!(manifest.views[1].place, Place::Main, "main unless it says side");
        let ids: Vec<&str> = manifest.actions.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(ids, ["reply", "read", "new"], "{said:?}");
        let Some(Input::Form(kept)) = &manifest.actions[2].input else { panic!("a form") };
        assert_eq!(kept.fields.len(), 4);
        assert_eq!(kept.fields[2].value, Some(crate::types::FormValue::Many(vec!["lin@example.com".into()])));
        assert_eq!(said.len(), 6, "{said:?}");
        for (id, says) in [
            ("none", "no field"),
            ("twice", "two fields"),
            ("odd", "does not draw"),
            ("empty-choice", "choice of nothing"),
            ("unreadable", "cannot be read"),
            ("later", "not one this"),
        ] {
            assert!(said.iter().any(|line| line.contains(&format!("{id:?}")) && line.contains(says)), "{id}: {said:?}");
        }
        let written = serde_json::to_value(&manifest.actions[0]).expect("written");
        assert_eq!(written["input"], "compose", "written back as it came");
    }

    #[test]
    fn a_details_share_is_kept_within_bounds_and_none_is_as_before() {
        let mut json = feishu();
        let table = |id: &str, share: Option<f64>| {
            let mut view = serde_json::json!({"id": id, "kind": "table", "title": id, "details": true,
                "columns": [{"id": "a", "title": "A"}]});
            if let Some(share) = share {
                view["detailsShare"] = serde_json::json!(share);
            }
            view
        };
        json["views"] = serde_json::json!([
            table("half", Some(0.5)),
            table("wide", Some(0.95)),
            table("thin", Some(0.05)),
            table("plain", None),
        ]);
        let (manifest, said) = checked(json).expect("used");
        let shares: Vec<Option<f64>> = manifest.views.iter().map(|view| view.details_share).collect();
        assert_eq!(shares, [Some(0.5), Some(0.8), Some(0.2), None], "{said:?}");
        for (id, says) in [("wide", "detailsShare 0.95"), ("thin", "detailsShare 0.05")] {
            assert!(said.iter().any(|line| line.contains(&format!("{id:?}")) && line.contains(says)), "{id}: {said:?}");
        }
        assert!(!said.iter().any(|line| line.contains("\"half\"") || line.contains("\"plain\"")), "{said:?}");
        let written = serde_json::to_value(&manifest.views[3]).expect("written");
        assert!(written.get("detailsShare").is_none(), "none is not written: {written}");
    }

    #[test]
    fn a_table_needs_columns_named_once_and_its_refresh_is_kept_within_bounds() {
        let mut json = feishu();
        let column = |id: &str, kind: &str| serde_json::json!({"id": id, "title": id, "kind": kind});
        json["views"] = serde_json::json!([
            {"id": "pods", "kind": "table", "title": "Pods", "details": true, "refresh": 5, "columns": [
                column("name", "text"), column("restarts", "number"), column("age", "time"), column("mem", "bytes"),
                column("cpu", "share"), column("status", "tag"), column("later", "sparkline"),
                {"id": "node", "title": "Node"}
            ]},
            {"id": "logs", "kind": "log", "title": "Logs", "filters": ["All", "Errors"]},
            {"id": "fast", "kind": "table", "title": "Fast", "refresh": 1, "columns": [column("a", "text")]},
            {"id": "slow", "kind": "table", "title": "Slow", "refresh": 9000, "columns": [column("a", "text")]},
            {"id": "bare", "kind": "table", "title": "Bare"},
            {"id": "twice", "kind": "table", "title": "Twice", "columns": [column("a", "text"), column("a", "tag")]},
            {"id": "blank", "kind": "table", "title": "Blank", "columns": [column(" ", "text")]}
        ]);
        let actions = json["actions"].as_array_mut().expect("actions");
        actions.push(serde_json::json!({"id": "restart", "title": "Restart", "key": "R", "on": "item", "many": true}));
        let (manifest, said) = checked(json).expect("used");
        let ids: Vec<&str> = manifest.views.iter().map(|view| view.id.as_str()).collect();
        assert_eq!(ids, ["pods", "logs", "fast", "slow"], "{said:?}");
        let kinds: Vec<ColumnKind> = manifest.views[0].columns.iter().map(|column| column.kind).collect();
        assert_eq!(
            kinds,
            [
                ColumnKind::Text,
                ColumnKind::Number,
                ColumnKind::Time,
                ColumnKind::Bytes,
                ColumnKind::Share,
                ColumnKind::Tag,
                ColumnKind::Unknown,
                ColumnKind::Text
            ],
            "a kind it does not know is read, and shown as words; none is text"
        );
        assert!(manifest.views[0].details && manifest.views[0].refresh == Some(5));
        assert_eq!(manifest.views[1].kind, ViewKind::Log);
        assert_eq!((manifest.views[2].refresh, manifest.views[3].refresh), (Some(2), Some(600)), "kept within bounds");
        for (id, says) in [
            ("fast", "refresh 1"),
            ("slow", "refresh 9000"),
            ("bare", "no columns"),
            ("twice", "two columns"),
            ("blank", "no id"),
        ] {
            assert!(said.iter().any(|line| line.contains(&format!("{id:?}")) && line.contains(says)), "{id}: {said:?}");
        }
        assert_eq!(said.len(), 5, "{said:?}");
        assert!(manifest.actions.iter().any(|action| action.id == "restart" && action.many));
        assert!(!manifest.actions[0].many, "one row unless it says many");
        let written = serde_json::to_value(&manifest.views[1]).expect("written");
        assert!(written.get("columns").is_none() && written.get("refresh").is_none(), "a log has neither: {written}");
    }

    #[test]
    fn a_view_of_one_item_is_opened_from_a_row_only_and_an_unknown_way_is_directly() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "containers", "kind": "table", "title": "Containers", "columns": [{"id": "name", "title": "Name"}]},
            {"id": "log", "kind": "log", "title": "Log", "opened": "from-item", "keys": ["ctrl-alt-l"], "place": "side"},
            {"id": "cpu", "kind": "chart", "title": "CPU", "opened": "from-item", "chart": {"type": "line"}},
            {"id": "odd", "kind": "log", "title": "Odd", "opened": "by-magic"}
        ]);
        let (manifest, said) = checked(json).expect("used");
        let ways: Vec<(&str, Opened, bool)> =
            manifest.views.iter().map(|view| (view.id.as_str(), view.opened, view.listed())).collect();
        assert_eq!(
            ways,
            [
                ("containers", Opened::Directly, true),
                ("log", Opened::FromItem, false),
                ("cpu", Opened::FromItem, false),
                ("odd", Opened::Directly, true)
            ],
            "unless said, directly: {said:?}"
        );
        let log = &manifest.views[1];
        assert!(log.keys.is_empty() && log.place == Place::Main, "no keys of its own, not at the side");
        for (id, says) in
            [("log", "its keys are left out"), ("log", "not shown at the side"), ("odd", "opened directly")]
        {
            assert!(said.iter().any(|line| line.contains(id) && line.contains(says)), "{id}: {says} in {said:?}");
        }
        assert_eq!(said.len(), 3, "the cpu chart is as it should be: {said:?}");
    }
    #[test]
    fn a_chart_says_what_it_draws_and_its_ranges_that_cannot_be_read_are_left_out() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "cpu", "kind": "chart", "title": "CPU", "chart": {
                "type": "line", "x": {"kind": "time"}, "y": {"kind": "share", "min": 0, "max": 1},
                "ranges": ["15m", "1h", "an hour", "0m", "7d", "3w"]}},
            {"id": "bars", "kind": "chart", "title": "Requests", "chart": {"type": "bar", "x": {"kind": "category"}, "stacked": true}},
            {"id": "bare", "kind": "chart", "title": "Bare"},
            {"id": "pie", "kind": "chart", "title": "Pie", "chart": {"type": "pie"}},
            {"id": "odd-x", "kind": "chart", "title": "Odd", "chart": {"type": "line", "x": {"kind": "angle"}}},
            {"id": "plain", "kind": "chart", "title": "Plain", "chart": {"type": "scatter"}}
        ]);
        let (manifest, said) = checked(json).expect("used");
        let ids: Vec<&str> = manifest.views.iter().map(|view| view.id.as_str()).collect();
        assert_eq!(ids, ["cpu", "bars", "plain"], "{said:?}");
        let cpu = manifest.views[0].chart.as_ref().expect("a chart");
        assert_eq!(
            (cpu.kind, cpu.x.kind, cpu.y.kind, cpu.y.max),
            (ChartKind::Line, XKind::Time, YKind::Share, Some(1.))
        );
        assert_eq!(cpu.ranges, ["15m", "1h", "7d"], "those that read as a number and a unit");
        assert!(manifest.views[1].chart.as_ref().is_some_and(|chart| chart.stacked && chart.x.kind == XKind::Category));
        let plain = manifest.views[2].chart.as_ref().expect("a chart");
        assert_eq!(
            (plain.x.kind, plain.y.kind, plain.stacked),
            (XKind::Time, YKind::Number, false),
            "time and number unless said"
        );
        for (id, says) in [
            ("cpu", "\"an hour\""),
            ("cpu", "\"0m\""),
            ("cpu", "\"3w\""),
            ("bare", "give it chart"),
            ("pie", "does not draw"),
            ("odd-x", "does not read"),
        ] {
            assert!(
                said.iter().any(|line| line.contains(&format!("{id:?}")) && line.contains(says)),
                "{id} {says}: {said:?}"
            );
        }
        assert_eq!(said.len(), 6, "{said:?}");
        assert_eq!(range_of("15m"), Some(std::time::Duration::from_mins(15)));
        assert_eq!(range_of("7d"), Some(std::time::Duration::from_hours(168)));
        for bad in ["", "m", "1", "-1h", "1.5h", "0s", "99999999999999999999d"] {
            assert_eq!(range_of(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_plugin_is_not_used_when_the_whole_breaks_a_rule() {
        let mut other = feishu();
        other["protocol"] = 2.into();
        assert!(format!("{:#}", checked(other).expect_err("refused")).contains("protocol 2"));
        for name in ["", "Feishu", "fei shu", "-x", "feishu/../x", &"a".repeat(33)] {
            let mut bad = feishu();
            bad["name"] = name.into();
            assert!(checked(bad).is_err(), "the name {name:?} is refused");
        }
        let mut twice = feishu();
        twice["views"] = serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "A"}, {"id": "chats", "kind": "inbox", "title": "B"}
        ]);
        assert!(format!("{:#}", checked(twice).expect_err("refused")).contains("two views"));
    }

    #[test]
    fn a_part_that_breaks_a_rule_is_left_out_and_said() {
        let mut json = feishu();
        json["views"]
            .as_array_mut()
            .expect("views")
            .push(serde_json::json!({"id": "week", "kind": "gallery", "title": "Week"}));
        let actions = json["actions"].as_array_mut().expect("actions");
        actions.push(serde_json::json!({"id": "send-now", "title": "Send", "on": "thread", "sends": true}));
        actions.push(
            serde_json::json!({"id": "blank", "title": "Ask blank", "on": "thread", "sends": true, "confirm": " "}),
        );
        actions.push(serde_json::json!({"id": "read", "title": "Again", "on": "item"}));
        actions.push(serde_json::json!({"id": "chord", "title": "Two keys", "key": "dd", "on": "item"}));
        actions.push(serde_json::json!({"id": "elsewhere", "title": "X", "on": "item", "views": ["mail"]}));
        json["tools"].as_array_mut().expect("tools").push(serde_json::json!({"name": "Bad-Name", "title": "X"}));
        json["tools"].as_array_mut().expect("tools").push(serde_json::json!({"name": "a".repeat(32), "title": "X"}));
        json["tools"].as_array_mut().expect("tools").push(serde_json::json!({"name": "b".repeat(31), "title": "X"}));
        for (name, wait) in [("waits_0", 0), ("waits_301", 301), ("waits_1", 1), ("waits_300", 300)] {
            json["tools"]
                .as_array_mut()
                .expect("tools")
                .push(serde_json::json!({"name": name, "title": "W", "waitSeconds": wait}));
        }
        let (manifest, said) = checked(json).expect("used, less what breaks a rule");
        assert_eq!(manifest.views.len(), 1, "a kind it does not draw is left out");
        let ids: Vec<&str> = manifest.actions.iter().map(|action| action.id.as_str()).collect();
        assert_eq!(ids, ["reply", "read"], "{said:?}");
        assert_eq!(said.len(), 10, "each left out is said: {said:?}");
        assert_eq!(manifest.tools.len(), 7, "the name of 31 kept, of 32 left out; waits of 1 and 300 kept");
        let waits: Vec<(&str, std::time::Duration)> = manifest
            .tools
            .iter()
            .map(|tool| (tool.name.as_str(), tool.wait()))
            .filter(|(name, _)| name.starts_with("waits"))
            .collect();
        assert_eq!(
            waits,
            [("waits_1", std::time::Duration::from_secs(1)), ("waits_300", std::time::Duration::from_secs(300))]
        );
        assert_eq!(manifest.tools[0].wait(), crate::client::CALL_WAIT, "not said: as before");
        assert!(said.iter().any(|line| line.contains("waits_301") && line.contains("waitSeconds")));
        assert!(said.iter().any(|line| line.contains("send-now") && line.contains("asks nothing first")));
        assert!(said.iter().any(|line| line.contains("blank") && line.contains("asks nothing first")));
        assert!(said.iter().any(|line| line.contains("week")));
    }

    #[test]
    fn a_view_gives_itself_keys_of_its_own_kind_only() {
        for key in ["ctrl-alt-f", "ctrl-alt-0", "f1", "f9", "f12"] {
            assert!(is_view_key(key), "{key}");
        }
        for key in [
            "ctrl-r",
            "ctrl-shift-t",
            "ctrl-alt-shift-f",
            "ctrl-alt-F",
            "ctrl-alt-",
            "ctrl-alt-ff",
            "f0",
            "f13",
            "f01",
            "alt-f",
            "f",
            "cmd-alt-f",
        ] {
            assert!(!is_view_key(key), "{key}");
        }
        let mut json = feishu();
        json["views"][0]["keys"] = serde_json::json!(["ctrl-alt-f", "ctrl-r", "ctrl-alt-f", "f9", "f10"]);
        let (manifest, said) = checked(json).expect("used");
        assert_eq!(manifest.views[0].keys, ["ctrl-alt-f", "f9"], "one of its kind, once, at most two: {said:?}");
        assert!(said.iter().any(|line| line.contains("\"ctrl-r\"") && line.contains("not ctrl-alt")), "{said:?}");
        assert!(said.iter().any(|line| line.contains("\"f10\"") && line.contains("one more than 2")), "{said:?}");
        assert_eq!(said.len(), 2, "the second ctrl-alt-f is the same key, not said: {said:?}");
    }

    fn view_of(components: &serde_json::Value) -> serde_json::Value {
        serde_json::json!({"id": "v", "title": "V", "components": components, "columns": [{"id": "name", "title": "Name"}]})
    }

    #[test]
    fn a_view_s_components_are_drawn_as_one_of_five_layouts_and_any_other_as_its_kind() {
        let sources =
            serde_json::json!({"type": "sources", "fields": [{"id": "url", "label": "Address", "kind": "text"}]});
        for (components, kind, details) in [
            (serde_json::json!([{"type": "list"}, {"type": "detail"}]), ViewKind::Inbox, false),
            (serde_json::json!([{"type": "list"}, {"type": "detail"}, {"type": "composer"}]), ViewKind::Inbox, false),
            (serde_json::json!([{"type": "table"}]), ViewKind::Table, false),
            (serde_json::json!([{"type": "table"}, {"type": "detail"}]), ViewKind::Table, true),
            (serde_json::json!([sources]), ViewKind::Sources, false),
        ] {
            let mut json = feishu();
            json["views"] = serde_json::json!([view_of(&components)]);
            let (manifest, said) = checked(json).expect("used");
            assert_eq!((manifest.views[0].kind, manifest.views[0].details), (kind, details), "{components}");
            assert!(said.is_empty(), "no kind given, none needed: {said:?}");
        }
        // Another layout, or a type not known: drawn as its kind, and said; without a kind, left out.
        for components in [
            serde_json::json!([{"type": "detail"}, {"type": "list"}]),
            serde_json::json!([{"type": "list"}, {"type": "detail"}, {"type": "map"}]),
        ] {
            let mut json = feishu();
            let mut drawn = view_of(&components);
            drawn["kind"] = serde_json::json!("table");
            let mut kindless = view_of(&components);
            kindless["id"] = serde_json::json!("w");
            json["views"] = serde_json::json!([drawn, kindless]);
            let (manifest, said) = checked(json).expect("used");
            assert_eq!(manifest.views.len(), 1, "{components}: {said:?}");
            assert_eq!((manifest.views[0].kind, manifest.views[0].components.is_empty()), (ViewKind::Table, true));
            assert!(said[0].contains("not a layout") && said[0].contains("drawn as its kind"), "{said:?}");
            assert!(said.iter().any(|line| line.contains("its kind is not one")), "{said:?}");
        }
    }

    #[test]
    fn a_sources_view_names_its_fields_and_only_those_may_be_changed() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "feeds", "kind": "sources", "title": "Feeds", "place": "side", "components": [{"type": "sources",
             "fields": [{"id": "url", "label": "Address", "kind": "text"}, {"id": "token", "label": "Token", "kind": "secret"}],
             "editable": ["token", "colour"]}]},
            {"id": "bare", "kind": "sources", "title": "No fields"},
            {"id": "empty", "title": "Empty", "components": [{"type": "sources", "fields": []}]},
            {"id": "odd", "title": "Odd", "components": [{"type": "sources", "fields": [{"id": "x", "label": "X", "kind": "map"}]}]}
        ]);
        let (manifest, said) = checked(json).expect("used");
        assert_eq!(manifest.views.iter().map(|view| view.id.as_str()).collect::<Vec<_>>(), ["feeds"], "{said:?}");
        let (fields, editable) = manifest.views[0].sources().expect("its sources");
        assert_eq!((fields.len(), editable), (2, ["token".to_owned()].as_slice()));
        for line in [
            "\"colour\" as editable",
            "names its fields in a sources component",
            "has no field",
            "does not draw",
            "not shown at the side",
        ] {
            assert!(said.iter().any(|said| said.contains(line)), "{line}: {said:?}");
        }
        assert_eq!(manifest.views[0].place, Place::Main);
        assert_eq!(said.len(), 5, "{said:?}");
    }

    #[test]
    fn writing_is_where_the_components_name_a_composer_and_an_action_that_names_a_view_without_is_said() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            view_of(&serde_json::json!([{"type": "list"}, {"type": "detail"}, {"type": "composer"}])),
            {"id": "read", "title": "Read", "components": [{"type": "list"}, {"type": "detail"}]},
            {"id": "old", "kind": "inbox", "title": "Old"}
        ]);
        json["actions"][0]["views"] = serde_json::json!(["v", "read", "old"]);
        let (manifest, said) = checked(json).expect("used");
        let composers: Vec<Option<bool>> = manifest.views.iter().map(View::composer).collect();
        assert_eq!(composers, [Some(true), Some(false), None], "none named: as its kind and actions have it");
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("\"reply\"") && said[0].contains("view \"read\" names no composer"), "{said:?}");
        // An action for every view is offered only where there is writing, and not said.
        let mut json = feishu();
        json["views"] =
            serde_json::json!([{"id": "read", "title": "Read", "components": [{"type": "list"}, {"type": "detail"}]}]);
        assert_eq!(checked(json).expect("used").1, Vec::<String>::new());
    }

    #[test]
    fn agents_read_the_views_that_say_so_and_the_made_tools_names_are_unifyterm_s() {
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "Chats", "agents": "read"},
            {"id": "out", "kind": "log", "title": "Out", "agents": "read"},
            {"id": "odd", "kind": "inbox", "title": "Odd", "agents": "write"},
            {"id": "feeds", "kind": "sources", "title": "Feeds", "components": [{"type": "sources",
             "fields": [{"id": "url", "label": "Address", "kind": "text"}], "proposals": true}]},
            {"id": "cals", "kind": "sources", "title": "Calendars", "components": [{"type": "sources",
             "fields": [{"id": "url", "label": "Address", "kind": "text"}]}]}
        ]);
        json["tools"] = serde_json::json!([
            {"name": "read", "title": "Read", "readOnly": true},
            {"name": "propose", "title": "Propose", "draft": true},
            {"name": "chats", "title": "Chats", "readOnly": true}
        ]);
        let (manifest, said) = checked(json).expect("used");
        let agents: Vec<ViewAgents> = manifest.views.iter().map(|view| view.agents).collect();
        assert_eq!(agents, [ViewAgents::Read, ViewAgents::None, ViewAgents::None, ViewAgents::None, ViewAgents::None]);
        let proposals: Vec<bool> = manifest.views.iter().map(View::proposals).collect();
        assert_eq!(proposals, [false, false, false, true, false]);
        assert_eq!(manifest.tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(), ["chats"]);
        for line in [
            "agents read no log",
            "agents is not read",
            "tool \"read\": UnifyTerm makes",
            "tool \"propose\": UnifyTerm makes",
        ] {
            assert!(said.iter().any(|said| said.contains(line)), "{line}: {said:?}");
        }
        assert_eq!(said.len(), 4, "{said:?}");
        // No view lets agents read, none takes proposals: a tool of either name is the plugin's own.
        let mut json = feishu();
        json["tools"] = serde_json::json!([{"name": "read", "title": "Read", "readOnly": true}]);
        assert_eq!(checked(json).expect("used").0.tools.len(), 1);
    }

    #[test]
    fn a_chart_a_log_and_a_calendar_are_components_and_a_chart_may_stand_under_a_table() {
        let chart = serde_json::json!({"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}});
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "cpu", "title": "CPU", "components": [{"type": "chart"}], "chart": chart},
            {"id": "out", "title": "Out", "components": [{"type": "log"}]},
            {"id": "week", "title": "Week", "components": [{"type": "calendar"}, {"type": "detail"}]},
            {"id": "procs", "title": "Processes", "columns": [{"id": "a", "title": "A"}], "chart": chart,
             "components": [{"type": "table"}, {"type": "detail"}, {"type": "chart", "follows": "row"}]},
            {"id": "host", "title": "Host", "columns": [{"id": "a", "title": "A"}], "chart": chart,
             "components": [{"type": "table"}, {"type": "chart", "follows": "sideways"}]},
            {"id": "bare", "title": "Bare", "columns": [{"id": "a", "title": "A"}],
             "components": [{"type": "table"}, {"type": "chart"}]}
        ]);
        let (manifest, said) = checked(json).expect("used");
        let kinds: Vec<(ViewKind, bool, Option<Follows>)> =
            manifest.views.iter().map(|view| (view.kind, view.details, view.chart_below())).collect();
        assert_eq!(
            kinds,
            [
                (ViewKind::Chart, false, None),
                (ViewKind::Log, false, None),
                (ViewKind::Agenda, false, None),
                (ViewKind::Table, true, Some(Follows::Row)),
                (ViewKind::Table, false, Some(Follows::View)),
                (ViewKind::Table, false, None),
            ]
        );
        assert!(said.iter().any(|line| line.contains("\"host\"") && line.contains("the whole view")), "{said:?}");
        assert!(said.iter().any(|line| line.contains("\"bare\": its chart is left out")), "{said:?}");
        assert_eq!(said.len(), 2, "{said:?}");
        // A chart with nothing to draw by is left out with its view, as a chart view always was.
        let mut json = feishu();
        json["views"] = serde_json::json!([{"id": "cpu", "title": "CPU", "components": [{"type": "chart"}]}]);
        assert_eq!(checked(json).expect("used").0.views, []);
    }

    #[test]
    fn a_line_of_numbers_comes_first_before_a_layout_and_a_table_may_be_a_tree() {
        /// How 0.24 read a component: a table had nothing more.
        #[derive(Deserialize, Debug, PartialEq, schemars::JsonSchema)]
        #[serde(tag = "type", rename_all = "lowercase")]
        enum Before {
            Table,
            #[serde(other)]
            Unknown,
        }
        /// A view as read: its id, kind, numbers, tree, whether the tree opens flat, chart under it.
        type Seen<'a> = (&'a str, ViewKind, Option<Follows>, bool, bool, Option<Follows>);
        let chart = serde_json::json!({"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}});
        let columns = serde_json::json!([{"id": "a", "title": "A"}]);
        let mut json = feishu();
        json["views"] = serde_json::json!([
            {"id": "procs", "title": "Processes", "columns": columns, "chart": chart,
             "components": [{"type": "stats", "follows": "row"}, {"type": "table", "tree": true}, {"type": "detail"},
                            {"type": "chart"}]},
            {"id": "feed", "title": "Feed", "kind": "inbox",
             "components": [{"type": "stats"}, {"type": "list"}, {"type": "detail"}]},
            {"id": "row-less", "title": "Row-less", "components": [{"type": "stats", "follows": "row"}, {"type": "log"}]},
            {"id": "odd", "title": "Odd", "columns": columns,
             "components": [{"type": "stats", "follows": "sideways"}, {"type": "table"}]},
            {"id": "last", "title": "Last", "kind": "table", "columns": columns,
             "components": [{"type": "table"}, {"type": "stats"}]},
            {"id": "twice", "title": "Twice", "kind": "table", "columns": columns,
             "components": [{"type": "stats"}, {"type": "stats"}, {"type": "table"}]},
            {"id": "alone", "title": "Alone", "kind": "table", "columns": columns, "components": [{"type": "stats"}]},
            {"id": "flat", "title": "Flat", "kind": "table", "columns": columns},
            {"id": "busiest", "title": "Busiest", "columns": columns, "components": [{"type": "table", "tree": "flat"}]},
            {"id": "odd-tree", "title": "Odd tree", "columns": columns,
             "components": [{"type": "table", "tree": "sideways"}]},
            {"id": "no-tree", "title": "No tree", "columns": columns, "components": [{"type": "table", "tree": false}]}
        ]);
        let (manifest, said) = checked(json).expect("used");
        let got: Vec<Seen<'_>> = manifest
            .views
            .iter()
            .map(|view| (view.id.as_str(), view.kind, view.stats(), view.tree(), view.opens_flat(), view.chart_below()))
            .collect();
        assert_eq!(
            got,
            [
                ("procs", ViewKind::Table, Some(Follows::Row), true, false, Some(Follows::View)),
                ("feed", ViewKind::Inbox, Some(Follows::View), false, false, None),
                ("row-less", ViewKind::Log, Some(Follows::View), false, false, None),
                ("odd", ViewKind::Table, Some(Follows::View), false, false, None),
                // Not first, twice, or alone: no layout, drawn as its kind, without numbers.
                ("last", ViewKind::Table, None, false, false, None),
                ("twice", ViewKind::Table, None, false, false, None),
                ("alone", ViewKind::Table, None, false, false, None),
                ("flat", ViewKind::Table, None, false, false, None),
                ("busiest", ViewKind::Table, None, true, true, None),
                // A word not known: a tree, opened as one.
                ("odd-tree", ViewKind::Table, None, true, false, None),
                ("no-tree", ViewKind::Table, None, false, false, None),
            ]
        );
        assert!(manifest.views[0].details, "the detail after the numbers counts");
        for (view, words) in [
            ("row-less", "follow the row, and it has no table"),
            ("odd", "stats follow something this UnifyTerm does not know"),
            ("last", "not a layout"),
            ("twice", "not a layout"),
            ("alone", "not a layout"),
            ("odd-tree", "its tree opens in a way this UnifyTerm does not know"),
        ] {
            assert!(
                said.iter().any(|line| line.contains(&format!("{view:?}")) && line.contains(words)),
                "{view}: {said:?}"
            );
        }
        assert_eq!(said.len(), 6, "{said:?}");
        // 0.24's reading (a table had nothing more): a table that says tree is still a table there.
        let before: Before = serde_json::from_value(serde_json::json!({"type": "table", "tree": true})).expect("read");
        assert_eq!(before, Before::Table);
        let table: Component =
            serde_json::from_value(serde_json::json!({"type": "table", "tree": true})).expect("read");
        assert_eq!(table, Component::Table { tree: Tree::Shown });
        let before: Before =
            serde_json::from_value(serde_json::json!({"type": "table", "tree": "flat"})).expect("read");
        assert_eq!(before, Before::Table, "0.24 reads a tree opened flat as a table too");
        for (tree, written) in [
            (Tree::No, serde_json::json!({"type": "table"})),
            (Tree::Shown, serde_json::json!({"type": "table", "tree": true})),
            (Tree::Flat, serde_json::json!({"type": "table", "tree": "flat"})),
        ] {
            assert_eq!(serde_json::to_value(Component::Table { tree }).expect("written"), written);
            assert_eq!(serde_json::from_value::<Component>(written).expect("read"), Component::Table { tree });
        }
    }

    #[test]
    fn rules_color_by_step_or_state_and_what_names_a_rule_not_had_is_left_out() {
        use crate::types::Color;
        let columns = serde_json::json!([
            {"id": "cpu", "title": "CPU", "kind": "share", "rule": "cpu"},
            {"id": "load", "title": "Load", "kind": "trend", "rule": "cpu"},
            {"id": "odd", "title": "Odd", "kind": "number", "rule": "nowhere"}
        ]);
        let chart = serde_json::json!({"type": "line", "x": {"kind": "time"}, "y": {"kind": "share", "rule": "gone"}});
        let mut json = feishu();
        json["rules"] = serde_json::json!({
            "cpu": {"base": "green", "steps": [{"from": 0.85, "color": "red"}, {"from": 0.6, "color": "yellow"}]},
            "ci": {"states": [{"state": "queued", "color": "faint"}, {"state": "success", "color": "green"},
                              {"state": "failure", "color": "red"}, {"state": "queued", "color": "blue"}]},
            "odd": {"steps": [{"from": 1, "color": "purple"}]}
        });
        json["views"] = serde_json::json!([
            {"id": "procs", "title": "Processes", "columns": columns, "chart": chart,
             "components": [{"type": "table"}, {"type": "chart"}]},
            {"id": "runs", "title": "Runs", "kind": "table", "columns": [{"id": "a", "title": "A"}],
             "components": [{"type": "stats"}, {"type": "timeline", "states": "ci"}]},
            {"id": "jobs", "title": "Jobs", "components": [{"type": "timeline", "states": "missing"}]},
            {"id": "bare", "title": "Bare", "place": "side", "components": [{"type": "timeline"}]},
            {"id": "out", "title": "Out", "components": [{"type": "log", "volume": true}]},
            {"id": "plain", "title": "Plain", "components": [{"type": "log"}]},
            {"id": "mixed", "title": "Mixed", "kind": "table", "columns": [{"id": "a", "title": "A"}],
             "components": [{"type": "table"}, {"type": "timeline"}]}
        ]);
        let (manifest, said) = checked(json).expect("used");
        // Steps put in the order of from; the first color of a state named twice.
        let cpu = &manifest.rules["cpu"];
        let froms: Vec<f64> = cpu.steps.iter().map(|step| step.from).collect();
        assert_eq!(froms, [0.6, 0.85]);
        assert_eq!(cpu.of_value(0.1), Some(RowTone::Color(Color::Green)), "below every step: the base");
        assert_eq!(cpu.of_value(0.6), Some(RowTone::Color(Color::Yellow)), "a step's from is its own");
        assert_eq!(cpu.of_value(0.84), Some(RowTone::Color(Color::Yellow)));
        assert_eq!(cpu.of_value(2.), Some(RowTone::Color(Color::Red)), "over the last: the last");
        assert_eq!(cpu.of_value(f64::NAN), Some(RowTone::Color(Color::Green)), "no number: the base");
        let odd = &manifest.rules["odd"];
        assert_eq!(odd.of_value(0.), None, "no base: the plain ink");
        assert_eq!(odd.of_value(1.), Some(RowTone::Color(Color::Unknown)), "a color not known: drawn as none");
        let ci = &manifest.rules["ci"];
        assert_eq!(ci.states.len(), 3);
        assert_eq!(ci.of_state("queued"), Some(RowTone::Faint), "the first of a state named twice");
        assert_eq!(ci.of_state("skipped"), None);
        assert!(ci.weight("failure") > ci.weight("success") && ci.weight("success") > ci.weight("queued"));
        assert_eq!(ci.weight("skipped"), 0, "a state not named is the least");
        // What names a rule the manifest has not: the name goes.
        let procs = &manifest.views[0];
        let rules: Vec<Option<&str>> = procs.columns.iter().map(|column| column.rule.as_deref()).collect();
        assert_eq!(rules, [Some("cpu"), Some("cpu"), None]);
        assert_eq!(procs.columns[1].kind, ColumnKind::Trend);
        assert_eq!(procs.chart.as_ref().and_then(|chart| chart.y.rule.as_deref()), None);
        // Timelines: alone or after a line of numbers; with a table, not a layout.
        let seen: Vec<(&str, ViewKind, Option<&str>, bool)> = manifest
            .views
            .iter()
            .map(|view| (view.id.as_str(), view.kind, view.timeline_states(), view.log_volume()))
            .collect();
        assert_eq!(
            seen,
            [
                ("procs", ViewKind::Table, None, false),
                ("runs", ViewKind::Timeline, Some("ci"), false),
                ("jobs", ViewKind::Timeline, None, false),
                ("bare", ViewKind::Timeline, None, false),
                ("out", ViewKind::Log, None, true),
                ("plain", ViewKind::Log, None, false),
                ("mixed", ViewKind::Table, None, false),
            ]
        );
        assert_eq!(manifest.views[1].stats(), Some(Follows::View));
        assert_eq!(manifest.views[3].place, Place::Main, "a timeline is drawn in the whole view only");
        for words in [
            "rule \"cpu\": its steps are not in the order of from",
            "rule \"ci\": the state \"queued\" is named twice",
            "its column \"odd\" names the rule \"nowhere\"",
            "its chart names the rule \"gone\"",
            "its timeline names the rule \"missing\"",
            "\"mixed\": its components are not a layout",
            "view \"bare\": a timeline is not shown at the side",
        ] {
            assert!(said.iter().any(|line| line.contains(words)), "{words}: {said:?}");
        }
        assert_eq!(said.len(), 7, "{said:?}");
        // Written back as read.
        let written = serde_json::to_value(&manifest).expect("written");
        assert_eq!(serde_json::from_value::<Manifest>(written).expect("read"), manifest);
    }

    #[test]
    fn what_0_26_adds_is_read_by_0_25_as_what_it_knows() {
        /// How 0.25 read a component and a column's kind.
        #[derive(Deserialize, Debug, PartialEq, schemars::JsonSchema)]
        #[serde(tag = "type", rename_all = "lowercase")]
        enum Before {
            Log,
            #[serde(other)]
            Unknown,
        }
        #[derive(Deserialize, Debug, PartialEq, schemars::JsonSchema)]
        #[serde(rename_all = "lowercase")]
        enum BeforeKind {
            Share,
            #[serde(other)]
            Unknown,
        }
        let log: Before = serde_json::from_value(serde_json::json!({"type": "log", "volume": true})).expect("read");
        assert_eq!(log, Before::Log, "a log with its volume is still a log there");
        let timeline: Before = serde_json::from_value(serde_json::json!({"type": "timeline"})).expect("read");
        assert_eq!(timeline, Before::Unknown, "a timeline is not known there: the view is drawn as its kind");
        let trend: BeforeKind = serde_json::from_value(serde_json::json!("trend")).expect("read");
        assert_eq!(trend, BeforeKind::Unknown, "a trend is shown as words there");
        // And a manifest of 0.25 reads here as it was.
        let mut json = feishu();
        json["views"] = serde_json::json!([{"id": "out", "title": "Out", "components": [{"type": "log"}]}]);
        let (manifest, said) = checked(json).expect("used");
        assert!(manifest.rules.is_empty() && said.is_empty() && !manifest.views[0].log_volume());
    }
}

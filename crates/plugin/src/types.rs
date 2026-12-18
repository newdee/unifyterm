//! The messages, as data. Field names on the wire are camelCase; a field a side does not know is
//! passed over (a newer plugin may say more than this version reads).

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

/// A point in time: milliseconds since 1970, UTC.
pub type Millis = i64;

/// UnifyTerm's first message: who it is, and what the plugin has to work with.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    pub protocol: u32,
    pub host: HostInfo,
    /// The folder that is the plugin's own: what it keeps, the files it hands over.
    #[schemars(extend("x-ut-path" = true))]
    pub data_dir: PathBuf,
    /// `[plugins.NAME.settings]`, as the settings file has it.
    #[serde(default)]
    pub settings: serde_json::Value,
    /// The proxy the settings name (`socks5://…`, `http://…`), if one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    /// The person's language, as `zh-CN`: `language.shown`, or the system's.
    pub locale: String,
    /// What it is started for: a plugin started for agents' tools need not listen for news.
    #[serde(default)]
    pub started_for: StartedFor,
}

/// What UnifyTerm starts a plugin for.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum StartedFor {
    /// The window: its views, its counts and notes.
    #[default]
    Window,
    /// `ut plugin check` or `add`: a hello, and it is ended.
    Check,
    /// `ut mcp`: its tools, for an agent.
    Tools,
    /// `ut plugin serve` (0.41): what keepane's web page asks, answered there and then; it keeps
    /// no loop, no long-lived connection, no file of the window's. A plugin that knows it says so
    /// in its hello (`Manifest::started_for`); one that does not is not used for the web.
    Web,
    /// A word this version does not know (a later UnifyTerm's): read, not refused.
    #[serde(other)]
    #[schemars(skip)]
    Other,
}

impl InitializeParams {
    /// What this UnifyTerm (`version`) greets a plugin with: its folder, its settings, the proxy
    /// the settings give it (`[plugins.NAME] proxy`, empty: none), and the person's language
    /// (`unifyterm_config::Language::tag`).
    #[must_use]
    pub fn from_host(version: &str, data_dir: PathBuf, settings: serde_json::Value, proxy: &str, locale: &str) -> Self {
        let proxy = proxy.trim();
        Self {
            protocol: crate::PROTOCOL,
            host: HostInfo {
                name: "UnifyTerm".into(),
                version: version.into(),
                os: std::env::consts::OS.into(),
                nerd_font: None,
                settings: serde_json::Map::new(),
            },
            data_dir,
            settings,
            proxy: (!proxy.is_empty()).then(|| proxy.to_owned()),
            locale: locale.to_owned(),
            started_for: StartedFor::Window,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostInfo {
    pub name: String,
    pub version: String,
    /// `windows`, `macos` or `linux`.
    pub os: String,
    /// Whether the font the window draws text in (`font.family`, or one of `font.fallbacks`) has
    /// Nerd Font icons: the window looks for the glyphs, not at the font's name (0.36). Told by
    /// the window only; a plugin started by `ut mcp` or `ut plugin check`, and older hosts, are
    /// not told: read that as no. Another font in the settings starts the plugins again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nerd_font: Option<bool>,
    /// The settings UnifyTerm tells its plugins (0.39), by name (`markdown.theme`, `font.size`,
    /// `language.shown`, `theme.name`, `font.family`): each as the settings file has it, its
    /// default when the file does not say, null when it is not set (the window then chooses).
    /// Told by the window and `ut mcp`, not to a check; in the window another value starts the
    /// plugins again. Which ones: the list
    /// `TO_PLUGINS` in `unifyterm-config`.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub settings: serde_json::Map<String, serde_json::Value>,
}

/// `items/list`: a page of a view's list.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemsListParams {
    pub view: String,
    /// One of the view's filters; none: everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// What the person searches for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Where the page before ended (`next` of its answer); none: from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Whose rows these are (0.41): the `of` of the action's `open` that brought the person to
    /// this view (a search's hits, a job's runs), until another `open` changes it; none when the
    /// view was opened as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemsList {
    pub items: Vec<Item>,
    /// There is more: pass this as `cursor` for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A row of a list: a chat, a notification, a ticket.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    pub time: Millis,
    #[serde(default)]
    pub unread: bool,
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Whose turn it is, when the plugin knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Waiting>,
}

/// A word on a row ("urgent", a group's name), in one of the theme's colors when given.
/// A plain string is a tag without a color.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(from = "TagForm")]
pub struct Tag {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

/// The two ways a tag may be written.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum TagForm {
    Text(String),
    Full {
        text: String,
        #[serde(default)]
        color: Option<Color>,
    },
}

impl From<TagForm> for Tag {
    fn from(form: TagForm) -> Self {
        match form {
            TagForm::Text(text) => Self { text, color: None },
            TagForm::Full { text, color } => Self { text, color },
        }
    }
}

/// A text cell of a table (a column of the kind `text`): words, or (0.38) words with an icon
/// before them in a color of its own, `{"text": "src", "icon": "\u{f07b}", "iconColor": "blue"}`.
/// Sorting and the search read `text` only; as a tree, the icon is after the indent and the fold.
/// A plain string is words without an icon. Before 0.38 UnifyTerm drew such an object as nothing:
/// send it only to a host at least 0.38 (`initialize`'s `host.version`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TextCell {
    pub text: String,
    /// A few characters (a Nerd Font glyph, an emoji), drawn before the words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The icon's color; none: the words' color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<Color>,
}

/// One of the theme's colors, by name: UnifyTerm draws it as the theme in use has it, so a
/// plugin looks right in every theme, dark or light. A name this version does not know is no color.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    #[serde(other)]
    Unknown,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Waiting {
    /// The newest message is someone else's.
    You,
    /// The newest is the person's own.
    Them,
}

/// `thread/get`: one item's messages.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadGetParams {
    pub view: String,
    pub id: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub people: Vec<String>,
    pub messages: Vec<Message>,
    /// An answer the plugin (or an agent through it) has written and not sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub author: String,
    /// The person's own message.
    #[serde(default)]
    pub mine: bool,
    pub time: Millis,
    /// Its words, read as `format` says: nothing in them is run, and images are fetched only as
    /// the settings' `[images]` say.
    pub text: String,
    /// How `text` is read: `text` (when not given), `markdown` or `html`. A word this version does
    /// not know is read as `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// An `http` or `https` address that completes relative links and images in `text`: an
    /// article's own address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// What it quotes, folded under it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted: Option<String>,
    #[serde(default)]
    pub files: Vec<FileInfo>,
}

impl Message {
    /// How its text is read; `Err` with the word when this version does not know it (read as text).
    pub fn format(&self) -> Result<unifyterm_rich::Format, &str> {
        match self.format.as_deref() {
            None => Ok(unifyterm_rich::Format::Text),
            Some(word) => unifyterm_rich::Format::of(word).ok_or(word),
        }
    }

    /// Its text as blocks; what it quotes stays apart, in `quoted`.
    pub fn read(&self) -> unifyterm_rich::Read {
        let format = self.format().unwrap_or_default();
        unifyterm_rich::read(format, &self.text, self.base.as_deref(), unifyterm_rich::Quotes::Keep)
    }

    /// Its text for an agent: Markdown and plain text as they are, HTML as the words shown, with
    /// links' addresses.
    pub fn for_agents(&self) -> String {
        match self.format() {
            Ok(unifyterm_rich::Format::Html) => self.read().doc.for_agents(),
            _ => self.text.clone(),
        }
    }
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub name: String,
    pub bytes: u64,
}

/// `file/get`: a message's file, written by the plugin into its own folder.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileGetParams {
    pub view: String,
    pub item: String,
    pub message: String,
    pub index: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileGot {
    #[schemars(extend("x-ut-path" = true))]
    pub path: PathBuf,
}

impl FileGot {
    /// The file, if it is in the plugin's folder and there: UnifyTerm opens or copies only
    /// files the plugin was given to write, not any path it names.
    pub fn within(&self, data_dir: &Path) -> Result<PathBuf> {
        let folder = data_dir.canonicalize().with_context(|| format!("the plugin's folder {}", data_dir.display()))?;
        let file = self.path.canonicalize().with_context(|| format!("the file {}", self.path.display()))?;
        if !file.starts_with(&folder) {
            bail!("{} is not in the plugin's folder", self.path.display());
        }
        if !file.is_file() {
            bail!("{} is not a file", self.path.display());
        }
        Ok(file)
    }
}

/// `action/run`: an action the person chose (and confirmed, when it asks).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActionRunParams {
    pub action: String,
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// What was written, for an action whose input is `compose`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compose: Option<Compose>,
    /// What the form's fields were given, by field id, for an action whose input is a form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<std::collections::BTreeMap<String, FormValue>>,
    /// The rows marked in a table, for an action that acts on many (`many`); `item` is still the
    /// row at the cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
}

/// What a form's field was given: text, or the people of a `people` field.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged)]
pub enum FormValue {
    Text(String),
    Many(Vec<String>),
}

impl Default for FormValue {
    fn default() -> Self {
        Self::Text(String::new())
    }
}

/// `events/list`: an agenda view's events between two times.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsListParams {
    pub view: String,
    /// The first moment asked for, and the moment after the last.
    pub from: Millis,
    pub to: Millis,
    /// One of the view's filters (its calendars); none: everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsList {
    pub events: Vec<Event>,
}

/// An event of a calendar. Its actions (accept, decline) are the plugin's, on `item`: the event's id.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    pub title: String,
    pub start: Millis,
    /// After `start`; an event that gives an end before its start is drawn as lasting no time.
    pub end: Millis,
    /// It takes whole days: drawn above the hours, on each day it covers.
    #[serde(default)]
    pub all_day: bool,
    #[serde(default, rename = "where", skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// Its calendar, in one of the theme's colors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Tag>,
    /// The person's answer to it.
    #[serde(default)]
    pub status: Answer,
    #[serde(default)]
    pub people: Vec<Person>,
    /// Plain text, shown as it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// An answer to an invitation: the person's, or one of the people's.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    #[default]
    Accepted,
    Tentative,
    Declined,
    /// Not answered yet: it waits for an answer.
    Invited,
    #[serde(other)]
    Unknown,
}

/// Someone: of an event, or offered by `people/suggest`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub name: String,
    /// How the plugin reaches them (a mail address, an account id); given back in a form as it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// Their answer, at an event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
}

/// `people/suggest`: the people whose name or address has `query` in it, as a `people` field is typed.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeopleSuggestParams {
    pub query: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeopleSuggested {
    pub people: Vec<Person>,
}

/// What the person wrote: the people it goes to, and the words.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Compose {
    #[serde(default)]
    pub to: Vec<String>,
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    pub body: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ActionDone {
    /// A line to show: what came of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// An item to show now (a chat just started; a container's log).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<ItemRef>,
    /// A command to run in a new tab (a shell in a container): UnifyTerm asks first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<TabOpen>,
    /// A file on this machine to show whole in place of the view (0.40), by its full path:
    /// UnifyTerm reads it, draws it and turns its pages (a PDF's pages, a picture, a video played,
    /// Markdown, JSON or other text); `h` or Esc goes back. An older UnifyTerm does not read this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-ut-path" = true))]
    pub preview: Option<String>,
    /// Words to copy (0.41): UnifyTerm puts them on its side's clipboard (the window: this
    /// machine's; keepane's web page: the phone's), so the plugin need not write a clipboard that
    /// may not be the person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
}

/// Where an action's answer takes the person: a view, and in it a row to choose (`item`), or whose
/// rows to show (`of`, 0.41: a search's hits, a job's runs; asked for with every list of the view
/// until another `open` changes it). For a log, a chart or a timeline, `item` is what it is of, as
/// before. A plugin gives `of` without `item` to a UnifyTerm 0.41 or later only: an older one
/// needs `item`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

/// A command to run in a new tab, shown in full in the question asked before it runs.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TabOpen {
    /// After the plugin's name in the tab's title.
    #[serde(default)]
    pub title: String,
    /// The program and its arguments; empty (or none given): no tab, the rest of the answer kept.
    #[serde(default)]
    pub command: Vec<String>,
}

/// `rows/list`'s answer: a page of a table.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RowsList {
    pub rows: Vec<Row>,
    /// There is more: pass this as `cursor` for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// How many rows each of the view's filters keeps, by the filter's name (0.32), given with a
    /// first page. The plugin counts, as it filters. An entry that is not a whole number of 0 or
    /// more is let go alone: the rows are read all the same.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty", deserialize_with = "whole_counts")]
    pub counts: std::collections::BTreeMap<String, u64>,
}

/// The counts that are whole numbers of 0 or more; anything else given is none.
fn whole_counts<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, u64>, D::Error> {
    let given = serde_json::Value::deserialize(deserializer)?;
    let Some(given) = given.as_object() else { return Ok(std::collections::BTreeMap::new()) };
    Ok(given.iter().filter_map(|(name, count)| Some((name.clone(), count.as_u64()?))).collect())
}

/// A row of a table: its cells by column id, read as the column's kind says.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    #[serde(default)]
    pub cells: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<RowTone>,
    /// The row it is under, in a table drawn as a tree (0.25): its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

/// `stats/get` (0.25): the line of numbers over a view, of the whole view or of one row.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatsGetParams {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// The row at the cursor, when the numbers follow it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// Whose rows the view shows (0.41), as `rows/list` is given it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

/// `stats/get`'s answer.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatsList {
    #[serde(default)]
    pub stats: Vec<Stat>,
}

/// One number of the line: its label, and its value read as a table's cell of `kind` is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub label: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub kind: crate::manifest::ColumnKind,
    /// The value in one of the theme's colors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Color>,
    /// The manifest's rule coloring the value, over `tone` (0.26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The values read before drawn after it as a small line, kept by UnifyTerm (0.26).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trend: bool,
}

/// The most numbers drawn in the line over a view.
pub const STATS_MOST: usize = 12;

/// `spans/list` (0.26): a timeline's rows.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpansListParams {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// What it is the timeline of (a table's row, through an action's `open`); none: the plugin's own choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

/// `spans/list`'s answer.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpansList {
    #[serde(default)]
    pub rows: Vec<SpanRow>,
}

/// A row of a timeline: its segments of states, and the row it is under.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpanRow {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub label: String,
    /// None for a row under which others are: UnifyTerm draws theirs, the most pressing at each moment.
    #[serde(default)]
    pub segments: Vec<Segment>,
}

/// A stretch of time in one state; no end: it goes on now.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start: Millis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Millis>,
    #[serde(default)]
    pub state: String,
}

/// The last moment there is to draw: 9999-12-31 23:59:59.999 UTC. A segment that starts before
/// 1970 or after it is not drawn, so that every length between two moments is a number.
pub const MOMENT_LAST: Millis = 253_402_300_799_999;

/// The most rows of a timeline drawn, and the most segments of a row.
pub const SPAN_ROWS_MOST: usize = 2000;
pub const SEGMENTS_MOST: usize = 500;
/// The most numbers of a `trend` cell drawn: the last.
pub const TREND_MOST: usize = 120;

/// How a whole row is marked: faint (stopped, done), or its first cell in one of the theme's colors.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(from = "String", into = "String")]
pub enum RowTone {
    Faint,
    Color(Color),
}

impl From<String> for RowTone {
    fn from(name: String) -> Self {
        if name == "faint" {
            return Self::Faint;
        }
        Self::Color(serde_json::from_value(serde_json::Value::String(name)).unwrap_or(Color::Unknown))
    }
}

impl From<RowTone> for String {
    fn from(tone: RowTone) -> Self {
        match tone {
            RowTone::Faint => "faint".to_owned(),
            RowTone::Color(color) => {
                serde_json::to_value(color).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
            }
        }
    }
}

/// `row/get`: one row of a table, shown beside it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RowGetParams {
    pub view: String,
    pub id: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RowDetails {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub fields: Vec<DetailField>,
    /// Plain text, shown as it is in a fixed-width font (`kubectl describe`); or (0.38) read as
    /// `format` says.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// How `text` is read (0.38): `text` (none: the same), `markdown`, `html`, `diff` or `json`,
    /// as a message's `format`, drawn as messages are; a word this version does not know is text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// A file on this machine that UnifyTerm shows itself in place of `text` when it can (0.38): a
    /// picture (PNG, JPEG, GIF, WebP, BMP), a PDF's first page, or (0.40) a video's first frame (by its
    /// name, as `ut view` tells a video; ffmpeg reads it); a full path, read up to 64 MB.
    /// `text` is shown when the file cannot be shown, and by an older UnifyTerm, which does not
    /// read this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-ut-path" = true))]
    pub file: Option<String>,
}

impl RowDetails {
    /// How its text is read; `Err` with the word when this version does not know it (read as text).
    pub fn format(&self) -> Result<unifyterm_rich::Format, &str> {
        match self.format.as_deref() {
            None => Ok(unifyterm_rich::Format::Text),
            Some(word) => unifyterm_rich::Format::of(word).ok_or(word),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DetailField {
    pub label: String,
    pub value: String,
}

/// `log/open`: a log view's stream begins (again).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogOpenParams {
    pub view: String,
    /// What it is the log of (a table's row, through an action's `open`); none: the plugin's own choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// The time of the last line already shown: the lines after it, none twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Millis>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogOpened {
    /// What its `log/lines` and `log/ended` name.
    pub stream: String,
    #[serde(default)]
    pub title: String,
    /// Its sources, when there are several: each line names one.
    #[serde(default)]
    pub sources: Vec<String>,
}

/// `log/close`: the stream is no longer shown.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogCloseParams {
    pub stream: String,
}

/// The most lines one `log/lines` may bring: more are let go (and said in the log).
pub const LOG_LINES_MOST: usize = 1000;

/// `log/lines`: lines of an open stream, oldest first.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogLines {
    pub stream: String,
    pub lines: Vec<LogLine>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    #[serde(default)]
    pub time: Millis,
    /// Plain text; its ANSI colors are drawn in the theme's, every other control sequence left out.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    /// Which of the stream's sources it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// How much a log line matters.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
    /// One this version does not know: shown, as no level.
    #[serde(other)]
    Unknown,
}

/// `series/list`: a chart's series, between `from` and `to` when its x is time and it has ranges.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeriesListParams {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    /// What it is the chart of (a table's row, through an action's `open`); none: the plugin's own choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Millis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Millis>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeriesList {
    #[serde(default)]
    pub series: Vec<Series>,
    /// The names of the x places, when the chart's x is a category.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    /// Lines drawn at an x, with a word: a deploy, a restart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<ChartMark>,
}

/// A series: its points as `[x, y]`, in the order of x.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChartMark {
    pub x: f64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

/// `chart/points`: new points of a chart's series, to go after the ones it has.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChartPoints {
    pub view: String,
    #[serde(default)]
    pub series: Vec<SeriesPoints>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeriesPoints {
    pub id: String,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
}

/// `log/ended`: the stream has ended (the container stopped), and why.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogEnded {
    pub stream: String,
    #[serde(default)]
    pub why: String,
}

/// `badge`: the number by the plugin in the row of tabs.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Badge {
    pub view: String,
    pub count: u32,
}

/// `notify`: something new, said at the window's foot (and to `on_new`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Notify {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// `view/changed`: what UnifyTerm shows of a view is old; read it again (only `items`, when given).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ViewChanged {
    pub view: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<String>>,
}

/// `status`: the line at the view's top ("synced 10:42", "signed out").
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub text: String,
    #[serde(default)]
    pub tone: Tone,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Fine,
    Waiting,
    Wrong,
}

/// A field of a source, as UnifyTerm and the plugin pass it (0.21): words, or the name of one of
/// the plugin's secrets (a field of kind `secret`; UnifyTerm keeps its value, the plugin reads it
/// with `secret/get`).
/// A number or a yes/no the plugin gives is read as its words: one such field does not make the
/// whole list unreadable.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[serde(untagged, from = "SourceRead")]
pub enum SourceValue {
    Secret { secret: String },
    Text(String),
}

/// A field as a plugin may write it.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
enum SourceRead {
    Secret { secret: String },
    Text(String),
    Number(serde_json::Number),
    Bool(bool),
}

impl From<SourceRead> for SourceValue {
    fn from(read: SourceRead) -> Self {
        match read {
            SourceRead::Secret { secret } => Self::Secret { secret },
            SourceRead::Text(text) => Self::Text(text),
            SourceRead::Number(number) => Self::Text(number.to_string()),
            SourceRead::Bool(yes) => Self::Text(yes.to_string()),
        }
    }
}

/// Where a source comes from: the settings (read only here), or added here.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SourceFrom {
    Settings,
    #[default]
    Here,
    /// A word this version does not know: read only, as one from the settings.
    #[serde(other)]
    Unknown,
}

/// `sources/list` (0.21): the entries of a sources view.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourcesListParams {
    pub view: String,
}

/// One of the person's own entries: its fields by id, where it comes from, how it is.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, SourceValue>,
    #[serde(default)]
    pub from: SourceFrom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Status>,
    /// When it was last read, milliseconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<i64>,
    /// How many it holds (articles, events).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourcesList {
    #[serde(default)]
    pub sources: Vec<Source>,
    /// Entries agents proposed, waiting for the person (0.22).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<Proposal>,
}

/// An entry an agent proposed: its fields (no secret), and the agent, as it named itself.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    #[serde(default)]
    pub fields: std::collections::BTreeMap<String, SourceValue>,
    #[serde(default)]
    pub by: String,
}

/// `sources/propose` (0.22): an entry an agent proposes; the person takes it or not.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceProposeParams {
    pub view: String,
    pub fields: std::collections::BTreeMap<String, SourceValue>,
    pub by: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceProposed {
    pub id: String,
}

/// `sources/decline` (0.22): the person did not take the proposal `id`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceDeclineParams {
    pub view: String,
    pub id: String,
}

/// `sources/add`: an entry the person gave, its secret fields already kept by UnifyTerm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceAddParams {
    pub view: String,
    pub fields: std::collections::BTreeMap<String, SourceValue>,
    /// The proposal it takes, if it does: the plugin drops it once the entry is added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceAdded {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `sources/update`: the fields that may be changed, as the person left them.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceUpdateParams {
    pub view: String,
    pub id: String,
    pub fields: std::collections::BTreeMap<String, SourceValue>,
}

/// `sources/remove`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceRemoveParams {
    pub view: String,
    pub id: String,
}

/// What `sources/update` and `sources/remove` answer: a line to show, if any.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceDone {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
/// `host/log`: a line for UnifyTerm's log.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Log {
    pub text: String,
}

/// `tool/call`: one of the plugin's tools, called by an agent through `ut mcp`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallParams {
    /// As the manifest names it (without the `<plugin>_` agents see).
    pub name: String,
    /// As the agent gave them, for the tool's `inputSchema`.
    #[serde(default)]
    pub arguments: serde_json::Value,
}

/// `tool/call`'s answer, as an MCP tool's: its text, and whether it failed.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolDone {
    #[serde(default)]
    pub content: Vec<ToolText>,
    #[serde(default)]
    pub is_error: bool,
    /// With `is_error`, from a tool that sends: it may have sent all the same (it asked, and no
    /// answer came that says what happened); counted as sent (0.30).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maybe_sent: bool,
}

/// A piece of a tool's answer. Only text is passed on to agents.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolText {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: String,
}

/// `secret/get`, `secret/delete`: one of the plugin's own secrets, by its name.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretName {
    pub name: String,
}

/// `secret/get`'s answer: the secret, none when none is kept.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretGot {
    #[serde(default)]
    pub value: Option<String>,
}

/// `secret/set`: keeps `value` as the plugin's secret `name` (sealed, apart from other plugins').
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretSet {
    pub name: String,
    pub value: String,
}

/// `host/open`, shortly after the person ran one of the plugin's actions: exactly one of an
/// address for the system's browser (a sign-in page) and, since 0.35, a file or folder for the
/// program the system opens it with (UnifyTerm starts it, so it stays when the plugin stops).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HostOpen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-ut-path" = true))]
    pub path: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_sources_is_read_whatever_it_leaves_out_and_a_number_is_words() {
        let list: SourcesList = serde_json::from_value(serde_json::json!({"sources": [
            {"id": "a"},
            {"id": "b", "from": "elsewhere", "fields": {"port": 8080, "on": true, "url": "https://x", "key": {"secret": "k"}}}
        ]}))
        .expect("read");
        assert_eq!(
            (list.sources[0].from, list.sources[0].fields.len()),
            (SourceFrom::Here, 0),
            "nothing said: added here"
        );
        let b = &list.sources[1];
        assert_eq!(b.from, SourceFrom::Unknown, "a word not known");
        assert_eq!(b.fields["port"], SourceValue::Text("8080".into()), "a number is shown as it is");
        assert_eq!(b.fields["on"], SourceValue::Text("true".into()));
        assert_eq!(b.fields["key"], SourceValue::Secret { secret: "k".into() });
        let empty: SourcesList = serde_json::from_value(serde_json::json!({})).expect("read");
        assert_eq!(empty.sources, []);
        // What UnifyTerm sends is as before: words, or a secret's name.
        assert_eq!(serde_json::to_value(&b.fields["key"]).expect("written"), serde_json::json!({"secret": "k"}));
        assert_eq!(serde_json::to_value(&b.fields["port"]).expect("written"), serde_json::json!("8080"));
    }

    #[test]
    fn fields_are_camel_case_and_what_is_absent_is_left_out() {
        let params = InitializeParams {
            protocol: crate::PROTOCOL,
            host: HostInfo {
                name: "UnifyTerm".into(),
                version: "1.0.0".into(),
                os: "macos".into(),
                nerd_font: None,
                settings: serde_json::Map::new(),
            },
            data_dir: PathBuf::from("/data/plugins/feishu"),
            settings: serde_json::json!({"app_id": "x"}),
            proxy: None,
            locale: "zh-CN".into(),
            started_for: StartedFor::Tools,
        };
        let json = serde_json::to_value(&params).expect("written");
        assert_eq!(json["dataDir"], "/data/plugins/feishu", "camelCase on the wire");
        assert!(json.get("proxy").is_none(), "no proxy: no field");
        assert_eq!(json["startedFor"], "tools");
        assert_eq!(serde_json::from_value::<InitializeParams>(json).expect("read back"), params);
    }

    #[test]
    fn the_plugin_is_told_the_language_and_the_proxy_given() {
        let params = InitializeParams::from_host(
            "1",
            PathBuf::new(),
            serde_json::Value::Null,
            " socks5://127.0.0.1:7890 ",
            "en",
        );
        assert_eq!(params.proxy.as_deref(), Some("socks5://127.0.0.1:7890"));
        assert_eq!(InitializeParams::from_host("1", PathBuf::new(), serde_json::Value::Null, " ", "en").proxy, None);
        // The settings told (0.39): left out when there are none, as an older host greets; read
        // as none from one.
        let mut host = InitializeParams::from_host("1", PathBuf::new(), serde_json::Value::Null, "", "en").host;
        let older = serde_json::to_value(&host).expect("written");
        assert!(older.get("settings").is_none(), "{older}");
        assert_eq!(serde_json::from_value::<HostInfo>(older).expect("read").settings, serde_json::Map::new());
        host.settings.insert("markdown.theme".into(), "book".into());
        let told = serde_json::to_value(&host).expect("written");
        assert_eq!(told["settings"], serde_json::json!({"markdown.theme": "book"}));
        let told = InitializeParams::from_host("1", PathBuf::new(), serde_json::Value::Null, "", "zh-TW").locale;
        assert_eq!(told, "zh-TW");
    }

    #[test]
    fn a_plugin_may_say_more_or_less_than_this_version_knows() {
        // More: a field of a later version is passed over. Less: what has a default may be absent.
        let item: Item = serde_json::from_str(r#"{"id":"c1","title":"Lin","time":5,"color":"red"}"#)
            .expect("read with a field more");
        assert_eq!((item.id.as_str(), item.unread, item.tags.len(), item.waiting), ("c1", false, 0, None));
        let message: Message =
            serde_json::from_str(r#"{"id":"m","author":"Lin","time":1,"text":"hi"}"#).expect("read with fields less");
        assert!(!message.mine && message.files.is_empty() && message.quoted.is_none(), "defaults");
        let status: Status = serde_json::from_str(r#"{"text":"synced"}"#).expect("no tone");
        assert_eq!(status.tone, Tone::Fine);
        assert_eq!(serde_json::to_string(&Waiting::You).expect("written"), r#""you""#);
    }

    #[test]
    fn a_tag_is_a_word_or_a_word_in_a_color_of_the_theme() {
        let item: Item = serde_json::from_str(
            r#"{"id":"c","title":"t","time":0,"tags":["work",{"text":"urgent","color":"red"},{"text":"x","color":"chartreuse"}]}"#,
        )
        .expect("read");
        assert_eq!(item.tags[0], Tag { text: "work".into(), color: None }, "a plain string");
        assert_eq!(item.tags[1].color, Some(Color::Red));
        assert_eq!(item.tags[2].color, Some(Color::Unknown), "a color it does not know is read, and drawn as none");
        let written = serde_json::to_value(&item.tags[1]).expect("written");
        assert_eq!(written, serde_json::json!({"text": "urgent", "color": "red"}));
    }

    #[test]
    fn an_event_and_a_form_s_values_read_as_the_plugin_writes_them() {
        let event: Event = serde_json::from_str(
            r#"{"id":"e1","title":"Standup","start":1,"end":2,"where":"Room 4","calendar":{"text":"Work","color":"blue"},
               "status":"invited","people":[{"name":"Lin","answer":"accepted"},{"name":"Ops","answer":"later"}]}"#,
        )
        .expect("an event");
        assert_eq!((event.place.as_str(), event.status, event.all_day), ("Room 4", Answer::Invited, false));
        assert_eq!(event.people[1].answer, Some(Answer::Unknown), "an answer it does not know");
        assert_eq!(serde_json::to_value(&event).expect("written")["where"], "Room 4", "where on the wire");
        let bare: Event = serde_json::from_str(r#"{"id":"e","title":"t","start":0,"end":0}"#).expect("fewest fields");
        assert_eq!(bare.status, Answer::Accepted, "an event of the person's own");
        let run: ActionRunParams = serde_json::from_str(
            r#"{"action":"new","view":"cal","form":{"title":"Review","people":["lin@example.com","ops@example.com"]}}"#,
        )
        .expect("a run");
        let form = run.form.expect("its form");
        assert_eq!(form["title"], FormValue::Text("Review".into()));
        assert_eq!(form["people"], FormValue::Many(vec!["lin@example.com".into(), "ops@example.com".into()]));
    }

    #[test]
    fn a_table_s_rows_and_a_log_s_lines_read_as_the_plugin_writes_them() {
        let page: RowsList = serde_json::from_str(
            r#"{"rows":[
                {"id":"p1","cells":{"name":"api-7f9c","restarts":2,"status":{"text":"Running","color":"green"}}},
                {"id":"p2","cells":{},"tone":"red"},{"id":"p3","tone":"faint"},{"id":"p4","tone":"chartreuse"}],
               "next":"page-2"}"#,
        )
        .expect("rows");
        assert_eq!(page.rows[0].cells["restarts"], serde_json::json!(2));
        let tones: Vec<Option<RowTone>> = page.rows.iter().map(|row| row.tone).collect();
        assert_eq!(
            tones,
            [None, Some(RowTone::Color(Color::Red)), Some(RowTone::Faint), Some(RowTone::Color(Color::Unknown))],
            "a color it does not know is read, and drawn as none"
        );
        assert_eq!(serde_json::to_value(&page.rows[1]).expect("written")["tone"], "red", "written back as it came");
        assert_eq!(serde_json::to_value(&page.rows[2]).expect("written")["tone"], "faint");
        assert!(page.counts.is_empty(), "no counts given: none");
        assert!(!serde_json::to_value(&page).expect("written").as_object().expect("an object").contains_key("counts"));
        let lines: LogLines = serde_json::from_str(
            r#"{"stream":"s1","lines":[{"time":5,"text":"up","level":"info","source":"api-1"},
                {"text":"no time, no level"},{"time":6,"text":"odd","level":"notice"}]}"#,
        )
        .expect("lines");
        let levels: Vec<Option<Level>> = lines.lines.iter().map(|line| line.level).collect();
        assert_eq!(levels, [Some(Level::Info), None, Some(Level::Unknown)]);
        assert_eq!((lines.lines[1].time, lines.lines[0].source.as_deref()), (0, Some("api-1")));
        let done: ActionDone =
            serde_json::from_str(r#"{"tab":{"title":"sh","command":["kubectl","exec","-it","p1","--","sh"]}}"#)
                .expect("a tab");
        assert_eq!(done.tab.expect("its tab").command.len(), 6);
        let done: ActionDone =
            serde_json::from_str(r#"{"note":"opened","preview":"/data/report.pdf"}"#).expect("a preview");
        assert_eq!((done.preview.as_deref(), done.note.as_deref()), (Some("/data/report.pdf"), Some("opened")));
        let done: ActionDone = serde_json::from_str(r#"{"note":"done"}"#).expect("as before 0.40");
        assert!(done.preview.is_none(), "no preview when none is asked");
        let run = ActionRunParams { items: Some(vec!["p1".into(), "p2".into()]), ..ActionRunParams::default() };
        assert_eq!(serde_json::to_value(&run).expect("written")["items"], serde_json::json!(["p1", "p2"]));
        assert!(serde_json::to_value(ActionRunParams::default()).expect("written").get("items").is_none());
        let opened: LogOpened = serde_json::from_str(r#"{"stream":"s1"}"#).expect("fewest fields");
        assert!(opened.sources.is_empty() && opened.title.is_empty());
    }

    #[test]
    fn copy_of_and_a_later_start_are_read_and_an_older_answer_still_is() {
        let done: ActionDone =
            serde_json::from_str(r#"{"copy":"ssh root@example.com","open":{"view":"runs","of":"build"}}"#)
                .expect("0.41");
        assert_eq!(done.copy.as_deref(), Some("ssh root@example.com"));
        let open = done.open.expect("where it goes");
        assert_eq!((open.view.as_str(), open.item.as_deref(), open.of.as_deref()), ("runs", None, Some("build")));
        let older: ActionDone = serde_json::from_str(r#"{"open":{"view":"log","item":"a1"}}"#).expect("before 0.41");
        assert_eq!(older.open.expect("there").of, None);
        assert!(serde_json::to_value(ActionDone::default()).expect("written").get("copy").is_none());
        let asked = ItemsListParams { view: "runs".into(), of: Some("build".into()), ..ItemsListParams::default() };
        assert_eq!(serde_json::to_value(&asked).expect("written")["of"], serde_json::json!("build"));
        let unasked = ItemsListParams { view: "runs".into(), ..ItemsListParams::default() };
        assert!(serde_json::to_value(&unasked).expect("written").get("of").is_none(), "not sent when none");
        let later: StartedFor = serde_json::from_str(r#""somewhere-later""#).expect("read, not refused");
        assert_eq!(later, StartedFor::Other);
        assert_eq!(serde_json::to_value(StartedFor::Web).expect("written"), serde_json::json!("web"));
    }

    #[test]
    fn a_filter_s_count_is_read_when_whole_and_a_wrong_one_costs_only_itself() {
        let page: RowsList = serde_json::from_str(
            r#"{"rows":[{"id":"a"}],"counts":{"All":6,"Online":4,"Offline":0,"Gone":-1,"Half":2.5,"Word":"3","None":null}}"#,
        )
        .expect("the rows, with counts");
        assert_eq!(page.rows.len(), 1, "the rows are read whatever the counts are");
        let counts: Vec<(&str, u64)> = page.counts.iter().map(|(name, count)| (name.as_str(), *count)).collect();
        assert_eq!(counts, [("All", 6), ("Offline", 0), ("Online", 4)]);
        assert_eq!(
            serde_json::to_value(&page).expect("written")["counts"],
            serde_json::json!({"All":6,"Offline":0,"Online":4})
        );
        for odd in [r#""counts":[1,2]"#, r#""counts":"many""#, r#""counts":null"#, r#""counts":7"#] {
            let page: RowsList = serde_json::from_str(&format!(r#"{{"rows":[{{"id":"a"}}],{odd}}}"#)).expect(odd);
            assert!(page.counts.is_empty() && page.rows.len() == 1, "{odd}: no counts, the rows still read");
        }
    }

    #[test]
    fn a_chart_s_series_and_its_new_points_read_as_the_plugin_writes_them() {
        let list: SeriesList = serde_json::from_str(
            r#"{"series":[{"id":"a","title":"api-1","color":"cyan","points":[[1,0.2],[2,0.25]]},{"id":"b"}],
                "categories":["GET /cart"],"marks":[{"x":2,"text":"deploy"}]}"#,
        )
        .expect("series");
        assert_eq!(list.series[0].points, [[1., 0.2], [2., 0.25]]);
        assert!(list.series[1].points.is_empty() && list.series[1].title.is_empty(), "fewest fields");
        assert_eq!((list.categories.len(), list.marks[0].text.as_str(), list.marks[0].color), (1, "deploy", None));
        let empty: SeriesList = serde_json::from_str("{}").expect("nothing at all");
        assert_eq!(empty.series, []);
        let points: ChartPoints =
            serde_json::from_str(r#"{"view":"cpu","series":[{"id":"a","points":[[3,0.3]]}]}"#).expect("points");
        assert_eq!(points.series[0].points, [[3., 0.3]]);
        assert!(
            serde_json::from_str::<SeriesList>(r#"{"series":[{"id":"a","points":[[1]]}]}"#).is_err(),
            "a point is two numbers"
        );
        let asked = SeriesListParams { view: "cpu".into(), from: Some(1), to: Some(2), ..Default::default() };
        assert_eq!(
            serde_json::to_value(&asked).expect("written"),
            serde_json::json!({"view": "cpu", "from": 1, "to": 2})
        );
    }

    #[test]
    fn a_file_is_opened_only_from_the_plugin_s_own_folder() {
        let root = tempfile::tempdir().expect("a folder");
        let data = root.path().join("plugin");
        std::fs::create_dir_all(&data).expect("its folder");
        let inside = data.join("a.txt");
        std::fs::write(&inside, b"x").expect("written");
        let outside = root.path().join("secret.txt");
        std::fs::write(&outside, b"x").expect("written");
        assert!(FileGot { path: inside }.within(&data).is_ok(), "its own file");
        assert!(FileGot { path: outside }.within(&data).is_err(), "a file elsewhere is refused");
        let climbing = data.join("..").join("secret.txt");
        assert!(FileGot { path: climbing }.within(&data).is_err(), "nor by .. out of the folder");
        assert!(FileGot { path: data.join("none.txt") }.within(&data).is_err(), "nor one that is not there");
        assert!(FileGot { path: data.clone() }.within(&data).is_err(), "nor the folder itself");
    }
}

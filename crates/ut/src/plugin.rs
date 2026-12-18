//! `ut plugin`: the plugins in the settings (`[plugins.NAME]`), and a look at one: started, greeted,
//! what it offers and what of it is left out (`docs/plan-plugins.md`). Nothing here sends anything
//! to a plugin but the greeting and `shutdown`.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, BufRead, IsTerminal as _, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use unicode_width::UnicodeWidthStr;
use unifyterm_config::{Config, File, Plugin};
use unifyterm_plugin::client::Looked;
use unifyterm_plugin::folder;
use unifyterm_plugin::host::Host;
use unifyterm_plugin::manifest::{
    Agents, ColumnKind, Component, FieldKind, Follows, Input, Manifest, Place, Scope, Tree, ViewAgents, ViewKind,
};
use unifyterm_plugin::source;
use unifyterm_plugin::types::{InitializeParams, StartedFor};
use unifyterm_secrets::Keeper;

pub(crate) const USAGE: &str = "usage: ut plugin                    the plugins in the settings
       ut plugin list               the same
       ut plugin check NAME         start it, say hello, print what it offers and what of it is left out
       ut plugin check -- PROGRAM [ARGUMENT...]  the same for a program not in the settings yet
       ut plugin add NAME [--yes] -- PROGRAM [ARGUMENT...]  check it, print what it offers, and put it
                                    in the settings as [plugins.NAME] once you say yes
       ut plugin remove NAME [--yes]  take it out of the settings, and what it keeps here
       ut plugin search [WORD...]   what the sources offer (all of it, or with the words)
       ut plugin install NAME [--yes]  download it from a source, check it, and add it
       ut plugin update [NAME] [--yes]  a later version of the plugins installed from a source
       ut plugin source             the sources (newdee/ut-plugins unless you say otherwise)
       ut plugin source list        the same
       ut plugin source add SOURCE [--yes]  a GitHub repository (OWNER/REPO) or the address of a plugins.json
       ut plugin source remove SOURCE  take a source away
       ut plugin serve              the plugins' views for keepane's web page: JSON-RPC on the
                                    standard input and output, until the input ends
       ut plugin schema             the JSON Schema of the plugin protocol and of serve's messages

--yes does not ask (and is needed when not on a terminal).

A plugin is a program of its own that UnifyTerm starts and speaks the plugin
protocol with: it gives a view (chats, a calendar, ...) and UnifyTerm draws
it. The settings' [plugins.NAME] say which program, and what it is given.";

const USAGE_ERROR: i32 = 2;
const TROUBLE: i32 = 1;

/// Starts `command` as plugin `name`, greets it with what `plugin` gives it (its settings, its
/// proxy, the language `locale`), and ends it; `host` answers what it asks meanwhile (its secrets).
fn look(name: &str, command: &[String], plugin: &Plugin, data: &Path, locale: &str, host: Host) -> Result<Looked> {
    let folder = folder(data, name);
    std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
    let params = InitializeParams {
        started_for: StartedFor::Check,
        ..InitializeParams::from_host(env!("CARGO_PKG_VERSION"), folder, plugin.settings_json(), &plugin.proxy, locale)
    };
    unifyterm_plugin::client::look(command, &params, host)
}

/// The keys that open the plugin `name`'s views with these settings: its own or the settings', and
/// those not given, with who has them (the window's keys, the settings'; another plugin's own keys
/// are known only once it has said hello, in the window).
fn keys_in_use(config: &Config, name: &str, manifest: &Manifest) -> String {
    let shared = config.view_keys(&|plugin| (plugin == name).then(|| manifest.views.clone()));
    let mine: Vec<_> = shared.iter().filter(|one| one.plugin == name).collect();
    if mine.is_empty() {
        return String::new();
    }
    let mut text = String::from("\nkeys (with your settings)\n");
    let (views, keys) = (
        width_of(ID_LEAST, mine.iter().map(|one| one.view.as_str())),
        width_of(KEY_LEAST, mine.iter().map(|one| one.key.as_str())),
    );
    for one in mine {
        let whose = match one.from {
            unifyterm_config::KeyFrom::Plugin => "the plugin's",
            unifyterm_config::KeyFrom::Settings => "your settings'",
        };
        let state = match &one.taken_by {
            None => format!("opens it ({whose})"),
            Some(owner) => format!("not given: {owner} has it"),
        };
        let _ = writeln!(text, "  {} {} {state}", padded(&one.view, views), padded(&one.key, keys));
    }
    text
}

/// The least width of the first column of `ut plugin check`'s lines (a view's, an action's id).
const ID_LEAST: usize = 12;
/// The least width of a view's kind, after its id.
const KIND_LEAST: usize = 6;
/// The least width of a view's key in the keys in use.
const KEY_LEAST: usize = 14;
/// The least width of a tool's name for agents.
const TOOL_LEAST: usize = 24;

/// The width of a column of `names` on a terminal: the widest of them, never under `least`, so a
/// long name never runs into what follows it and short ones line up as they always did.
fn width_of<'a>(least: usize, names: impl Iterator<Item = &'a str>) -> usize {
    names.map(UnicodeWidthStr::width).fold(least, usize::max)
}

/// `name` and the spaces after it that make it `width` wide on a terminal: a character as wide as
/// two (Chinese, say) counted so, which `format!`'s width does not.
fn padded(name: &str, width: usize) -> String {
    format!("{name}{}", " ".repeat(width.saturating_sub(name.width())))
}

/// A view's kind, as the manifest writes it.
const fn kind_name(kind: ViewKind) -> &'static str {
    match kind {
        ViewKind::Inbox => "inbox",
        ViewKind::Agenda => "agenda",
        ViewKind::Table => "table",
        ViewKind::Log => "log",
        ViewKind::Chart => "chart",
        ViewKind::Timeline => "timeline",
        ViewKind::Sources => "sources",
        ViewKind::Unknown => "?",
    }
}

/// A component's type, as the manifest writes it.
fn component_name(component: &Component) -> String {
    let name = match component {
        Component::Log { volume: true } => "log (with its volume)",
        Component::Log { .. } => "log",
        Component::Timeline { states: Some(rule) } => return format!("timeline (states: {rule})"),
        Component::Timeline { states: None } => "timeline",
        Component::List => "list",
        Component::Detail => "detail",
        Component::Composer => "composer",
        Component::Table { tree: Tree::Flat } => "table (a tree, opened flat)",
        Component::Table { tree: Tree::Shown | Tree::Unknown } => "table (a tree)",
        Component::Table { .. } => "table",
        Component::Stats { follows: Follows::Row } => "stats (of the row at the cursor)",
        Component::Stats { .. } => "stats",
        Component::Sources { .. } => "sources",
        Component::Chart { follows: Follows::Row } => "chart (of the row at the cursor)",
        Component::Chart { .. } => "chart",
        Component::Calendar => "calendar",
        Component::Unknown => "?",
    };
    name.to_owned()
}

/// What a view says past its line, set in by `ids` (the width of the views' ids): a chart's kind,
/// axes, stacking and ranges; a table's columns.
fn view_more(view: &unifyterm_plugin::manifest::View, ids: usize) -> String {
    let mut text = String::new();
    if !view.components.is_empty() {
        let names: Vec<String> = view.components.iter().map(component_name).collect();
        let _ = writeln!(text, "  {:<ids$} components: {}", "", names.join(", "));
    }
    if let Some((fields, editable)) = view.sources() {
        let fields: Vec<String> = fields
            .iter()
            .map(|field| {
                let secret = if field.kind == FieldKind::Secret { " (secret)" } else { "" };
                let changed = if editable.contains(&field.id) { " (may be changed)" } else { "" };
                format!("{}{secret}{changed}", field.id)
            })
            .collect();
        let _ = writeln!(text, "  {:<ids$} fields: {}", "", fields.join(", "));
    }
    let drawn = view.kind == ViewKind::Chart || view.chart_below().is_some();
    if let (true, Some(chart)) = (drawn, &view.chart) {
        let ranges =
            if chart.ranges.is_empty() { String::new() } else { format!("  ranges: {}", chart.ranges.join(", ")) };
        let stacked = if chart.stacked { "  stacked" } else { "" };
        let rule = chart.y.rule.as_deref().map_or_default(|rule| format!("  rule: {rule}"));
        let _ = writeln!(
            text,
            "  {:<ids$} {:?} of {:?} by {:?}{stacked}{ranges}{rule}",
            "", chart.kind, chart.y.kind, chart.x.kind
        );
    }
    if view.kind == ViewKind::Table {
        let columns: Vec<String> = view
            .columns
            .iter()
            .map(|column| {
                let trend = if column.kind == ColumnKind::Trend { " (trend)" } else { "" };
                let rule = column.rule.as_deref().map_or_default(|rule| format!(" (rule: {rule})"));
                format!("{}{trend}{rule}", column.title)
            })
            .collect();
        let details = if view.details { "  details" } else { "" };
        let refresh = view.refresh.map_or_default(|every| format!("  read each {every} s"));
        let _ = writeln!(text, "  {:<ids$} columns: {}{details}{refresh}", "", columns.join(", "));
    }
    text
}

/// The tools agents get through `ut mcp`, as `ut plugin check` prints them: those UnifyTerm makes
/// from the views, then the plugin's own, each with whether agents are given it.
fn tools_lines(name: &str, m: &Manifest) -> String {
    let mut text = String::from("\ntools for agents (ut mcp)\n");
    let made = unifyterm_plugin::made::list(name, m);
    let own: Vec<String> = m.tools.iter().map(|tool| format!("{name}_{}", tool.name)).collect();
    let shown_names =
        made.iter().map(|made| made["name"].as_str().unwrap_or_default()).chain(own.iter().map(String::as_str));
    let tools = width_of(TOOL_LEAST, shown_names);
    for made in &made {
        let shown = padded(made["name"].as_str().unwrap_or_default(), tools);
        let _ = writeln!(text, "  {shown} made by UnifyTerm from the views");
    }
    let given: Vec<_> = m.agents_tools(Agents::Draft).collect();
    for tool in &m.tools {
        let shown = padded(&format!("{name}_{}", tool.name), tools);
        if given.iter().any(|kept| kept.name == tool.name) {
            let kind = if tool.read_only { "read only" } else { "draft" };
            let _ = writeln!(text, "  {shown} {}  {kind}", tool.title);
        } else if tool.sends {
            let _ = writeln!(text, "  {shown} {}  sends: given to agents only with agents = \"send\"", tool.title);
        } else {
            let _ = writeln!(text, "  {shown} not given to agents: it neither only reads nor only drafts");
        }
    }
    if m.tools.is_empty() && made.is_empty() {
        text.push_str("  (none)\n");
    }
    text
}

/// The manifest's rules on one line, each with how many steps and states it has; none, nothing.
fn rules_line(rules: &std::collections::BTreeMap<String, unifyterm_plugin::manifest::Rule>) -> String {
    if rules.is_empty() {
        return String::new();
    }
    let counted = |count: usize, one: &str| match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    };
    let each: Vec<String> = rules
        .iter()
        .map(|(name, rule)| {
            let mut parts = Vec::new();
            if !rule.steps.is_empty() {
                parts.push(counted(rule.steps.len(), "step"));
            }
            if !rule.states.is_empty() {
                parts.push(counted(rule.states.len(), "state"));
            }
            if parts.is_empty() { name.clone() } else { format!("{name} ({})", parts.join(", ")) }
        })
        .collect();
    format!("\nrules    {}\n", each.join(", "))
}

/// What `ut plugin check` says of `host.nerdFont` (0.36): the window tells it, this does not look.
const FONT_SAID: &str = "font     host.nerdFont: told by the window, from its font's glyphs (not by ut)\n";

/// What a look says, as `ut plugin check` prints it.
pub(crate) fn describe(name: &str, looked: &Looked) -> String {
    let m = &looked.manifest;
    let mut text = format!(
        "plugin   {name}: {} {} \"{}\"  protocol {}  icon {}{}\nhello    {} ms\n{FONT_SAID}",
        m.name,
        m.version,
        m.title,
        m.protocol,
        m.icon,
        m.accent.map_or_default(|accent| format!(
            "  accent {}",
            serde_json::to_value(accent).unwrap_or_default().as_str().unwrap_or("?")
        )),
        looked.millis
    );
    text.push_str("\nviews\n");
    if m.views.is_empty() {
        text.push_str("  (none)\n");
    }
    let ids = width_of(ID_LEAST, m.views.iter().map(|view| view.id.as_str()));
    let kinds = width_of(KIND_LEAST, m.views.iter().map(|view| kind_name(view.kind)));
    for view in &m.views {
        let filters =
            if view.filters.is_empty() { String::new() } else { format!("  filters: {}", view.filters.join(", ")) };
        let kind = kind_name(view.kind);

        let side = if view.place == Place::Side { "  also at the side" } else { "" };
        let side = if view.listed() { side } else { "  opened from a row" };
        let keys = if view.keys.is_empty() { String::new() } else { format!("  keys: {}", view.keys.join(", ")) };
        let read = if view.agents == ViewAgents::Read { "  agents may read" } else { "" };
        let propose = if view.proposals() { "  agents may propose" } else { "" };
        let _ = writeln!(
            text,
            "  {} {kind:<kinds$} \"{}\"{filters}{side}{keys}{read}{propose}",
            padded(&view.id, ids),
            view.title
        );
        text.push_str(&view_more(view, ids));
    }
    text.push_str(&rules_line(&m.rules));
    text.push_str("\nactions\n");
    if m.actions.is_empty() {
        text.push_str("  (none)\n");
    }
    let actions = width_of(ID_LEAST, m.actions.iter().map(|action| action.id.as_str()));
    // An action's keys, as `- h`; none: `-`.
    let keys_of = |action: &unifyterm_plugin::manifest::Action| {
        let keys: Vec<&str> = action.every_key().collect();
        if keys.is_empty() { "-".to_owned() } else { keys.join(" ") }
    };
    let keys_width = m.actions.iter().map(|action| keys_of(action).chars().count()).max().unwrap_or(1);
    for action in &m.actions {
        let on = match action.on {
            Scope::View => "view",
            Scope::Item => "item",
            Scope::Thread => "thread",
            Scope::Message => "message",
        };
        let key = padded(&keys_of(action), keys_width);
        let asks = action.confirm.as_ref().map_or_default(|ask| format!("  asks \"{ask}\""));
        let sends = if action.sends { "  sends" } else { "" };
        let many = if action.many { "  on every row marked" } else { "" };
        let input = match &action.input {
            Some(Input::Compose) => "  input: compose".to_owned(),
            Some(Input::Form(form)) => format!("  input: a form of {} fields", form.fields.len()),
            Some(Input::Unknown(_)) | None => String::new(),
        };
        let _ = writeln!(text, "  {} {key}  on {on}{sends}{many}{asks}{input}", padded(&action.id, actions));
    }
    // A warning, not a refusal: the action still runs in the views where its key is free.
    let clashes = unifyterm_plugin::keys::taken_in(m);
    if !clashes.is_empty() {
        text.push_str("\nkeys UnifyTerm takes first (the action does not run there)\n");
        for clash in &clashes {
            let _ = writeln!(text, "  {clash}");
        }
    }
    text.push_str(&tools_lines(name, m));
    if !looked.left_out.is_empty() {
        text.push_str("\nleft out\n");
        for line in &looked.left_out {
            let _ = writeln!(text, "  {line}");
        }
    }
    if !looked.said.is_empty() {
        text.push_str("\nit said\n");
        for line in &looked.said {
            let _ = writeln!(text, "  {line}");
        }
    }
    text
}

/// Whether the person is asked before a change, or said yes already (`--yes`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Consent {
    Ask,
    Given,
}

impl Consent {
    /// `--yes` at the front of `words`, and the words after it.
    fn read(words: &[String]) -> (Self, &[String]) {
        match words.split_first() {
            Some((yes, rest)) if yes == "--yes" => (Self::Given, rest),
            _ => (Self::Ask, words),
        }
    }

    /// Whether to go on: yes when given, else the person's answer to `question`. With no one to
    /// ask (`input` is `None` when not on a terminal), it is refused, saying how to `doing` anyway.
    fn sure(self, question: &str, doing: &str, input: Option<&mut dyn BufRead>, out: &mut dyn Write) -> Result<bool> {
        if self == Self::Given {
            return Ok(true);
        }
        let Some(input) = input else { bail!("not on a terminal: add --yes to {doing}") };
        write!(out, "{question} [y/N] ")?;
        out.flush()?;
        let mut answer = String::new();
        input.read_line(&mut answer)?;
        Ok(crate::said_yes(&answer))
    }
}

/// A plugin to put in the settings: its name, its program, and whether the person is asked first.
#[derive(Clone, Copy)]
struct Adding<'a> {
    name: &'a str,
    command: &'a [String],
    consent: Consent,
}

/// Checks a plugin, shows what it offers, and puts it in the settings once the person says yes.
fn add(
    adding: Adding<'_>,
    settings: &Path,
    data: &Path,
    look: &Look,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<i32> {
    let Adding { name, command, consent } = adding;
    if consent == Consent::Ask && input.is_none() {
        // Refused in any case: the plugin is not started for nothing.
        bail!("not on a terminal: add --yes to add {name}");
    }
    // Only what starts, says hello and keeps the rules is put in the settings. One put in again
    // is given the settings it has.
    let config = Config::load(settings)?;
    let given = config.plugins.get(name).cloned().unwrap_or_default();
    let looked = look(name, command, &given, data, &config.language.shown.tag(), host_of(name, &config, data))?;
    write!(out, "{}", describe(name, &looked))?;
    // What it offers is seen before it is let in: it may ask to run with the window and give
    // agents tools.
    let question = format!("\nput it in the settings as [plugins.{name}]?");
    if !consent.sure(&question, &format!("add {name}"), input, out)? {
        writeln!(out, "not put in the settings")?;
        return Ok(TROUBLE);
    }
    let mut file = File::open(settings)?;
    file.set_plugin(name, command)?;
    file.save()?;
    writeln!(out, "\nput in the settings as [plugins.{name}]")?;
    Ok(0)
}

/// The program after `--`, or the reason there is none, with `form`: how the command is written.
fn after_dashes(words: &[String], form: &str) -> Result<Vec<String>> {
    match words.split_first() {
        Some((dashes, command)) if dashes == "--" && !command.is_empty() => Ok(command.to_vec()),
        _ => bail!("the program comes after --: {form}"),
    }
}

/// Starts and greets a plugin: its name here, its program, its settings, the data directory, the
/// language it is told, what answers its asks.
type Look = dyn Fn(&str, &[String], &Plugin, &Path, &str, Host) -> Result<Looked>;

/// What answers the asks of the plugin `name` of the settings `config`: its secrets are the data
/// directory's, under its name.
fn host_of(name: &str, config: &Config, data: &Path) -> Host {
    let secrets = Keeper::at(data.join(unifyterm_secrets::FILE), &config.secrets.key_command);
    Host::new(name, Some(secrets))
}

/// The plugins of the settings `settings`, as `ut plugin serve` starts them for keepane's web page:
/// each greeted as the window greets it (its folder in `data`, its settings and proxy, the
/// language, the settings told to every plugin), its secrets the data directory's. The font is
/// not told: the web page draws with its own.
fn served(settings: &Path, data: &Path) -> Result<Vec<unifyterm_plugin::serve::Served>> {
    let config = Config::load(settings)?;
    Ok(config
        .plugins
        .iter()
        .map(|(name, plugin)| {
            let mut params = InitializeParams::from_host(
                env!("CARGO_PKG_VERSION"),
                folder(data, name),
                plugin.settings_json(),
                &plugin.proxy,
                &config.language.shown.tag(),
            );
            params.host.settings = config.to_plugins();
            params.started_for = StartedFor::Web;
            unifyterm_plugin::serve::Served {
                name: name.clone(),
                command: plugin.command.clone(),
                params,
                host: host_of(name, &config, data),
            }
        })
        .collect())
}

/// Runs `ut plugin` with the settings file `settings` and the data directory `data`; `look` starts
/// and greets a plugin (the tests give their own).
pub(crate) fn run(
    args: &[String],
    settings: &Path,
    data: &Path,
    look: &Look,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<i32> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] | ["list"] => {
            let config = Config::load(settings)?;
            if config.plugins.is_empty() {
                writeln!(out, "no plugin in the settings yet: 'ut plugin add NAME -- PROGRAM' adds one")?;
            }
            for (name, plugin) in &config.plugins {
                let background = if plugin.background { "  starts with the window" } else { "" };
                let keys =
                    if plugin.keys.is_empty() { String::new() } else { format!("  keys {}", plugin.keys.join(", ")) };
                writeln!(out, "{name}: {}{background}{keys}", plugin.command.join(" "))?;
            }
            Ok(0)
        }
        ["check", "--", ..] => {
            let command = after_dashes(&args[1..], "ut plugin check -- PROGRAM [ARGUMENT...]")?;
            // A program not in the settings has no folder of its own: a passing one, gone after.
            let scratch = std::env::temp_dir().join(format!("unifyterm-plugin-check-{}", std::process::id()));
            // Nor secrets: it keeps none. The language is the settings' when they can be read.
            let locale = Config::load(settings).map_or_default(|config| config.language.shown).tag();
            let looked = look("check", &command, &Plugin::default(), &scratch, &locale, Host::new("check", None));
            let _ = std::fs::remove_dir_all(&scratch);
            let looked = looked?;
            write!(out, "{}", describe(&looked.manifest.name, &looked))?;
            Ok(0)
        }
        ["check", name] => {
            let config = Config::load(settings)?;
            let Some(plugin) = config.plugins.get(*name) else {
                bail!("no plugin {name} in the settings: 'ut plugin' lists them");
            };
            let looked =
                look(name, &plugin.command, plugin, data, &config.language.shown.tag(), host_of(name, &config, data))?;
            write!(out, "{}", describe(name, &looked))?;
            write!(out, "{}", keys_in_use(&config, name, &looked.manifest))?;
            Ok(0)
        }
        ["add", name, ..] => {
            let (consent, rest) = Consent::read(&args[2..]);
            let command = after_dashes(rest, "ut plugin add NAME [--yes] -- PROGRAM [ARGUMENT...]")?;
            if !unifyterm_plugin::manifest::is_name(name) {
                bail!("\"{name}\": {}", unifyterm_config::PLUGIN_NAME_RULE);
            }
            // A plugin not let in leaves nothing: its folder goes, unless it was there before.
            let made = !folder(data, name).exists();
            let outcome = add(Adding { name, command: &command, consent }, settings, data, look, input, out);
            if made && !matches!(outcome, Ok(0)) {
                let _ = std::fs::remove_dir_all(folder(data, name));
            }
            outcome
        }
        ["remove", name, rest @ ..] if rest.is_empty() || rest == ["--yes"] => {
            let consent = if rest.is_empty() { Consent::Ask } else { Consent::Given };
            remove(name, consent, settings, data, input, out)
        }
        ["source", rest @ ..] => sources_command(rest, data, input, out),
        ["search", words @ ..] => search(words, settings, data, out),
        ["install", name, rest @ ..] if rest.is_empty() || rest == ["--yes"] => {
            let consent = if rest.is_empty() { Consent::Ask } else { Consent::Given };
            install(name, consent, settings, data, look, input, out)
        }
        ["update", rest @ ..] => {
            let (consent, names) = match rest.split_last() {
                Some((last, before)) if *last == "--yes" => (Consent::Given, before),
                _ => (Consent::Ask, rest),
            };
            update(names, consent, settings, data, look, input, out)
        }
        ["--help" | "-h"] => {
            writeln!(out, "{USAGE}")?;
            Ok(0)
        }
        _ => {
            let _ = writeln!(io::stderr(), "{USAGE}");
            Ok(USAGE_ERROR)
        }
    }
}

/// `ut plugin remove NAME`: its settings, its folder, its program from a source and its secrets go,
/// once the person says yes.
fn remove(
    name: &str,
    consent: Consent,
    settings: &Path,
    data: &Path,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<i32> {
    // Only a name in the settings is taken, so its folder is one of a name that keeps the
    // rules: nothing outside `plugins/` can be named.
    let config = Config::load(settings)?;
    if !config.plugins.contains_key(name) {
        bail!("there is no plugin {name} in the settings: 'ut plugin' lists them");
    }
    let own = folder(data, name);
    let question =
        format!("take {name} out of UnifyTerm: its settings, its secrets and what it keeps in {}?", own.display());
    if !consent.sure(&question, &format!("remove {name}"), input, out)? {
        writeln!(out, "not removed")?;
        return Ok(TROUBLE);
    }
    let mut file = File::open(settings)?;
    file.remove_plugin(name)?;
    file.save()?;
    if own.exists() {
        std::fs::remove_dir_all(&own).with_context(|| own.display().to_string())?;
    }
    // Its program, when it was installed from a source.
    let programs = data.join(source::PROGRAMS).join(name);
    if programs.exists() {
        std::fs::remove_dir_all(&programs).with_context(|| programs.display().to_string())?;
    }
    let secrets = data.join(unifyterm_secrets::FILE);
    if secrets.exists()
        && let Err(error) = Keeper::at(secrets, &config.secrets.key_command)
            .open()
            .and_then(|secrets| secrets.forget_owner(&unifyterm_plugin::host::owner(name)))
    {
        writeln!(out, "its secrets stay: {error:#}")?;
    }
    writeln!(out, "removed the plugin {name}")?;
    Ok(0)
}

/// `ut plugin source ...`: the sources, one added (asked first, saying what it lets in), one taken away.
fn sources_command(words: &[&str], data: &Path, input: Option<&mut dyn BufRead>, out: &mut dyn Write) -> Result<i32> {
    match words {
        [] | ["list"] => {
            for kept in source::sources(data)? {
                let mark = if kept == source::DEFAULT { "  (the default)" } else { "" };
                writeln!(out, "{kept}{mark}")?;
            }
            Ok(0)
        }
        ["add", given, rest @ ..] if rest.is_empty() || rest == ["--yes"] => {
            let consent = if rest.is_empty() { Consent::Ask } else { Consent::Given };
            let given = source::normal(given);
            let mut kept = source::sources(data)?;
            if kept.contains(&given) {
                writeln!(out, "{given} is a source already")?;
                return Ok(0);
            }
            // What a source offers runs with the person's rights: said before it is added.
            // Read only to see that it is a list: the language does not matter.
            source::catalog(&given, "en")?;
            if given != source::DEFAULT {
                let question = format!(
                    "{given}: the plugins it offers are programs that run with your rights. Add it as a source?"
                );
                if !consent.sure(&question, "add the source", input, out)? {
                    writeln!(out, "not added")?;
                    return Ok(TROUBLE);
                }
            }
            kept.push(given.clone());
            source::keep_sources(data, &kept)?;
            writeln!(out, "added the source {given}")?;
            Ok(0)
        }
        ["remove", given] => {
            let given = source::normal(given);
            let mut kept = source::sources(data)?;
            if !kept.contains(&given) {
                bail!("{given} is not a source: 'ut plugin source' lists them");
            }
            kept.retain(|one| *one != given);
            source::keep_sources(data, &kept)?;
            writeln!(out, "took away the source {given}")?;
            Ok(0)
        }
        _ => {
            let _ = writeln!(io::stderr(), "{USAGE}");
            Ok(USAGE_ERROR)
        }
    }
}
/// `ut plugin search`: what each source offers, those with all of `words` in their name, title or
/// description; whether this system has a build, and which version is installed. A source that
/// cannot be read is said, and the exit code is not 0.
fn search(words: &[&str], settings: &Path, data: &Path, out: &mut dyn Write) -> Result<i32> {
    let config = Config::load(settings)?;
    let here = source::platform();
    let kept_sources = source::sources(data)?;
    if kept_sources.is_empty() {
        writeln!(out, "there are no sources: 'ut plugin source add {}' puts the default back", source::DEFAULT)?;
        return Ok(TROUBLE);
    }
    let mut found = 0;
    let mut unread = 0;
    for kept in kept_sources {
        let catalog = match source::catalog(&kept, &config.language.shown.tag()) {
            Ok(catalog) => catalog,
            Err(error) => {
                unread += 1;
                writeln!(out, "{kept}: {error:#}")?;
                continue;
            }
        };
        for offered in catalog.plugins {
            let text = format!("{} {} {}", offered.name, offered.title, offered.description).to_lowercase();
            if !words.iter().all(|word| text.contains(&word.to_lowercase())) {
                continue;
            }
            found += 1;
            let built =
                if offered.builds.contains_key(&here) { String::new() } else { format!("  (no build for {here})") };
            let installed = match (config.plugins.contains_key(&offered.name), source::installed(data, &offered.name)) {
                (true, Some(kept)) if source::later(&offered.version, &kept.version) => {
                    format!("  installed {}: ut plugin update {}", kept.version, offered.name)
                }
                (true, _) => "  installed".to_owned(),
                (false, _) => String::new(),
            };
            writeln!(out, "{} {}  {}{built}{installed}", offered.name, offered.version, offered.title)?;
            if !offered.description.is_empty() {
                writeln!(out, "    {}", offered.description)?;
            }
            if !offered.needs.is_empty() {
                writeln!(out, "    needs: {}", offered.needs.join(", "))?;
            }
            writeln!(out, "    from {kept}")?;
        }
    }
    if found == 0 {
        writeln!(out, "nothing found")?;
    }
    // A source not read is said in the exit code too: "nothing found" there is not known.
    Ok(if unread == 0 { 0 } else { TROUBLE })
}

/// `ut plugin install NAME`: its program for this system downloaded and checked, then added as any
/// plugin is (greeted, what it offers shown, the person asked). Refused, nothing is left of it.
fn install(
    name: &str,
    consent: Consent,
    settings: &Path,
    data: &Path,
    look: &Look,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<i32> {
    let config = Config::load(settings)?;
    if config.plugins.contains_key(name) {
        bail!("{name} is in the settings already: 'ut plugin update {name}' takes a later version");
    }
    let (from, offered) = source::find(data, name, &config.language.shown.tag())?;
    writeln!(out, "{} {}  {}\n    from {from}", offered.name, offered.version, offered.title)?;
    if !offered.needs.is_empty() {
        writeln!(out, "    needs on your PATH: {}", offered.needs.join(", "))?;
    }
    let program = source::download(data, &offered)?;
    let command = vec![program.display().to_string()];
    let added = add(Adding { name, command: &command, consent }, settings, data, look, input, out);
    if !matches!(added, Ok(0)) {
        let _ = std::fs::remove_dir_all(data.join(source::PROGRAMS).join(name));
        return added;
    }
    source::record(data, name, &source::Installed { source: from, version: offered.version, program })?;
    added
}

/// One plugin of `ut plugin update`. The new version is written down only once it is in the
/// settings; refused, or anything going wrong after the download, it is taken away again and the
/// version in use stays as it was.
#[expect(clippy::too_many_arguments, reason = "the command's own context, passed down once")]
fn update_one(
    name: &str,
    consent: Consent,
    settings: &Path,
    data: &Path,
    config: &Config,
    look: &Look,
    input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<()> {
    let Some(plugin) = config.plugins.get(name) else { bail!("there is no plugin {name} in the settings") };
    let Some(kept) = source::installed(data, name) else {
        writeln!(out, "{name}: not installed from a source (its program is {})", plugin.command.join(" "))?;
        return Ok(());
    };
    let catalog = source::catalog(&kept.source, &config.language.shown.tag())?;
    let Some(offered) = catalog.plugins.into_iter().find(|offered| offered.name == name) else {
        writeln!(out, "{name}: {} no longer offers it", kept.source)?;
        return Ok(());
    };
    if !source::later(&offered.version, &kept.version) {
        writeln!(out, "{name} {}: the latest", kept.version)?;
        return Ok(());
    }
    let program = source::download(data, &offered)?;
    let take = || -> Result<bool> {
        let command = [program.display().to_string()];
        let looked = look(name, &command, plugin, data, &config.language.shown.tag(), host_of(name, config, data))?;
        write!(out, "{}", describe(name, &looked))?;
        let question = format!("\nupdate {name} from {} to {}?", kept.version, offered.version);
        if !consent.sure(&question, &format!("update {name}"), input, out)? {
            return Ok(false);
        }
        let mut file = File::open(settings)?;
        file.set_plugin(name, &command)?;
        file.save()?;
        Ok(true)
    };
    let taken = take();
    if !matches!(taken, Ok(true)) {
        // The version in use stays; the one downloaded goes, unless it is the same folder.
        if let Some(folder) = program.parent()
            && !kept.program.starts_with(folder)
        {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
    if !taken? {
        writeln!(out, "{name} stays at {}", kept.version)?;
        return Ok(());
    }
    source::record(
        data,
        name,
        &source::Installed { source: kept.source.clone(), version: offered.version.clone(), program: program.clone() },
    )?;
    source::forget_other_versions(data, name, &program);
    writeln!(out, "{name}: {} -> {}", kept.version, offered.version)?;
    Ok(())
}

/// `ut plugin update [NAME...]`: each plugin installed from a source (those named, or all) that its
/// source has a later version of: downloaded, greeted, shown, and put in place once the person says
/// yes; the version before is taken away.
fn update(
    names: &[&str],
    consent: Consent,
    settings: &Path,
    data: &Path,
    look: &Look,
    mut input: Option<&mut dyn BufRead>,
    out: &mut dyn Write,
) -> Result<i32> {
    let config = Config::load(settings)?;
    let mut wanted: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    if wanted.is_empty() {
        wanted = config.plugins.keys().filter(|name| source::installed(data, name).is_some()).cloned().collect();
    }
    if wanted.is_empty() {
        writeln!(out, "no plugin here was installed from a source")?;
        return Ok(0);
    }
    for name in wanted {
        let reborrow: Option<&mut dyn BufRead> = match &mut input {
            Some(given) => Some(&mut **given),
            None => None,
        };
        update_one(&name, consent, settings, data, &config, look, reborrow, out)?;
    }
    Ok(0)
}

pub(crate) fn main(args: &[OsString]) -> i32 {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let paths =
        crate::setting::file_path(None).and_then(|settings| Ok((settings, unifyterm_history::data_directory()?)));
    // Needs no settings: the types' own.
    if args == ["schema"] {
        let _ = io::stdout().write_all(unifyterm_plugin::schema::schema(env!("CARGO_PKG_VERSION")).as_bytes());
        return 0;
    }
    // Spoken with on the standard input and output, which are not a person's.
    if args == ["serve"] {
        return match paths.and_then(|(settings, data)| served(&settings, &data)) {
            Ok(plugins) => {
                let log = Box::new(io::stderr());
                unifyterm_plugin::serve::serve(
                    plugins,
                    env!("CARGO_PKG_VERSION"),
                    io::stdin().lock(),
                    Box::new(io::stdout()),
                    log,
                );
                0
            }
            Err(error) => {
                let _ = writeln!(io::stderr(), "ut plugin serve: {error:#}");
                TROUBLE
            }
        };
    }
    let outcome = paths.and_then(|(settings, data): (PathBuf, PathBuf)| {
        let mut stdin = io::stdin().lock();
        // A question is asked only of a person: piped words are no answer.
        let input: Option<&mut dyn BufRead> = if io::stdin().is_terminal() { Some(&mut stdin) } else { None };
        run(&args, &settings, &data, &look, input, &mut io::stdout().lock())
    });
    match outcome {
        Ok(code) => code,
        Err(error) if error.downcast_ref::<io::Error>().is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) => 0,
        Err(error) => {
            let _ = writeln!(io::stderr(), "ut plugin: {error:#}");
            TROUBLE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Manifest {
        serde_json::from_value(serde_json::json!({
            "protocol": 1, "name": "fake", "title": "Fake chats", "version": "0.1.0", "icon": "F", "accent": "cyan",
            "views": [{"id": "chats", "kind": "inbox", "title": "Chats", "filters": ["All", "Unread"]}],
            "actions": [{"id": "reply", "title": "Reply", "key": "r", "on": "thread", "sends": true, "confirm": "Send?", "input": "compose"}],
            "tools": [{"name": "chats", "title": "Recent chats", "readOnly": true}, {"name": "send", "title": "Send"}]
        }))
        .expect("a manifest")
    }

    fn source_with(folder: &Path, name: &str, version: &str, program: &[u8]) -> String {
        source::write_test_source(folder, name, version, program).expect("a source")
    }

    fn pretend(name: &str, command: &[String], _: &Plugin, data: &Path, _: &str, _: Host) -> Result<Looked> {
        // As a plugin does: something of its own in its folder, from its hello on.
        let own = folder(data, name);
        std::fs::create_dir_all(&own)?;
        std::fs::write(own.join("cache"), "kept by the plugin")?;
        if command[0] == "broken" || std::fs::read(&command[0]).is_ok_and(|program| program == b"broken") {
            bail!("{name}: broken did not say hello");
        }
        let mut manifest = manifest();
        // A plugin that gives its view a key.
        if command[0] == "keyed" {
            manifest.views = serde_json::from_value(serde_json::json!([
                {"id": "chats", "kind": "inbox", "title": "Chats", "keys": ["ctrl-alt-f"]}
            ]))?;
        }
        Ok(Looked {
            manifest,
            left_out: vec!["action \"x\": it sends".into()],
            said: vec!["started".into()],
            millis: 3,
        })
    }

    fn ran(args: &[&str], settings: &Path, data: &Path) -> (Result<i32>, String) {
        answering("", args, settings, data)
    }

    /// As on a terminal, the person answering `answer`.
    fn answering(answer: &str, args: &[&str], settings: &Path, data: &Path) -> (Result<i32>, String) {
        let mut input = answer.as_bytes();
        running(Some(&mut input), args, settings, data)
    }

    fn running(input: Option<&mut dyn BufRead>, args: &[&str], settings: &Path, data: &Path) -> (Result<i32>, String) {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        let mut out = Vec::new();
        let code = run(&args, settings, data, &pretend, input, &mut out);
        (code, String::from_utf8(out).expect("text"))
    }

    #[test]
    fn a_plugin_is_installed_from_a_source_updated_and_removed_with_its_program() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        std::fs::write(&settings, "").expect("a settings file");
        let data = folder.path().join("data");
        let offering = folder.path().join("source");
        std::fs::create_dir_all(&offering).expect("a folder");
        let list = source_with(&offering, "pretend", "0.1.0", b"program one");

        // A source other than the default is asked for, saying what it lets in.
        let (code, out) = answering("n\n", &["source", "add", &list], &settings, &data);
        assert_eq!(code.expect("asked"), TROUBLE);
        assert!(out.contains("programs that run with your rights") && out.ends_with("not added\n"), "{out}");
        let (code, _) = answering("y\n", &["source", "add", &list], &settings, &data);
        assert_eq!(code.expect("added"), 0);
        let (_, out) = ran(&["source"], &settings, &data);
        assert_eq!(out, format!("{}  (the default)\n{list}\n", source::DEFAULT), "the default, then the one added");
        let (code, out) = ran(&["source", "add", &list, "--yes"], &settings, &data);
        assert_eq!((code.expect("once"), out.contains("a source already")), (0, true));
        // From here on, the local source alone: no test reaches GitHub.
        source::keep_sources(&data, std::slice::from_ref(&list)).expect("kept");

        let (_, out) = ran(&["search", "pretend"], &settings, &data);
        assert!(out.starts_with("pretend 0.1.0  Pretend") && out.contains("needs: lark-cli"), "{out}");
        assert_eq!(ran(&["search", "nothing-like-it"], &settings, &data).1, "nothing found\n");

        let (code, out) = answering("n\n", &["install", "pretend"], &settings, &data);
        assert_eq!(code.expect("asked"), TROUBLE, "{out}");
        assert!(!data.join(source::PROGRAMS).join("pretend").exists(), "refused: nothing of it is left");
        assert!(!Config::load(&settings).expect("settings").plugins.contains_key("pretend"));
        let (code, out) = answering("y\n", &["install", "pretend"], &settings, &data);
        assert_eq!(code.expect("installed"), 0, "{out}");
        assert!(
            out.contains("needs on your PATH: lark-cli") && out.contains("put in the settings as [plugins.pretend]"),
            "{out}"
        );
        let program = |config: &Config| PathBuf::from(&config.plugins["pretend"].command[0]);
        let first = program(&Config::load(&settings).expect("settings"));
        assert_eq!(std::fs::read(&first).expect("kept"), b"program one");
        assert!(
            format!("{:#}", ran(&["install", "pretend"], &settings, &data).0.expect_err("twice")).contains("already")
        );
        assert!(ran(&["search", "pretend"], &settings, &data).1.contains("  installed"));
        assert!(ran(&["update"], &settings, &data).1.contains("pretend 0.1.0: the latest"));

        source_with(&offering, "pretend", "0.2.0", b"program two");
        assert!(ran(&["search"], &settings, &data).1.contains("installed 0.1.0: ut plugin update pretend"));
        let (_, out) = answering("n\n", &["update", "pretend"], &settings, &data);
        assert!(out.ends_with("pretend stays at 0.1.0\n"), "{out}");
        assert_eq!(program(&Config::load(&settings).expect("settings")), first, "not taken");
        assert_eq!(source::installed(&data, "pretend").map(|kept| kept.version), Some("0.1.0".into()));
        let (_, out) = answering("y\n", &["update", "pretend"], &settings, &data);
        assert!(out.ends_with("pretend: 0.1.0 -> 0.2.0\n"), "{out}");
        let second = program(&Config::load(&settings).expect("settings"));
        assert_eq!(std::fs::read(&second).expect("kept"), b"program two");
        assert!(!first.exists(), "the version before goes");
        assert_eq!(source::installed(&data, "pretend").map(|kept| kept.version), Some("0.2.0".into()));

        // A later version that does not say hello: nothing changes, and it is not kept.
        source_with(&offering, "pretend", "0.3.0", b"broken");
        assert!(ran(&["update", "pretend", "--yes"], &settings, &data).0.is_err());
        assert_eq!(program(&Config::load(&settings).expect("settings")), second);
        assert_eq!(source::installed(&data, "pretend").map(|kept| kept.version), Some("0.2.0".into()));
        assert!(!data.join(source::PROGRAMS).join("pretend").join("0.3.0").exists(), "the broken one goes");
        assert!(second.exists(), "the one in use stays");

        let (code, _) = answering("y\n", &["remove", "pretend"], &settings, &data);
        assert_eq!(code.expect("removed"), 0);
        assert!(!data.join(source::PROGRAMS).join("pretend").exists(), "its program goes with it");
        let (code, _) = ran(&["source", "remove", &list], &settings, &data);
        assert_eq!(code.expect("taken away"), 0);
        assert_eq!(source::sources(&data).expect("read"), Vec::<String>::new());
        let (code, out) = ran(&["search"], &settings, &data);
        assert_eq!(code.expect("said"), TROUBLE);
        assert!(out.contains("there are no sources") && out.contains(source::DEFAULT), "{out}");
        // A source that cannot be read: said, and not 0.
        let gone = source::file_address(&offering.join("gone.json"));
        source::keep_sources(&data, std::slice::from_ref(&gone)).expect("kept");
        let (code, out) = ran(&["search"], &settings, &data);
        assert_eq!(code.expect("said"), TROUBLE, "{out}");
        assert!(out.starts_with(&gone) && out.ends_with("nothing found\n"), "{out}");
        assert!(ran(&["source", "remove", &list], &settings, &data).0.is_err(), "not a source now");
    }

    #[test]
    fn check_says_which_keys_open_the_views_and_which_are_taken() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "Chats", "keys": ["ctrl-alt-f"]},
            {"id": "agenda", "kind": "agenda", "title": "Agenda", "keys": ["ctrl-alt-e"]},
        ]))
        .expect("views");
        let config =
            Config::parse("[keys]\nexplain = [\"ctrl-alt-e\"]\n[plugins.fake]\ncommand = [\"x\"]").expect("settings");
        let text = keys_in_use(&config, "fake", &m);
        assert!(text.contains("chats        ctrl-alt-f     opens it (the plugin's)"), "{text}");
        assert!(text.contains("agenda       ctrl-alt-e     not given: keys.explain has it"), "{text}");
        let said = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(said.contains("keys: ctrl-alt-f"), "{said}");
        assert!(said.contains("font     host.nerdFont: told by the window"), "where the font is told: {said}");
        let none = Config::parse("[plugins.fake]\ncommand = [\"x\"]").expect("settings");
        assert_eq!(keys_in_use(&none, "fake", &manifest()), "", "no keys: nothing said");
        // As `ut plugin check NAME` prints it.
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        std::fs::write(&settings, "[plugins.keyed]\ncommand = [\"keyed\"]\n").expect("a settings file");
        let (code, out) = ran(&["check", "keyed"], &settings, &folder.path().join("data"));
        assert_eq!(code.expect("checked"), 0);
        assert!(out.contains("keys (with your settings)") && out.contains("ctrl-alt-f     opens it"), "{out}");
    }

    #[test]
    fn a_long_name_widens_its_column_and_never_runs_into_what_follows() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "logs", "kind": "log", "title": "Logs"},
            {"id": "a_long_timeline", "kind": "timeline", "title": "Hour", "components": [{"type": "timeline"}]},
        ]))
        .expect("views");
        m.actions = serde_json::from_value(serde_json::json!([
            {"id": "logs", "title": "Logs", "key": "l", "on": "item"},
            {"id": "timeline_logs", "title": "Logs", "key": "v", "on": "item"},
        ]))
        .expect("actions");
        m.tools = serde_json::from_value(
            serde_json::json!([{"name": "a_tool_with_a_long_name", "title": "Long", "readOnly": true}]),
        )
        .expect("tools");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        // The ids 15 wide, the kinds 8: a space at least after each, the rest lined up.
        assert!(text.contains("  logs            log      \"Logs\""), "{text}");
        assert!(text.contains("  a_long_timeline timeline \"Hour\""), "{text}");
        assert!(text.contains("\n                  components: timeline\n"), "under the kind: {text}");
        assert!(text.contains("  logs          l  on item"), "{text}");
        assert!(text.contains("  timeline_logs v  on item"), "{text}");
        assert!(text.contains("  fake_a_tool_with_a_long_name Long  read only"), "{text}");
        // A name of characters as wide as two (Chinese): counted so, the columns after it still line up.
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "容器一览表的视图", "kind": "table", "title": "Wide", "columns": [{"id": "a", "title": "A"}]},
            {"id": "logs", "kind": "log", "title": "Logs"},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(text.contains("  容器一览表的视图 table  \"Wide\""), "16 wide: {text}");
        assert!(text.contains("  logs             log    \"Logs\""), "{text}");
        assert!(text.contains("\n                   columns: A\n"), "under the kind: {text}");
    }

    #[test]
    fn check_lists_a_table_s_columns_and_the_actions_on_every_row_marked() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "pods", "kind": "table", "title": "Pods", "details": true, "refresh": 5,
             "columns": [{"id": "name", "title": "Name"}, {"id": "status", "title": "Status", "kind": "tag"}]},
            {"id": "plain", "kind": "table", "title": "Plain", "columns": [{"id": "a", "title": "A"}]},
            {"id": "logs", "kind": "log", "title": "Logs"},
        ]))
        .expect("views");
        m.actions = serde_json::from_value(serde_json::json!([
            {"id": "restart", "title": "Restart", "key": "r", "on": "item", "many": true, "confirm": "Restart them?"},
            {"id": "shell", "title": "Shell", "key": "e", "on": "item"},
        ]))
        .expect("actions");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(text.contains("pods         table  \"Pods\""), "{text}");
        assert!(text.contains("columns: Name, Status  details  read each 5 s"), "{text}");
        assert!(text.contains("columns: A\n"), "no details, not read again: nothing more said: {text}");
        assert!(text.contains("logs         log    \"Logs\""), "{text}");
        assert!(text.contains("restart      r  on item  on every row marked  asks \"Restart them?\""), "{text}");
        assert!(text.contains("shell        e  on item\n"), "one row: nothing more said: {text}");
    }

    #[test]
    fn check_says_what_a_chart_draws_and_its_ranges() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "cpu", "kind": "chart", "title": "CPU",
             "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}, "ranges": ["15m", "1h"]}},
            {"id": "memory", "kind": "chart", "title": "Memory",
             "chart": {"type": "area", "stacked": true, "x": {"kind": "time"}, "y": {"kind": "bytes"}}},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(text.contains("cpu          chart  \"CPU\""), "{text}");
        assert!(text.contains("Line of Share by Time  ranges: 15m, 1h\n"), "{text}");
        assert!(text.contains("Area of Bytes by Time  stacked\n"), "no ranges: none said: {text}");
    }

    #[test]
    fn check_says_an_action_s_key_unifyterm_takes_first() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}]},
        ]))
        .expect("views");
        m.actions = serde_json::from_value(serde_json::json!([
            {"id": "end", "title": "End", "key": "k", "on": "item"},
            {"id": "kill", "title": "Force end", "key": "X", "on": "item"},
        ]))
        .expect("actions");
        let text = describe("fake", &Looked { manifest: m.clone(), left_out: vec![], said: vec![], millis: 1 });
        assert!(
            text.contains(
                "\nkeys UnifyTerm takes first (the action does not run there)\n  action end: k is taken in view procs (table): move up\n"
            ),
            "{text}"
        );
        assert!(!text.contains("action kill"), "X is free: {text}");
        m.actions.remove(0);
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(!text.contains("takes first"), "no key taken: nothing said: {text}");
    }

    #[test]
    fn check_says_what_agents_may_do_with_each_view_and_lists_the_made_tools() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "chats", "kind": "inbox", "title": "Chats", "agents": "read"},
            {"id": "feeds", "kind": "sources", "title": "Feeds", "components": [{"type": "sources",
             "fields": [{"id": "url", "label": "Address", "kind": "text"}], "proposals": true}]},
        ]))
        .expect("views");
        m.tools.clear();
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        for line in [
            "  chats        inbox   \"Chats\"  agents may read\n",
            "  feeds        sources \"Feeds\"  agents may propose\n",
            "\ntools for agents (ut mcp)\n  fake_read                made by UnifyTerm from the views\n  fake_propose             made by UnifyTerm from the views\n",
        ] {
            assert!(text.contains(line), "{line:?} in {text}");
        }
        assert!(!text.contains("(none)"), "made tools are tools: {text}");
    }

    #[test]
    fn check_shows_a_table_s_chart_and_what_it_follows() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "procs", "kind": "table", "title": "Processes", "columns": [{"id": "a", "title": "A"}],
             "components": [{"type": "table"}, {"type": "chart", "follows": "row"}],
             "chart": {"type": "line", "x": {"kind": "time"}, "y": {"kind": "share"}}},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        for line in ["components: table, chart (of the row at the cursor)\n", "Line of Share by Time"] {
            assert!(text.contains(line), "{line:?} in {text}");
        }
    }

    #[test]
    fn check_shows_a_view_s_components_and_a_sources_view_s_fields() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "articles", "kind": "inbox", "title": "Feeds", "components": [{"type": "list"}, {"type": "detail"}]},
            {"id": "feeds", "kind": "sources", "title": "Sources", "components": [{"type": "sources",
             "fields": [{"id": "url", "label": "Address", "kind": "text"}, {"id": "token", "label": "Token", "kind": "secret"}],
             "editable": ["token"]}]},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        for line in [
            "  articles     inbox   \"Feeds\"\n               components: list, detail\n",
            "  feeds        sources \"Sources\"\n               components: sources\n               fields: url, token (secret) (may be changed)\n",
        ] {
            assert!(text.contains(line), "{line:?} in {text}");
        }
    }

    #[test]
    fn check_shows_the_rules_and_what_names_them_a_timeline_and_a_log_s_volume() {
        let mut m = manifest();
        m.rules = serde_json::from_value(serde_json::json!({
            "cpu": {"base": "green", "steps": [{"from": 0.6, "color": "yellow"}, {"from": 0.85, "color": "red"}]},
            "memory": {"steps": [{"from": 4_294_967_296_u64, "color": "yellow"}]},
            "ci": {"states": [{"state": "queued", "color": "faint"}]},
            "plain": {"base": "blue"}
        }))
        .expect("rules");
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "procs", "kind": "table", "title": "Processes", "columns": [
                {"id": "cpu", "title": "CPU", "kind": "share", "rule": "cpu"},
                {"id": "load", "title": "Load", "kind": "trend"}]},
            {"id": "runs", "kind": "timeline", "title": "Runs", "components": [{"type": "timeline", "states": "ci"}]},
            {"id": "out", "kind": "log", "title": "Out", "components": [{"type": "log", "volume": true}]},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        for line in [
            "columns: CPU (rule: cpu), Load (trend)",
            "  runs         timeline \"Runs\"\n               components: timeline (states: ci)\n",
            "components: log (with its volume)",
            "\nrules    ci (1 state), cpu (2 steps), memory (1 step), plain\n",
        ] {
            assert!(text.contains(line), "{line:?} in {text}");
        }
    }

    #[test]
    fn check_says_a_view_is_opened_from_a_row() {
        let mut m = manifest();
        m.views = serde_json::from_value(serde_json::json!([
            {"id": "logs", "kind": "log", "title": "Logs", "opened": "from-item"},
            {"id": "pods", "kind": "log", "title": "Pods", "place": "side"},
        ]))
        .expect("views");
        let text = describe("fake", &Looked { manifest: m, left_out: vec![], said: vec![], millis: 1 });
        assert!(text.contains("logs         log    \"Logs\"  opened from a row"), "{text}");
        assert!(text.contains("pods         log    \"Pods\"  also at the side"), "{text}");
    }

    #[test]
    fn a_plugin_is_put_in_the_settings_only_once_the_person_says_yes() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        let add = ["add", "fake", "--", "fake_plugin"];
        for (answer, put) in [("n\n", false), ("", false), ("yes please\n", false), ("y\n", true)] {
            std::fs::write(&settings, "").expect("a settings file");
            let (code, out) = answering(answer, &add, &settings, folder.path());
            assert!(out.contains("fake_chats") && out.contains("? [y/N] "), "what it offers, then the question: {out}");
            assert_eq!(code.expect("runs"), if put { 0 } else { TROUBLE }, "{answer:?}");
            assert_eq!(
                Config::load(&settings).expect("settings").plugins.contains_key("fake"),
                put,
                "{answer:?}: {out}"
            );
            assert_eq!(
                super::folder(folder.path(), "fake").exists(),
                put,
                "{answer:?}: one not let in leaves no folder"
            );
        }
        let made_before = super::folder(folder.path(), "old");
        std::fs::create_dir_all(&made_before).expect("a folder of before");
        let _ = answering("n\n", &["add", "old", "--", "fake_plugin"], &settings, folder.path());
        assert!(made_before.join("cache").exists(), "a folder that was there before stays");
        std::fs::write(&settings, "").expect("a settings file");
        // Not on a terminal: no one to ask, so --yes or nothing (and it is not started for nothing).
        std::fs::remove_dir_all(super::folder(folder.path(), "fake")).expect("the one let in before");
        let (refused, out) = running(None, &add, &settings, folder.path());
        let error = format!("{:#}", refused.expect_err("no one to ask"));
        assert!(error.contains("not on a terminal: add --yes to add fake"), "{error}");
        assert!(out.is_empty(), "not started: {out}");
        assert!(!Config::load(&settings).expect("settings").plugins.contains_key("fake"));
        assert!(!super::folder(folder.path(), "fake").exists(), "and leaves no folder");
        let (code, out) = running(None, &["add", "fake", "--yes", "--", "fake_plugin"], &settings, folder.path());
        assert_eq!(code.expect("runs"), 0);
        assert!(!out.contains("[y/N]") && out.contains("put in the settings as [plugins.fake]"), "{out}");
        assert_eq!(Config::load(&settings).expect("settings").plugins["fake"].command, ["fake_plugin"]);
        assert!(super::folder(folder.path(), "fake").join("cache").exists(), "one let in keeps its folder");
        let error =
            format!("{:#}", ran(&["add", "fake", "--yes"], &settings, folder.path()).0.expect_err("no program"));
        assert!(error.contains("after --"), "{error}");
    }

    #[test]
    fn a_plugin_is_removed_with_what_it_keeps_once_the_person_says_yes() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        let key: &[&str] = if cfg!(windows) {
            &["cmd", "/c", "echo a key printed for the test"]
        } else {
            &["echo", "a key printed for the test"]
        };
        let key: Vec<String> = key.iter().map(|&word| word.to_owned()).collect();
        std::fs::write(
            &settings,
            format!(
                "# mine\n[font]\nsize = 15\n\n[secrets]\nkey_command = {}\n\n[plugins.fake]\ncommand = [\"x\"]\n",
                serde_json::to_string(&key).expect("written")
            ),
        )
        .expect("a settings file");
        let secrets = Keeper::at(folder.path().join(unifyterm_secrets::FILE), &key);
        secrets.open().expect("open").set("plugin:fake", "token", "t").expect("its secret");
        secrets.open().expect("open").set("plugin:other", "token", "o").expect("another's");
        let own = super::folder(folder.path(), "fake");
        std::fs::create_dir_all(&own).and_then(|()| std::fs::write(own.join("token"), "secret")).expect("its own");
        let (code, out) = answering("n\n", &["remove", "fake"], &settings, folder.path());
        assert_eq!(code.expect("runs"), TROUBLE);
        assert!(
            out.contains("its settings, its secrets and what it keeps in") && out.ends_with("not removed\n"),
            "{out}"
        );
        assert!(Config::load(&settings).expect("settings").plugins.contains_key("fake") && own.join("token").exists());
        let error =
            format!("{:#}", running(None, &["remove", "fake"], &settings, folder.path()).0.expect_err("no one"));
        assert!(error.contains("not on a terminal: add --yes to remove fake"), "{error}");
        let (code, out) = answering("YES\n", &["remove", "fake"], &settings, folder.path());
        assert_eq!((code.expect("removed"), out.ends_with("removed the plugin fake\n")), (0, true), "{out}");
        assert!(Config::load(&settings).expect("settings").plugins.is_empty());
        assert!(!own.exists(), "what it kept goes with it");
        let left = secrets.open().expect("open");
        assert_eq!(left.get("plugin:fake", "token").expect("read"), None, "its secrets too");
        assert_eq!(left.get("plugin:other", "token").expect("read").as_deref(), Some("o"), "not another plugin's");
        assert!(folder.path().join("plugins").exists(), "and only that");
        assert!(std::fs::read_to_string(&settings).expect("read").starts_with("# mine"), "the owner's lines stay");
        std::fs::write(&settings, "[plugins.fake]\ncommand = [\"x\"]\n").expect("again, with no folder");
        let (code, _) = running(None, &["remove", "fake", "--yes"], &settings, folder.path());
        assert_eq!(code.expect("removed with no folder to take"), 0);
        assert_eq!(ran(&["remove", "fake", "now"], &settings, folder.path()).0.expect("usage"), USAGE_ERROR);
    }

    #[test]
    fn yes_is_y_or_yes_in_any_case_and_nothing_else() {
        for yes in ["y", "Y", "yes", "YES", " y\n"] {
            assert!(crate::said_yes(yes), "{yes:?}");
        }
        for no in ["", "n", "no", "yes please", "ye", "1"] {
            assert!(!crate::said_yes(no), "{no:?}");
        }
    }

    #[test]
    fn a_plugin_is_checked_added_listed_and_removed() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        std::fs::write(&settings, "# mine\n").expect("a settings file");
        let (code, out) = ran(&[], &settings, folder.path());
        assert_eq!(code.expect("runs"), 0);
        assert!(out.starts_with("no plugin in the settings yet"), "{out}");

        let (code, out) = answering("y\n", &["add", "fake", "--", "fake_plugin", "--quiet"], &settings, folder.path());
        assert_eq!(code.expect("added"), 0);
        assert!(out.contains("put in the settings as [plugins.fake]"), "{out}");
        assert!(
            out.contains("fake_chats") && out.contains("fake_send") && out.contains("not given to agents"),
            "{out}"
        );
        assert!(out.contains("left out\n  action \"x\""), "{out}");
        assert_eq!(Config::load(&settings).expect("settings").plugins["fake"].command, ["fake_plugin", "--quiet"]);
        assert_eq!(ran(&["list"], &settings, folder.path()).1, "fake: fake_plugin --quiet\n");
        let (code, out) = ran(&["check", "--", "fake_plugin"], &settings, folder.path());
        assert_eq!(code.expect("checked"), 0);
        assert!(out.contains("fake_chats"), "a program not in the settings is shown by the name it gives: {out}");
        assert!(!folder.path().join("plugins").join("check").exists(), "and leaves no folder in the data directory");
        let (code, out) = ran(&["check", "fake"], &settings, folder.path());
        assert_eq!(code.expect("checked"), 0);
        assert!(
            out.starts_with("plugin   fake: fake 0.1.0 \"Fake chats\"  protocol 1  icon F  accent cyan\n"),
            "{out}"
        );

        let (code, _) = answering("y\n", &["remove", "fake"], &settings, folder.path());
        assert_eq!(code.expect("removed"), 0);
        assert!(Config::load(&settings).expect("settings").plugins.is_empty());
    }

    #[test]
    fn what_does_not_start_is_not_put_in_the_settings() {
        let folder = tempfile::tempdir().expect("a folder");
        let settings = folder.path().join("config.toml");
        std::fs::write(&settings, "").expect("a settings file");
        let refused =
            format!("{:#}", ran(&["add", "fake", "--", "broken"], &settings, folder.path()).0.expect_err("refused"));
        assert!(refused.contains("did not say hello"), "{refused}");
        assert!(!super::folder(folder.path(), "fake").exists(), "one that did not start leaves no folder");
        assert!(Config::load(&settings).expect("settings").plugins.is_empty(), "nothing was put in");
        for (args, says) in [
            (&["add", "Fake", "--", "x"][..], "small letters"),
            (&["add", "fake", "x"][..], "after --: ut plugin add NAME"),
            (&["check", "--"][..], "after --: ut plugin check --"),
            (&["check", "nothere"][..], "no plugin nothere"),
            (&["remove", "nothere"][..], "no plugin nothere"),
        ] {
            let error = format!("{:#}", ran(args, &settings, folder.path()).0.expect_err("refused"));
            assert!(error.contains(says), "{args:?}: {error}");
        }
        assert_eq!(ran(&["frobnicate"], &settings, folder.path()).0.expect("usage"), USAGE_ERROR);
    }
}

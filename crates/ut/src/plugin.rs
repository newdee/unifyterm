//! `ut plugin`: the plugins in the settings (`[plugins.NAME]`), and a look at one: started, greeted,
//! what it offers and what of it is left out (`docs/plan-plugins.md`). Nothing here sends anything
//! to a plugin but the greeting and `shutdown`.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, BufRead, IsTerminal as _, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use unifyterm_config::{Config, File, Plugin};
use unifyterm_plugin::client::Client;
use unifyterm_plugin::folder;
use unifyterm_plugin::host::Host;
use unifyterm_plugin::manifest::{Agents, Input, Manifest, Place, Scope, ViewKind};
use unifyterm_plugin::types::{InitializeParams, StartedFor};
use unifyterm_secrets::Keeper;

pub(crate) const USAGE: &str = "usage: ut plugin                    the plugins in the settings
       ut plugin list               the same
       ut plugin check NAME         start it, say hello, print what it offers and what of it is left out
       ut plugin check -- PROGRAM [ARGUMENT...]  the same for a program not in the settings yet
       ut plugin add NAME [--yes] -- PROGRAM [ARGUMENT...]  check it, print what it offers, and put it
                                    in the settings as [plugins.NAME] once you say yes
       ut plugin remove NAME [--yes]  take it out of the settings, and what it keeps here

--yes does not ask (and is needed when not on a terminal).

A plugin is a program of its own that UnifyTerm starts and speaks the plugin
protocol with: it gives a view (chats, a calendar, ...) and UnifyTerm draws
it. The settings' [plugins.NAME] say which program, and what it is given.";

const USAGE_ERROR: i32 = 2;
const TROUBLE: i32 = 1;

/// What a plugin's look gave: what it offers (as checked), what was left out, what it said on
/// standard error, and how long its hello took.
#[derive(Debug)]
pub(crate) struct Looked {
    pub(crate) manifest: Manifest,
    pub(crate) left_out: Vec<String>,
    pub(crate) said: Vec<String>,
    pub(crate) millis: u128,
}

/// Starts `command` as plugin `name`, greets it with what `plugin` gives it (its settings, its
/// proxy), and ends it; `host` answers what it asks meanwhile (its secrets).
fn look(name: &str, command: &[String], plugin: &Plugin, data: &Path, host: Host) -> Result<Looked> {
    let folder = folder(data, name);
    std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
    let params = InitializeParams {
        started_for: StartedFor::Check,
        ..InitializeParams::from_host(env!("CARGO_PKG_VERSION"), folder, plugin.settings_json(), &plugin.proxy)
    };
    let started = Instant::now();
    let (mut client, left_out) = Client::start(command, &params, host)?;
    let millis = started.elapsed().as_millis();
    let said = client.said();
    let manifest = client.manifest.clone();
    client.shutdown();
    Ok(Looked { manifest, left_out, said, millis })
}

/// What a look says, as `ut plugin check` prints it.
pub(crate) fn describe(name: &str, looked: &Looked) -> String {
    let m = &looked.manifest;
    let mut text = format!(
        "plugin   {name}: {} {} \"{}\"  protocol {}  icon {}{}\nhello    {} ms\n",
        m.name,
        m.version,
        m.title,
        m.protocol,
        m.icon,
        m.accent
            .map(|accent| format!(
                "  accent {}",
                serde_json::to_value(accent).unwrap_or_default().as_str().unwrap_or("?")
            ))
            .unwrap_or_default(),
        looked.millis
    );
    text.push_str("\nviews\n");
    if m.views.is_empty() {
        text.push_str("  (none)\n");
    }
    for view in &m.views {
        let filters =
            if view.filters.is_empty() { String::new() } else { format!("  filters: {}", view.filters.join(", ")) };
        let kind = match view.kind {
            ViewKind::Inbox => "inbox",
            ViewKind::Agenda => "agenda",
            ViewKind::Unknown => "?",
        };
        let side = if view.place == Place::Side { "  also at the side" } else { "" };
        let _ = writeln!(text, "  {:<12} {kind:<6} \"{}\"{filters}{side}", view.id, view.title);
    }
    text.push_str("\nactions\n");
    if m.actions.is_empty() {
        text.push_str("  (none)\n");
    }
    for action in &m.actions {
        let on = match action.on {
            Scope::View => "view",
            Scope::Item => "item",
            Scope::Thread => "thread",
            Scope::Message => "message",
        };
        let key = action.key.as_deref().unwrap_or("-");
        let asks = action.confirm.as_ref().map(|ask| format!("  asks \"{ask}\"")).unwrap_or_default();
        let sends = if action.sends { "  sends" } else { "" };
        let input = match &action.input {
            Some(Input::Compose) => "  input: compose".to_owned(),
            Some(Input::Form(form)) => format!("  input: a form of {} fields", form.fields.len()),
            Some(Input::Unknown(_)) | None => String::new(),
        };
        let _ = writeln!(text, "  {:<12} {key}  on {on}{sends}{asks}{input}", action.id);
    }
    text.push_str("\ntools for agents (ut mcp)\n");
    let given: Vec<_> = m.agents_tools(Agents::Draft).collect();
    for tool in &m.tools {
        let shown = format!("{name}_{}", tool.name);
        if given.iter().any(|kept| kept.name == tool.name) {
            let kind = if tool.read_only { "read only" } else { "draft" };
            let _ = writeln!(text, "  {shown:<24} {}  {kind}", tool.title);
        } else if tool.sends {
            let _ = writeln!(text, "  {shown:<24} {}  sends: given to agents only with agents = \"send\"", tool.title);
        } else {
            let _ = writeln!(text, "  {shown:<24} not given to agents: it neither only reads nor only drafts");
        }
    }
    if m.tools.is_empty() {
        text.push_str("  (none)\n");
    }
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
    let looked = look(name, command, &given, data, host_of(name, &config, data))?;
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

/// Starts and greets a plugin: its name here, its program, its settings, the data directory, what
/// answers its asks.
type Look = dyn Fn(&str, &[String], &Plugin, &Path, Host) -> Result<Looked>;

/// What answers the asks of the plugin `name` of the settings `config`: its secrets are the data
/// directory's, under its name.
fn host_of(name: &str, config: &Config, data: &Path) -> Host {
    let secrets = Keeper::at(data.join(unifyterm_secrets::FILE), &config.secrets.key_command);
    Host::new(name, Some(secrets))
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
            // Nor secrets: it keeps none.
            let looked = look("check", &command, &Plugin::default(), &scratch, Host::new("check", None));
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
            let looked = look(name, &plugin.command, plugin, data, host_of(name, &config, data))?;
            write!(out, "{}", describe(name, &looked))?;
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
            // Only a name in the settings is taken, so its folder is one of a name that keeps the
            // rules: nothing outside `plugins/` can be named.
            let config = Config::load(settings)?;
            if !config.plugins.contains_key(*name) {
                bail!("there is no plugin {name} in the settings: 'ut plugin' lists them");
            }
            let own = folder(data, name);
            let question = format!(
                "take {name} out of UnifyTerm: its settings, its secrets and what it keeps in {}?",
                own.display()
            );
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

pub(crate) fn main(args: &[OsString]) -> i32 {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let paths =
        crate::setting::file_path(None).and_then(|settings| Ok((settings, unifyterm_history::data_directory()?)));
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

    fn pretend(name: &str, command: &[String], _: &Plugin, data: &Path, _: Host) -> Result<Looked> {
        // As a plugin does: something of its own in its folder, from its hello on.
        let own = folder(data, name);
        std::fs::create_dir_all(&own)?;
        std::fs::write(own.join("cache"), "kept by the plugin")?;
        if command[0] == "broken" {
            bail!("{name}: broken did not say hello");
        }
        Ok(Looked {
            manifest: manifest(),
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

//! `ut`'s own commands as data: the one tree that `ut --opencli` describes, that UnifyTerm
//! offers as you type (`crates/programs/descriptions/ut.json` is this tree, written out), and that
//! the tests hold to each command's usage text, both ways, so the three never drift apart.
//!
//! The Unix commands (`cat`, `grep`, ...) are not in it: they are called by their own names, and
//! which there are differs between systems; their names are `ut --list`.

use serde::Serialize;

/// A command of `ut`, with what it takes and its own commands.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Command {
    pub(crate) name: &'static str,
    pub(crate) aliases: &'static [&'static str],
    pub(crate) about: &'static str,
    pub(crate) options: &'static [Opt],
    pub(crate) arguments: &'static [Arg],
    pub(crate) commands: &'static [Command],
}

/// An option, and the value it takes if one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opt {
    pub(crate) name: &'static str,
    pub(crate) aliases: &'static [&'static str],
    pub(crate) about: &'static str,
    pub(crate) value: Option<Arg>,
}

/// An argument: its name as the usage writes it, the words it may be (none: any), how many.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Arg {
    pub(crate) name: &'static str,
    pub(crate) accepted: &'static [&'static str],
    pub(crate) count: Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Count {
    One,
    Maybe,
    Many,
}

const LEAF: Command = Command { name: "", aliases: &[], about: "", options: &[], arguments: &[], commands: &[] };

const fn one(name: &'static str) -> Arg {
    Arg { name, accepted: &[], count: Count::One }
}

const fn maybe(name: &'static str) -> Arg {
    Arg { name, accepted: &[], count: Count::Maybe }
}

const fn many(name: &'static str) -> Arg {
    Arg { name, accepted: &[], count: Count::Many }
}

const fn flag(name: &'static str, about: &'static str) -> Opt {
    Opt { name, aliases: &[], about, value: None }
}

const fn valued(name: &'static str, value: &'static str, about: &'static str) -> Opt {
    Opt { name, aliases: &[], about, value: Some(one(value)) }
}

const fn choice(
    name: &'static str,
    value: &'static str,
    accepted: &'static [&'static str],
    about: &'static str,
) -> Opt {
    Opt { name, aliases: &[], about, value: Some(Arg { name: value, accepted, count: Count::One }) }
}

const COUNT: Opt = valued("-n", "N", "how many");
const CWD: Opt = valued("--cwd", "DIR", "those run in this directory first");
const LONG: Opt = flag("--long", "with when each ran, where, and how it ended");
const ACCOUNT: Opt = valued("--account", "NAME", "this mailbox only");
const JSON: Opt = flag("--json", "as JSON");
const WIDTH: Opt = valued("--width", "COLUMNS", "how many columns wide");

const HISTORY: Command = Command {
    name: "history",
    about: "UnifyTerm's command history",
    commands: &[
        Command { name: "recent", about: "the commands run last", options: &[COUNT, CWD, LONG], ..LEAF },
        Command {
            name: "search",
            about: "the commands with TEXT in them",
            options: &[COUNT, CWD, LONG],
            arguments: &[one("TEXT")],
            ..LEAF
        },
        Command { name: "forget", about: "take the commands with TEXT out", arguments: &[one("TEXT")], ..LEAF },
    ],
    ..LEAF
};

const VIEW: Command = Command {
    name: "view",
    about: "a picture, a video or a PDF in the terminal",
    options: &[
        choice("--mode", "MODE", &["kitty", "iterm", "sixel", "half", "braille", "ascii"], "how it is drawn"),
        WIDTH,
        valued("--pages", "PAGES", "a PDF's pages: 3, 1-4, 1,3,5-7 or all"),
        flag("--verbose", "say which mode was chosen and why"),
    ],
    arguments: &[one("FILE")],
    ..LEAF
};

const MD: Command = Command {
    name: "md",
    about: "markdown, or a PDF's text, as styled text",
    options: &[
        WIDTH,
        choice("--color", "WHEN", &["always", "never", "auto"], "colors and styles"),
        choice("--theme", "NAME", &unifyterm_config::markdown::NAMES, "the Markdown theme's colors, this time"),
    ],
    arguments: &[maybe("FILE")],
    ..LEAF
};

const SETTING: Command = Command {
    name: "setting",
    aliases: &["settings"],
    about: "UnifyTerm's settings, to see and change",
    options: &[valued("--config", "FILE", "another settings file")],
    commands: &[
        Command { name: "list", about: "every setting and its value", ..LEAF },
        Command { name: "get", about: "one value", arguments: &[one("NAME")], ..LEAF },
        Command { name: "set", about: "change one", arguments: &[one("NAME"), one("VALUE")], ..LEAF },
        Command { name: "reset", about: "back to the default", arguments: &[one("NAME")], ..LEAF },
        Command { name: "path", about: "the settings file", ..LEAF },
    ],
    ..LEAF
};

const SHELL: Command = Command {
    name: "shell",
    about: "these commands in every shell, not only in UnifyTerm's tabs",
    commands: &[
        Command { name: "enable", about: "UnifyTerm's commands in every new shell", ..LEAF },
        Command { name: "disable", about: "take out what enable put in", ..LEAF },
        Command { name: "status", about: "whether they are enabled, and where", ..LEAF },
    ],
    ..LEAF
};

const PROGRAM: Command = Command {
    name: "program",
    aliases: &["programs"],
    about: "the programs whose commands UnifyTerm knows",
    commands: &[
        Command { name: "add", about: "check a description and keep it", arguments: &[one("FILE")], ..LEAF },
        Command { name: "check", about: "check a description only", arguments: &[one("FILE")], ..LEAF },
        Command { name: "show", about: "a program's commands", arguments: &[one("NAME"), many("WORD")], ..LEAF },
        Command { name: "remove", about: "forget a program's description", arguments: &[one("NAME")], ..LEAF },
        Command { name: "directory", about: "the folder the descriptions are kept in", ..LEAF },
    ],
    ..LEAF
};

const THEME: Command = Command {
    name: "theme",
    aliases: &["themes"],
    about: "the themes there are; with a name, use that one",
    arguments: &[maybe("NAME")],
    commands: &[
        Command { name: "show", about: "print a theme's file", arguments: &[one("NAME")], ..LEAF },
        Command {
            name: "new",
            about: "begin a theme of your own",
            options: &[valued("--from", "NAME", "from this theme")],
            arguments: &[one("NAME")],
            ..LEAF
        },
        Command { name: "check", about: "check a theme file only", arguments: &[one("FILE")], ..LEAF },
        Command { name: "directory", about: "the folder your own themes are in", ..LEAF },
    ],
    ..LEAF
};

const PROMPT: Command = Command {
    name: "prompt",
    about: "the prompt UnifyTerm writes",
    options: &[
        choice("--shell", "SHELL", &["pwsh", "bash", "zsh", "fish"], "the shell it is for"),
        valued("--status", "N", "how the last command ended"),
        valued("--took", "MS", "how long it took"),
        valued("--width", "N", "the terminal's columns"),
        valued("--cwd", "DIR", "the directory"),
    ],
    commands: &[Command { name: "preview", about: "the prompt, with these settings", ..LEAF }],
    ..LEAF
};

const MAIL: Command = Command {
    name: "mail",
    about: "the mailboxes, as text",
    commands: &[
        Command {
            name: "list",
            about: "the conversations, newest first",
            options: &[
                flag("--unread", "those unread"),
                flag("--waiting", "those waiting for your answer"),
                flag("--mine", "those whose newest mail is yours"),
                flag("--all", "archived ones too"),
                ACCOUNT,
                COUNT,
                JSON,
            ],
            ..LEAF
        },
        Command {
            name: "show",
            about: "one conversation's mails",
            options: &[JSON],
            arguments: &[one("THREAD")],
            ..LEAF
        },
        Command {
            name: "search",
            about: "the conversations with TEXT",
            options: &[ACCOUNT, JSON],
            arguments: &[one("TEXT")],
            ..LEAF
        },
        Command {
            name: "draft",
            about: "keep an answer waiting in a conversation",
            options: &[valued("--by", "NAME", "who wrote it")],
            arguments: &[one("THREAD"), one("FILE")],
            ..LEAF
        },
        Command { name: "send", about: "show a draft and ask before sending it", arguments: &[one("THREAD")], ..LEAF },
        Command { name: "sync", about: "read the servers' new mail now", options: &[ACCOUNT], ..LEAF },
        Command { name: "status", about: "each mailbox and what its sync last said", ..LEAF },
        Command {
            name: "account",
            about: "the mailboxes in the settings",
            commands: &[
                Command { name: "list", about: "the mailboxes, by name", ..LEAF },
                Command {
                    name: "add",
                    about: "try a mailbox, sign in, and keep it",
                    options: &[
                        valued("--imap", "HOST:PORT", "the IMAP server"),
                        valued("--smtp", "HOST:PORT", "the SMTP server"),
                        valued("--login", "NAME", "the login, when not the address"),
                        valued("--proxy", "URL", "through this proxy"),
                        choice("--auth", "WAY", &["password", "oauth2"], "how it signs in"),
                    ],
                    arguments: &[one("NAME"), one("ADDRESS")],
                    ..LEAF
                },
                Command {
                    name: "remove",
                    about: "take a mailbox out",
                    options: &[flag("--yes", "without asking")],
                    arguments: &[one("NAME")],
                    ..LEAF
                },
            ],
            ..LEAF
        },
        Command { name: "login", about: "keep the password, or sign in", options: &[ACCOUNT], ..LEAF },
        Command { name: "logout", about: "take the password or sign-in away", options: &[ACCOUNT], ..LEAF },
    ],
    ..LEAF
};

const PLUGIN: Command = Command {
    name: "plugin",
    aliases: &["plugins"],
    about: "the plugins in the settings",
    commands: &[
        Command { name: "list", about: "the plugins in the settings", ..LEAF },
        Command {
            name: "check",
            about: "start a plugin, say hello, print what it offers",
            arguments: &[maybe("NAME"), many("PROGRAM")],
            ..LEAF
        },
        Command {
            name: "add",
            about: "check a plugin, then put it in the settings once you say yes",
            options: &[flag("--yes", "without asking")],
            arguments: &[one("NAME"), one("PROGRAM"), many("ARGUMENT")],
            ..LEAF
        },
        Command {
            name: "remove",
            about: "take a plugin out of the settings, and what it keeps",
            options: &[flag("--yes", "without asking")],
            arguments: &[one("NAME")],
            ..LEAF
        },
        Command { name: "search", about: "what the sources offer", arguments: &[many("WORD")], ..LEAF },
        Command {
            name: "install",
            about: "download a plugin from a source, check it, and add it",
            options: &[flag("--yes", "without asking")],
            arguments: &[one("NAME")],
            ..LEAF
        },
        Command {
            name: "update",
            about: "a later version of the plugins installed from a source",
            options: &[flag("--yes", "without asking")],
            arguments: &[maybe("NAME")],
            ..LEAF
        },
        Command {
            name: "source",
            about: "the sources plugins are installed from",
            commands: &[
                Command { name: "list", about: "the sources", ..LEAF },
                Command {
                    name: "add",
                    about: "a GitHub repository or the address of a plugins.json",
                    options: &[flag("--yes", "without asking")],
                    arguments: &[one("SOURCE")],
                    ..LEAF
                },
                Command { name: "remove", about: "take a source away", arguments: &[one("SOURCE")], ..LEAF },
            ],
            ..LEAF
        },
        Command { name: "serve", about: "the plugins' views for keepane's web page, on stdin and stdout", ..LEAF },
        Command { name: "schema", about: "the JSON Schema of the plugin protocol and of serve", ..LEAF },
    ],
    ..LEAF
};

/// `ut` itself.
pub(crate) const UT: Command = Command {
    name: "ut",
    about: "UnifyTerm's commands",
    options: &[
        flag("--list", "print every command's name"),
        valued("--links", "DIRECTORY", "make DIRECTORY hold one link a command"),
        valued("--skip", "COMMAND,COMMAND", "with --links: not these"),
        flag("--opencli", "print this description of ut's own commands (OpenCLI)"),
        Opt { name: "--version", aliases: &["-V"], about: "the version", value: None },
    ],
    commands: &[
        HISTORY,
        VIEW,
        MD,
        SETTING,
        SHELL,
        PROGRAM,
        THEME,
        PROMPT,
        MAIL,
        PLUGIN,
        Command { name: "mcp", about: "an MCP server for agents", ..LEAF },
        Command {
            name: "skill",
            about: "the agents' skill file",
            options: &[valued("--install", "DIRECTORY", "write DIRECTORY/unifyterm/SKILL.md")],
            ..LEAF
        },
    ],
    ..LEAF
};

// The description is written from these, not from JSON maps: a struct's fields come out in the
// order written here whatever serde_json's features (one of them keeps a map's keys in the order
// they were put in, and another crate of the workspace turns it on), so the text is the same in
// every build and the carried file can be checked against it.

#[derive(Serialize)]
struct Document {
    opencli: &'static str,
    info: Info,
    command: CommandOut,
}

#[derive(Serialize)]
struct Info {
    title: &'static str,
    summary: &'static str,
}

#[derive(Serialize)]
struct CommandOut {
    name: &'static str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    aliases: &'static [&'static str],
    description: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    options: Vec<OptionOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    arguments: Vec<ArgumentOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    commands: Vec<CommandOut>,
}

#[derive(Serialize)]
struct OptionOut {
    name: &'static str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    aliases: &'static [&'static str],
    description: &'static str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    arguments: Vec<ArgumentOut>,
}

#[derive(Serialize)]
struct ArgumentOut {
    name: &'static str,
    arity: Arity,
    #[serde(rename = "acceptedValues", skip_serializing_if = "<[_]>::is_empty")]
    accepted: &'static [&'static str],
}

#[derive(Serialize)]
struct Arity {
    minimum: u8,
    /// None: as many as given.
    maximum: Option<u8>,
}

impl Command {
    fn out(&self) -> CommandOut {
        CommandOut {
            name: self.name,
            aliases: self.aliases,
            description: self.about,
            options: self.options.iter().map(Opt::out).collect(),
            arguments: self.arguments.iter().map(Arg::out).collect(),
            commands: self.commands.iter().map(Self::out).collect(),
        }
    }
}

impl Opt {
    fn out(&self) -> OptionOut {
        OptionOut {
            name: self.name,
            aliases: self.aliases,
            description: self.about,
            arguments: self.value.iter().map(Arg::out).collect(),
        }
    }
}

impl Arg {
    fn out(&self) -> ArgumentOut {
        let arity = match self.count {
            Count::One => Arity { minimum: 1, maximum: Some(1) },
            Count::Maybe => Arity { minimum: 0, maximum: Some(1) },
            Count::Many => Arity { minimum: 0, maximum: None },
        };
        ArgumentOut { name: self.name, arity, accepted: self.accepted }
    }
}

/// The OpenCLI description of `ut`'s own commands. No version in it: UnifyTerm adds its own when
/// it reads the description it carries, so the file does not change with each release.
fn opencli() -> Document {
    Document { opencli: "0.1", info: Info { title: "ut", summary: "UnifyTerm's own commands" }, command: UT.out() }
}
/// The description as UnifyTerm carries it: the text of `crates/programs/descriptions/ut.json`.
pub(crate) fn opencli_text() -> String {
    let mut text = serde_json::to_string_pretty(&opencli()).expect("JSON of plain values is always written");
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Command {
        /// The command at `path` under this one (each word a name or an alias).
        fn find(&self, path: &[&str]) -> Option<&Self> {
            let Some((first, rest)) = path.split_first() else { return Some(self) };
            self.commands.iter().find(|command| command.name == *first || command.aliases.contains(first))?.find(rest)
        }
    }

    /// A usage text read for its paths and options: each line's command words after `ut`, and
    /// the options on it. Lines that go on below a usage line (starting with `[` or `-`) are part
    /// of it; the words after two blanks are what the line says, not read.
    fn read_usage(text: &str) -> Vec<(Vec<String>, Vec<String>)> {
        let mut lines: Vec<String> = Vec::new();
        // A line goes on the usage line just above it only with no blank line between: the
        // options explained below the usage (after a blank line) are not usage.
        let mut going_on = false;
        for raw in text.lines() {
            let trimmed = raw.trim_start();
            let body = trimmed.strip_prefix("usage:").map_or(trimmed, str::trim_start);
            if let Some(rest) = body.strip_prefix("ut ") {
                lines.push(rest.to_owned());
                going_on = true;
            } else if body == "ut" {
                lines.push(String::new());
                going_on = true;
            } else if body.is_empty() {
                going_on = false;
            } else if going_on
                && (body.starts_with('[') || body.starts_with("--"))
                && raw.starts_with(' ')
                && let Some(last) = lines.last_mut()
            {
                last.push(' ');
                last.push_str(body);
            }
        }
        lines
            .iter()
            .map(|line| {
                let usage = before_gap(line);
                let mut path = Vec::new();
                let mut options = Vec::new();
                let mut leading = true;
                for token in usage.split_whitespace() {
                    let bare = token.trim_matches(|c| c == '[' || c == ']').trim_end_matches("...");
                    let alternatives: Vec<&str> = bare.split('|').collect();
                    let word = |w: &&str| {
                        !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !w.starts_with('-')
                    };
                    if leading && alternatives.len() == 1 && alternatives.iter().all(word) {
                        path.push(alternatives[0].to_owned());
                        continue;
                    }
                    leading = false;
                    for alternative in alternatives {
                        // `--` alone is where a program and its arguments begin: no option.
                        if alternative.starts_with('-') && alternative.len() > 1 && alternative != "--" {
                            options.push(alternative.split('=').next().unwrap_or(alternative).to_owned());
                        }
                    }
                }
                (path, options)
            })
            .collect()
    }

    /// The part of a usage line before the words that say what it does (two blanks or more).
    fn before_gap(line: &str) -> &str {
        line.find("  ").map_or(line, |at| &line[..at]).trim_end()
    }

    /// Every path of the tree under `command` (it included, as `prefix`), with its options.
    fn walk(command: &Command, prefix: &[String], out: &mut Vec<(Vec<String>, Vec<String>)>) {
        out.push((prefix.to_vec(), command.options.iter().map(|option| option.name.to_owned()).collect()));
        for child in command.commands {
            let mut path = prefix.to_vec();
            path.push(child.name.to_owned());
            walk(child, &path, out);
        }
    }

    /// The tree under `ut NAME` and the usage text of that command say the same, both ways.
    fn same(name: &str, usage: &str) -> Vec<String> {
        let mut wrong = Vec::new();
        let read = read_usage(usage);
        let mut seen: Vec<Vec<String>> = Vec::new();
        for (path, options) in &read {
            let words: Vec<&str> = path.iter().map(String::as_str).collect();
            let Some(command) = UT.find(&words) else {
                wrong.push(format!("usage has `ut {}`: not in the tree", path.join(" ")));
                continue;
            };
            for prefix in 1..=path.len() {
                seen.push(path[..prefix].to_vec());
            }
            for option in options {
                if !command.options.iter().any(|known| known.name == option || known.aliases.contains(&option.as_str()))
                {
                    wrong.push(format!("usage has `ut {} {option}`: not in the tree", path.join(" ")));
                }
            }
        }
        let mut tree = Vec::new();
        let start = UT.find(&[name]).expect("the command is in the tree");
        walk(start, &[name.to_owned()], &mut tree);
        for (path, options) in tree {
            if !seen.contains(&path) {
                wrong.push(format!("the tree has `ut {}`: not in its usage", path.join(" ")));
            }
            for option in options {
                let shown = read.iter().any(|(at, given)| *at == path && given.contains(&option));
                if !shown {
                    wrong.push(format!("the tree has `ut {} {option}`: not in its usage", path.join(" ")));
                }
            }
        }
        wrong
    }

    #[test]
    fn the_tree_and_each_command_s_usage_say_the_same_both_ways() {
        let commands = [
            ("history", crate::history::USAGE),
            ("view", crate::view::USAGE),
            ("md", crate::md::USAGE),
            ("setting", crate::setting::USAGE),
            ("shell", crate::shell::USAGE),
            ("program", crate::program::USAGE),
            ("theme", crate::theme::USAGE),
            ("prompt", crate::prompt::USAGE),
            ("mail", crate::mail::USAGE),
            ("plugin", crate::plugin::USAGE),
        ];
        let wrong: Vec<String> = commands.iter().flat_map(|(name, usage)| same(name, usage)).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn ut_s_own_usage_names_every_command_and_option_of_the_tree() {
        let read = read_usage(crate::USAGE);
        let first: Vec<&str> = read.iter().filter_map(|(path, _)| path.first().map(String::as_str)).collect();
        let root: Vec<&str> = read
            .iter()
            .filter(|(path, _)| path.is_empty())
            .flat_map(|(_, options)| options.iter().map(String::as_str))
            .collect();
        for command in UT.commands {
            assert!(first.contains(&command.name), "ut's usage does not name `ut {}`", command.name);
        }
        for name in &first {
            assert!(UT.find(&[name]).is_some(), "ut's usage names `ut {name}`, which the tree has not");
        }
        for option in UT.options {
            let named = root.contains(&option.name)
                || read.iter().any(|(path, options)| path.is_empty() && options.iter().any(|o| o == option.name));
            assert!(named, "ut's usage does not name `ut {}`", option.name);
        }
        for option in &root {
            assert!(
                UT.options.iter().any(|known| known.name == *option || known.aliases.contains(option)),
                "ut's usage has `ut {option}`, not in the tree"
            );
        }
        // The commands with no usage of their own are checked against ut's: their options too.
        for name in ["skill", "mcp"] {
            let given: Vec<&str> = read
                .iter()
                .filter(|(path, _)| path.first().map(String::as_str) == Some(name))
                .flat_map(|(_, options)| options.iter().map(String::as_str))
                .collect();
            let known: Vec<&str> =
                UT.find(&[name]).expect("in the tree").options.iter().map(|option| option.name).collect();
            assert_eq!(given, known, "`ut {name}`: its options in ut's usage and in the tree");
        }
    }

    #[test]
    fn the_description_unifyterm_carries_is_this_tree() {
        let carried = include_str!("../../programs/descriptions/ut.json").replace("\r\n", "\n");
        if std::env::var_os("UT_WRITE_DESCRIPTION").is_some() {
            std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../programs/descriptions/ut.json"), opencli_text())
                .expect("written");
            return;
        }
        assert!(
            carried == opencli_text(),
            "crates/programs/descriptions/ut.json is not the tree: run the ut tests once with UT_WRITE_DESCRIPTION=1"
        );
        let read = unifyterm_programs::read(&carried).expect("UnifyTerm reads it");
        assert_eq!(read.left_out, 0, "nothing of it is left out");
    }

    #[test]
    fn the_usage_reader_reads_paths_options_and_lines_that_go_on() {
        let read = read_usage(
            "usage: ut mail [list] [--unread|--all] [-n N]\n                 the conversations\n       ut mail account add NAME [--imap H:P]\n                        [--auth password|oauth2]\n       ut md [--color=always|never|auto] [FILE]\n\n  --cwd    explained below a blank line: not usage",
        );
        assert_eq!(
            read[0],
            (
                vec!["mail".to_owned(), "list".to_owned()],
                vec!["--unread".to_owned(), "--all".to_owned(), "-n".to_owned()]
            )
        );
        assert_eq!(read[1].1, ["--imap", "--auth"], "the line that goes on is the same usage");
        assert_eq!(read[2], (vec!["md".to_owned()], vec!["--color".to_owned()]), "=values are not the option's name");
        assert_eq!(read.len(), 3, "what is explained after a blank line is no usage");
    }
}

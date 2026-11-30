//! What agents sent, where the person lets them send (`agents = "send"`, `docs/plan-plugins.md`
//! section 9): one line of JSON each in `agents-sent.jsonl` in UnifyTerm's data directory. Every
//! `ut mcp` writes there and counts from there, so the hour's most holds however many agents run;
//! the window reads it to say what was sent.
//!
//! One send at a time on the machine (a lock): the count, the sending and the line written are
//! one step, and two agents cannot both take the last one of the hour.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

/// The file in UnifyTerm's data directory.
pub const FILE: &str = "agents-sent.jsonl";
/// What the most is counted over.
pub const HOUR_MS: i64 = 3_600_000;
/// The most an agent may send in an hour, unless the settings say otherwise.
pub const MOST_DEFAULT: u32 = 20;
/// How long a send waits for another's.
const TURN_WAIT: Duration = Duration::from_secs(30);
/// The most characters of what was sent kept in a line.
const WHAT_MOST: usize = 160;

/// One thing an agent sent.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub at_ms: i64,
    /// Whose it was: `plugin:feishu`, `mail:me@example.com`.
    pub owner: String,
    /// The agent, as it named itself to `ut mcp` (`claude-code`).
    pub by: String,
    /// What it was, in a line: the tool, and the start of what it said.
    pub what: String,
}

/// The journal in the data directory `data`.
#[derive(Debug, Clone)]
pub struct Journal {
    path: PathBuf,
}

impl Journal {
    #[must_use]
    pub fn at(data: &Path) -> Self {
        Self { path: data.join(FILE) }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Everything sent, oldest first; a line that cannot be read is passed over.
    #[must_use]
    pub fn all(&self) -> Vec<Sent> {
        std::fs::read_to_string(&self.path)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    /// How many `owner` sent in the hour before `now_ms`.
    #[must_use]
    pub fn in_the_hour(&self, owner: &str, now_ms: i64) -> usize {
        self.all().iter().filter(|sent| sent.owner == owner && now_ms - sent.at_ms < HOUR_MS).count()
    }

    /// Sends with `send` when `owner` has sent fewer than `most` in the hour, and writes it down
    /// (what `send` gives back, said in a line); else why not. One send at a time on the machine.
    pub fn send<T>(
        &self,
        owner: &str,
        by: &str,
        most: u32,
        now: &dyn Fn() -> i64,
        send: impl FnOnce() -> Result<(T, String)>,
    ) -> Result<T> {
        let folder = self.path.parent().context("the journal has no folder")?;
        let _turn = unifyterm_process::Lock::take_within(folder, "agents-sent", TURN_WAIT)
            .context("lock agents-sent.lock")?
            .context("another agent is sending: try again in a moment")?;
        let count = self.in_the_hour(owner, now());
        if count >= usize::try_from(most).unwrap_or(usize::MAX) {
            bail!(
                "{owner} has sent {count} in the last hour, the most the settings allow (agents_most = {most}): \
                 write a draft for the person instead"
            );
        }
        let (done, what) = send()?;
        let what: String = what.replace(['\r', '\n'], " ").chars().take(WHAT_MOST).collect();
        self.write(&Sent { at_ms: now(), owner: owner.to_owned(), by: by.to_owned(), what })?;
        Ok(done)
    }

    fn write(&self, sent: &Sent) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .with_context(|| format!("open {}", self.path.display()))?;
        writeln!(file, "{}", serde_json::to_string(sent)?).with_context(|| format!("write {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn sends_are_counted_by_owner_over_the_hour_and_stop_at_the_most() {
        let folder = tempfile::tempdir().expect("a folder");
        let journal = Journal::at(folder.path());
        let clock = Cell::new(1_000_000_i64);
        let now = || clock.get();
        let send = |n: u32| move || Ok((n, format!("reply {n}\nsecond line")));
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, send(1)).expect("first"), 1);
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, send(2)).expect("second"), 2);
        let third = format!("{:#}", journal.send("plugin:feishu", "claude", 2, &now, send(3)).expect_err("the most"));
        assert!(third.contains("sent 2 in the last hour") && third.contains("agents_most = 2"), "{third}");
        assert_eq!(journal.send("mail:me@example.com", "claude", 2, &now, send(4)).expect("another owner"), 4);
        clock.set(1_000_000 + HOUR_MS);
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, send(5)).expect("an hour on"), 5);
        let all = journal.all();
        assert_eq!(all.len(), 4, "the refused one is not written");
        assert_eq!(all[0].what, "reply 1 second line", "a line each");
        assert_eq!((all[3].owner.as_str(), all[3].by.as_str()), ("plugin:feishu", "claude"));
    }

    #[test]
    fn a_failed_send_is_not_written_and_a_bad_line_is_passed_over() {
        let folder = tempfile::tempdir().expect("a folder");
        let journal = Journal::at(folder.path());
        let now = || 5_i64;
        let failed =
            journal.send("plugin:x", "a", 5, &now, || -> Result<((), String)> { bail!("the service said no") });
        assert!(format!("{:#}", failed.expect_err("failed")).contains("the service said no"));
        assert!(journal.all().is_empty());
        std::fs::write(journal.path(), "not json\n").expect("a bad line");
        journal.send("plugin:x", "a", 5, &now, || Ok(((), "sent".to_owned()))).expect("sent");
        assert_eq!(journal.all().len(), 1, "the bad line passed over");
        assert_eq!(journal.in_the_hour("plugin:x", 5), 1);
        assert_eq!(journal.in_the_hour("plugin:y", 5), 0);
        let long = "x".repeat(500);
        journal.send("plugin:x", "a", 5, &now, || Ok(((), long))).expect("sent");
        assert_eq!(journal.all()[1].what.chars().count(), WHAT_MOST, "what is kept short");
    }
}

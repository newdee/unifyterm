//! What agents sent, where the person lets them send (`agents = "send"`, `docs/plan-plugins.md`
//! section 9): one line of JSON each in `agents-sent.jsonl` in UnifyTerm's data directory. Every
//! `ut mcp` writes there and counts from there, so the hour's most holds however many agents run;
//! the window reads it to say what was sent.
//!
//! The hour's most holds on the machine: under a lock a send is counted and its place kept (a file
//! in `agents-sending`), so two agents cannot both take the last one of the hour. The sending itself
//! is done out of the lock (a plugin's tool may take minutes), then the line is written and the place
//! given up. A place kept by a `ut mcp` that ended mid-send counts until it is an hour old.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

/// The file in UnifyTerm's data directory.
pub const FILE: &str = "agents-sent.jsonl";
/// What the most is counted over.
pub const HOUR_MS: i64 = 3_600_000;
/// The most an agent may send in an hour, unless the settings say otherwise.
pub const MOST_DEFAULT: u32 = 20;
/// How long a send waits for another's count or line.
const TURN_WAIT: Duration = Duration::from_secs(30);
/// The folder beside the journal where the places of sends under way are kept.
pub const SENDING: &str = "agents-sending";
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

/// A send that went wrong in a way that leaves it unknown whether it was sent (the plugin said
/// `maybeSent`): written down, counted, and said to the agent as `why`.
#[derive(Debug)]
pub struct MaybeSent {
    pub why: String,
}

impl std::fmt::Display for MaybeSent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.why)
    }
}

impl std::error::Error for MaybeSent {}

/// A send under way: whose, and since when.
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct Place {
    at_ms: i64,
    owner: String,
}

/// The machine's turn to count or write a send, within [`TURN_WAIT`]; `None`: another kept it.
fn turn(folder: &Path) -> Result<Option<unifyterm_process::Lock>> {
    unifyterm_process::Lock::take_within(folder, "agents-sent", TURN_WAIT).context("lock agents-sent.lock")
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

    /// Sends with `send` when `owner` has sent fewer than `most` in the hour, its sends under way
    /// counted, and writes it down (what `send` gives back, said in a line); else why not. When the
    /// plugin did not answer in time, or said it may have sent ([`MaybeSent`]), it is written down
    /// all the same, `about` and that it may have been sent.
    pub fn send<T>(
        &self,
        owner: &str,
        by: &str,
        most: u32,
        now: &dyn Fn() -> i64,
        about: &str,
        send: impl FnOnce() -> Result<(T, String)>,
    ) -> Result<T> {
        let folder = self.path.parent().context("the journal has no folder")?;
        let place = {
            let _turn = turn(folder)?.context("another agent is sending: try again in a moment")?;
            let at = now();
            let count = self.in_the_hour(owner, at) + self.under_way(owner, at);
            if count >= usize::try_from(most).unwrap_or(usize::MAX) {
                bail!(
                    "{owner} has sent {count} in the last hour, the most the settings allow (agents_most = {most}): \
                     write a draft for the person instead"
                );
            }
            self.keep_place(owner, at)?
        };
        let outcome = send();
        // The line is written however long another takes to count: an append is one write.
        let _turn = turn(folder).ok().flatten();
        let line = |what: String| -> Result<()> {
            let what: String = what.replace(['\r', '\n'], " ").chars().take(WHAT_MOST).collect();
            self.write(&Sent { at_ms: now(), owner: owner.to_owned(), by: by.to_owned(), what })
        };
        let written = match outcome {
            Ok((done, what)) => line(what).map(|()| done),
            Err(error) if error.downcast_ref::<crate::client::NoAnswer>().is_some() => {
                line(format!("{about} (no answer in time: it may have been sent)")).and(Err(error))
            }
            Err(error) => match error.downcast_ref::<MaybeSent>() {
                Some(maybe) => line(format!("{about} ({}: it may have been sent)", maybe.why)).and(Err(error)),
                None => Err(error),
            },
        };
        // Given up once the line is there: never a moment when the send is counted by neither.
        let _ = std::fs::remove_file(&place);
        written
    }

    /// The folder of the places kept for sends under way.
    fn sending(&self) -> PathBuf {
        self.path.with_file_name(SENDING)
    }

    /// How many sends of `owner` are under way at `now_ms`; places an hour old are given up.
    fn under_way(&self, owner: &str, now_ms: i64) -> usize {
        let Ok(places) = std::fs::read_dir(self.sending()) else { return 0 };
        let mut count = 0;
        for place in places.flatten() {
            let kept =
                std::fs::read_to_string(place.path()).ok().and_then(|text| serde_json::from_str::<Place>(&text).ok());
            match kept {
                Some(kept) if now_ms - kept.at_ms < HOUR_MS => count += usize::from(kept.owner == owner),
                // An hour old (its `ut mcp` ended mid-send), or not one: given up.
                _ => drop(std::fs::remove_file(place.path())),
            }
        }
        count
    }

    /// Keeps a place for a send of `owner` begun at `now_ms`: the file that keeps it.
    fn keep_place(&self, owner: &str, now_ms: i64) -> Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let folder = self.sending();
        std::fs::create_dir_all(&folder).with_context(|| format!("make {}", folder.display()))?;
        let name = format!("{now_ms}-{}-{}.json", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = folder.join(name);
        let place = serde_json::to_string(&Place { at_ms: now_ms, owner: owner.to_owned() })?;
        std::fs::write(&path, place).with_context(|| format!("write {}", path.display()))?;
        Ok(path)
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
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, "reply", send(1)).expect("first"), 1);
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, "reply", send(2)).expect("second"), 2);
        let third =
            format!("{:#}", journal.send("plugin:feishu", "claude", 2, &now, "reply", send(3)).expect_err("the most"));
        assert!(third.contains("sent 2 in the last hour") && third.contains("agents_most = 2"), "{third}");
        assert_eq!(journal.send("mail:me@example.com", "claude", 2, &now, "reply", send(4)).expect("another owner"), 4);
        clock.set(1_000_000 + HOUR_MS);
        assert_eq!(journal.send("plugin:feishu", "claude", 2, &now, "reply", send(5)).expect("an hour on"), 5);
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
            journal.send("plugin:x", "a", 5, &now, "x", || -> Result<((), String)> { bail!("the service said no") });
        assert!(format!("{:#}", failed.expect_err("failed")).contains("the service said no"));
        assert!(journal.all().is_empty());
        std::fs::write(journal.path(), "not json\n").expect("a bad line");
        journal.send("plugin:x", "a", 5, &now, "x", || Ok(((), "sent".to_owned()))).expect("sent");
        assert_eq!(journal.all().len(), 1, "the bad line passed over");
        assert_eq!(journal.in_the_hour("plugin:x", 5), 1);
        assert_eq!(journal.in_the_hour("plugin:y", 5), 0);
        let long = "x".repeat(500);
        journal.send("plugin:x", "a", 5, &now, "x", || Ok(((), long))).expect("sent");
        assert_eq!(journal.all()[1].what.chars().count(), WHAT_MOST, "what is kept short");
    }

    /// The places under way, as files.
    fn places(journal: &Journal) -> usize {
        std::fs::read_dir(journal.sending()).map_or(0, Iterator::count)
    }

    #[test]
    fn a_send_under_way_counts_and_does_not_keep_the_others_waiting() {
        let folder = tempfile::tempdir().expect("a folder");
        let journal = Journal::at(folder.path());
        let now = || 1_000_000_i64;
        let inner = journal.clone();
        // While one send is under way (its place kept), another agent counts it and is not kept
        // waiting: the lock is not held during the send.
        let during = journal
            .send("plugin:mcp", "a", 2, &now, "mcp_call", || {
                assert_eq!(places(&inner), 1, "its place is kept");
                let started = std::time::Instant::now();
                let second = inner.send("plugin:mcp", "b", 2, &now, "mcp_call", || Ok(((), "second".to_owned())));
                assert!(started.elapsed() < Duration::from_secs(5), "not kept waiting");
                let third = inner.send("plugin:mcp", "c", 2, &now, "mcp_call", || Ok(((), "third".to_owned())));
                Ok(((second.is_ok(), third.map_err(|error| format!("{error:#}"))), "first".to_owned()))
            })
            .expect("sent");
        assert!(during.0, "the second fits: one sent, one under way");
        assert!(during.1.as_ref().is_err_and(|why| why.contains("sent 2")), "the third does not: {:?}", during.1);
        assert_eq!(places(&journal), 0, "every place given up");
        let whats: Vec<String> = journal.all().into_iter().map(|sent| sent.what).collect();
        assert_eq!(whats, ["second", "first"]);
    }

    #[test]
    fn no_answer_in_time_is_written_as_may_have_been_sent_and_a_left_place_ends_with_the_hour() {
        let folder = tempfile::tempdir().expect("a folder");
        let journal = Journal::at(folder.path());
        let clock = Cell::new(1_000_000_i64);
        let now = || clock.get();
        let late = journal.send("plugin:mcp", "a", 5, &now, "mcp_call: delete_table", || -> Result<((), String)> {
            Err(crate::client::NoAnswer { method: "tool/call", wait: Duration::from_secs(300) }.into())
        });
        assert!(late.is_err(), "the agent is told");
        let all = journal.all();
        assert_eq!(all.len(), 1, "counted: it may have been sent");
        assert_eq!(all[0].what, "mcp_call: delete_table (no answer in time: it may have been sent)");
        // A `ut mcp` that ended mid-send leaves its place: it counts, for an hour.
        journal.keep_place("plugin:mcp", clock.get()).expect("a place");
        assert_eq!(journal.under_way("plugin:mcp", clock.get()), 1);
        assert_eq!(journal.under_way("plugin:other", clock.get()), 0, "another's");
        std::fs::write(journal.sending().join("bad.json"), "not a place").expect("a bad one");
        assert_eq!(journal.under_way("plugin:mcp", clock.get()), 1, "a bad one passed over");
        assert_eq!(places(&journal), 1, "and given up");
        clock.set(1_000_000 + HOUR_MS);
        assert_eq!(journal.under_way("plugin:mcp", clock.get()), 0, "an hour old: given up");
        assert_eq!(places(&journal), 0);
    }
}

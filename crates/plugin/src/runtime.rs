//! A plugin kept running for the window: started, greeted, listened to, and started again when it
//! ends (`docs/plan-plugins.md`: 30 seconds, then twice as long each time, at most 10 minutes),
//! until the window stops it. What happens is told as [`Event`]s, in order, from the plugin's own
//! thread, for the window to show (a count in the tab row, a line at its foot) and to run
//! `on_new` for.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::client::{Client, NoAnswer, Outdated};
use crate::host::{Host, Open};
use crate::manifest::Manifest;
use crate::types::{
    ActionDone, ActionRunParams, EventsList, EventsListParams, FileGetParams, FileGot, InitializeParams, ItemsList,
    ItemsListParams, LogCloseParams, LogOpenParams, LogOpened, PeopleSuggestParams, PeopleSuggested, RowDetails,
    RowGetParams, RowsList, SeriesList, SeriesListParams, SourceDeclineParams, SourceDone, SourcesList,
    SourcesListParams, SpansList, SpansListParams, StatsGetParams, StatsList, Thread, ThreadGetParams,
};
use crate::wire::{
    CloseLog, DeclineSource, GetFile, GetRow, GetStats, GetThread, ListEvents, ListItems, ListRows, ListSeries,
    ListSources, ListSpans, Notice, OpenLog, RunAction, SuggestPeople,
};

/// The first wait after a plugin ends, and the longest.
pub const RESTART_FIRST: Duration = Duration::from_secs(30);
pub const RESTART_MOST: Duration = Duration::from_mins(10);
/// How long an action may take to answer: one that sends reaches a service on the network, and is
/// not taken for stuck while it may still be sending.
pub const ACTION_WAIT: Duration = Duration::from_mins(1);
/// How long a wait for what a plugin says lasts before the stop, and what the window asks, are
/// looked at again.
const LISTEN: Duration = Duration::from_millis(50);

/// A plugin to keep running.
#[derive(Debug, Clone)]
pub struct Spec {
    /// The program and its arguments.
    pub command: Vec<String>,
    /// What it is greeted with.
    pub params: InitializeParams,
    /// The waits before it is started again.
    pub restart: Restart,
    /// How long it may take to answer what the window asks ([`crate::client::CALL_WAIT`]).
    pub answer_within: Duration,
    /// How long it may take to answer an action ([`ACTION_WAIT`]).
    pub act_within: Duration,
    /// Answers what it asks: its secrets, the browser.
    pub host: Host,
}

/// The waits before a plugin that ended is started again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restart {
    pub first: Duration,
    pub most: Duration,
}

impl Default for Restart {
    fn default() -> Self {
        Self { first: RESTART_FIRST, most: RESTART_MOST }
    }
}

/// The wait before the next start: [`Restart::first`], twice as long after each end in a row, at
/// most [`Restart::most`]; back to the first once a plugin has run as long as the first wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backoff {
    restart: Restart,
    next: Duration,
}

impl Backoff {
    #[must_use]
    pub const fn new(restart: Restart) -> Self {
        Self { restart, next: restart.first }
    }

    /// It ended (or did not start): the wait before it is started again.
    pub fn ended(&mut self) -> Duration {
        let now = self.next;
        self.next = (self.next * 2).min(self.restart.most);
        now
    }

    /// It ran for `lasted`: long enough, and the next wait is the first again.
    pub fn ran(&mut self, lasted: Duration) {
        if lasted >= self.restart.first {
            self.next = self.restart.first;
        }
    }
}

/// What the window is told of a plugin, in the order it happens.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Started and greeted: what it offers, and what of it was left out (and why).
    /// The manifest boxed: it is large, and the other events are small.
    Up { manifest: Box<Manifest>, left_out: Vec<String> },
    /// What it said unasked: a count, a new thing, a changed view, how it is.
    Notice(Notice),
    /// A line for UnifyTerm's log: what it wrote on standard error, a line that was no message,
    /// its own `host/log`.
    Log(String),
    /// It is not running: why, and how long until it is started again (`None`: it was stopped).
    Down { why: String, again_in: Option<Duration> },
    /// An address for the system's browser, or a file or folder for the program the system opens it
    /// with: asked just after the person ran an action.
    Open(Open),
}

/// What the window asks of a plugin.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    List(ItemsListParams),
    Thread(ThreadGetParams),
    File(FileGetParams),
    Action(ActionRunParams),
    Events(EventsListParams),
    People(PeopleSuggestParams),
    Rows(ItemsListParams),
    Row(RowGetParams),
    LogOpen(LogOpenParams),
    LogClose(LogCloseParams),
    Series(SeriesListParams),
    /// The line of numbers over a view (0.25).
    Stats(StatsGetParams),
    /// A timeline's rows (0.26).
    Spans(SpansListParams),
    /// A sources view's entries (0.21).
    Sources(SourcesListParams),
    /// An entry added or changed: its secret fields kept first (`entries`).
    SourceSave(crate::entries::Edit),
    /// An entry removed, and the secrets its fields named.
    SourceRemove {
        view: String,
        id: String,
        secrets: Vec<String>,
    },
    /// An agent's proposal the person did not take (0.22).
    SourceDecline(SourceDeclineParams),
}

/// The plugin's answer to an [`Ask`] of the same kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    List(ItemsList),
    Thread(Thread),
    File(FileGot),
    Action(ActionDone),
    Events(EventsList),
    People(PeopleSuggested),
    Rows(RowsList),
    Row(RowDetails),
    LogOpened(LogOpened),
    LogClosed,
    Series(SeriesList),
    Stats(StatsList),
    Spans(SpansList),
    Sources(SourcesList),
    SourceSaved(crate::entries::Saved),
    SourceRemoved(SourceDone),
    SourceDeclined(SourceDone),
}

/// An [`Ask`], and where its answer goes: the answer, or why there is none.
#[derive(Debug)]
pub struct Request {
    pub ask: Ask,
    pub reply: Sender<Result<Answer, String>>,
}

/// Ends the running of a plugin, and any wait before its next start, at once.
#[derive(Debug, Default)]
pub struct Stop {
    stopped: Mutex<bool>,
    woken: Condvar,
}

impl Stop {
    pub fn stop(&self) {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.woken.notify_all();
    }

    #[must_use]
    pub fn stopped(&self) -> bool {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits `wait`, or less when stopped; whether it was stopped.
    pub fn wait(&self, wait: Duration) -> bool {
        let stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
        let (stopped, _) =
            self.woken.wait_timeout_while(stopped, wait, |stopped| !*stopped).unwrap_or_else(PoisonError::into_inner);
        *stopped
    }
}

/// Keeps the plugin of `spec` running until `stop`, telling `tell` what happens and answering
/// what comes on `asks`, one at a time. A plugin that does not answer in time is taken as stuck: it
/// is ended and started again. While none runs, an ask is answered at once with why. Blocks: the
/// window gives it a thread of its own.
pub fn run(spec: &Spec, stop: &Stop, asks: &Receiver<Request>, tell: &mut dyn FnMut(Event)) {
    let mut backoff = Backoff::new(spec.restart);
    while !stop.stopped() {
        let why = match Client::start(&spec.command, &spec.params, spec.host.clone()) {
            Ok((client, left_out)) => {
                tell(Event::Up { manifest: Box::new(client.manifest.clone()), left_out });
                // How long it was up, from its hello on: a slow start is no good run.
                let up = Instant::now();
                let ran = listen(client, spec, stop, asks, tell);
                backoff.ran(up.elapsed());
                match ran {
                    Ran::Stopped => {
                        tell(Event::Down { why: "stopped".into(), again_in: None });
                        return;
                    }
                    Ran::Ended => "it ended".to_owned(),
                    Ran::Stuck(why) => why,
                }
            }
            // One that does not know what it was started for is not started again: the person
            // updates it first (`plugin/start` asks again).
            Err(error) if error.downcast_ref::<Outdated>().is_some() => {
                tell(Event::Down { why: format!("{error:#}"), again_in: None });
                return;
            }
            Err(error) => format!("{error:#}"),
        };
        let wait = backoff.ended();
        tell(Event::Down { why: why.clone(), again_in: Some(wait) });
        if wait_down(stop, wait, asks, &why) {
            tell(Event::Down { why: "stopped".into(), again_in: None });
            return;
        }
    }
}

/// Waits `wait` before the next start, answering what is asked meanwhile with why none runs;
/// whether it was stopped.
fn wait_down(stop: &Stop, wait: Duration, asks: &Receiver<Request>, why: &str) -> bool {
    let until = Instant::now() + wait;
    loop {
        while let Ok(request) = asks.try_recv() {
            let _ = request.reply.send(Err(format!("not running: {why}")));
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        if stop.wait(left.min(LISTEN * 4)) {
            return true;
        }
    }
}

/// Asks the running plugin `ask`, waiting at most `within`.
fn ask(client: &mut Client, host: &Host, ask: Ask, within: Duration) -> anyhow::Result<Answer> {
    Ok(match ask {
        Ask::List(params) => Answer::List(client.call_waiting::<ListItems>(&params, within)?),
        Ask::Thread(params) => Answer::Thread(client.call_waiting::<GetThread>(&params, within)?),
        Ask::File(params) => Answer::File(client.call_waiting::<GetFile>(&params, within)?),
        Ask::Action(params) => Answer::Action(client.call_waiting::<RunAction>(&params, within)?),
        Ask::Events(params) => Answer::Events(client.call_waiting::<ListEvents>(&params, within)?),
        Ask::People(params) => Answer::People(client.call_waiting::<SuggestPeople>(&params, within)?),
        Ask::Rows(params) => Answer::Rows(client.call_waiting::<ListRows>(&params, within)?),
        Ask::Row(params) => Answer::Row(client.call_waiting::<GetRow>(&params, within)?),
        Ask::LogOpen(params) => Answer::LogOpened(client.call_waiting::<OpenLog>(&params, within)?),
        Ask::Series(params) => Answer::Series(client.call_waiting::<ListSeries>(&params, within)?),
        Ask::Stats(params) => Answer::Stats(client.call_waiting::<GetStats>(&params, within)?),
        Ask::Spans(params) => Answer::Spans(client.call_waiting::<ListSpans>(&params, within)?),
        Ask::LogClose(params) => {
            client.call_waiting::<CloseLog>(&params, within)?;
            Answer::LogClosed
        }
        Ask::Sources(params) => Answer::Sources(client.call_waiting::<ListSources>(&params, within)?),
        Ask::SourceSave(edit) => Answer::SourceSaved(crate::entries::save(client, host, edit, within)?),
        Ask::SourceDecline(params) => Answer::SourceDeclined(client.call_waiting::<DeclineSource>(&params, within)?),
        Ask::SourceRemove { view, id, secrets } => {
            Answer::SourceRemoved(crate::entries::remove(client, host, (view, id), &secrets, within)?)
        }
    })
}

/// How a run of a plugin came to its end.
enum Ran {
    Stopped,
    Ended,
    /// It did not answer in time: why.
    Stuck(String),
}

/// Passes on what the running plugin says until it ends or is stopped (then it is asked to end).
fn listen(mut client: Client, spec: &Spec, stop: &Stop, asks: &Receiver<Request>, tell: &mut dyn FnMut(Event)) -> Ran {
    loop {
        while let Ok(request) = asks.try_recv() {
            if matches!(request.ask, Ask::Action(_)) {
                // The person ran one of its actions: it may open the browser for a moment.
                spec.host.acted();
            }
            // An entry added or changed may be read by the plugin first (a feed fetched): as long as an action.
            let slow = matches!(request.ask, Ask::Action(_) | Ask::SourceSave(_) | Ask::SourceRemove { .. });
            let within = if slow { spec.act_within } else { spec.answer_within };
            let asked = ask(&mut client, &spec.host, request.ask, within);
            for open in spec.host.opens() {
                tell(Event::Open(open));
            }
            match asked {
                Ok(answer) => {
                    let _ = request.reply.send(Ok(answer));
                }
                Err(error) => {
                    let stuck = error.downcast_ref::<NoAnswer>().is_some();
                    // A refusal is shown as the plugin wrote it, for the person.
                    let mut said = format!("{:#}", crate::client::as_written(error));
                    if slow && stuck {
                        // It may have done it (sent the message) and not said so: the person looks first.
                        said.push_str(": it may have been done all the same; look before doing it again");
                    }
                    let _ = request.reply.send(Err(said.clone()));
                    // Stuck, or no longer reading: what it was asked waits in vain; it is ended.
                    if stuck {
                        drop(client);
                        return Ran::Stuck(said);
                    }
                }
            }
        }
        for notice in client.notices(LISTEN) {
            match notice {
                Notice::Log(log) => tell(Event::Log(log.text)),
                other => tell(Event::Notice(other)),
            }
        }
        for line in client.said() {
            tell(Event::Log(line));
        }
        for open in spec.host.opens() {
            tell(Event::Open(open));
        }
        if stop.stopped() {
            client.shutdown();
            return Ran::Stopped;
        }
        if client.ended() {
            // What it said last, before it ended, is passed on too.
            for line in client.said() {
                tell(Event::Log(line));
            }
            return Ran::Ended;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_to_the_most_and_is_the_first_again_after_a_good_run() {
        let mut backoff = Backoff::new(Restart::default());
        let waits: Vec<u64> = (0..7).map(|_| backoff.ended().as_secs()).collect();
        assert_eq!(waits, [30, 60, 120, 240, 480, 600, 600], "as the mail's sync waits");
        backoff.ran(Duration::from_secs(29));
        assert_eq!(backoff.ended().as_secs(), 600, "a short run is no good run");
        backoff.ran(RESTART_FIRST);
        assert_eq!(backoff.ended().as_secs(), 30, "a run as long as the first wait: back to it");
    }

    #[test]
    fn a_stop_ends_a_wait_at_once() {
        let stop = std::sync::Arc::new(Stop::default());
        let other = std::sync::Arc::clone(&stop);
        let started = Instant::now();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            other.stop();
        });
        assert!(stop.wait(Duration::from_secs(30)), "stopped");
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        stopper.join().expect("the stopper");
        assert!(stop.wait(Duration::from_secs(30)) && stop.stopped(), "and stays stopped");
    }
}

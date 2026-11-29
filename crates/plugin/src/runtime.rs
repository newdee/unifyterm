//! A plugin kept running for the window: started, greeted, listened to, and started again when it
//! ends (`docs/plan-plugins.md`: 30 seconds, then twice as long each time, at most 10 minutes),
//! until the window stops it. What happens is told as [`Event`]s, in order, from the plugin's own
//! thread, for the window to show (a count in the tab row, a line at its foot) and to run
//! `on_new` for.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::client::Client;
use crate::manifest::Manifest;
use crate::types::InitializeParams;
use crate::wire::Notice;

/// The first wait after a plugin ends, and the longest.
pub const RESTART_FIRST: Duration = Duration::from_secs(30);
pub const RESTART_MOST: Duration = Duration::from_mins(10);
/// How long a wait for what a plugin says lasts before the stop is looked at again.
const LISTEN: Duration = Duration::from_millis(200);

/// A plugin to keep running.
#[derive(Debug, Clone)]
pub struct Spec {
    /// The program and its arguments.
    pub command: Vec<String>,
    /// What it is greeted with.
    pub params: InitializeParams,
    /// The waits before it is started again.
    pub restart: Restart,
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
    Up { manifest: Manifest, left_out: Vec<String> },
    /// What it said unasked: a count, a new thing, a changed view, how it is.
    Notice(Notice),
    /// A line for UnifyTerm's log: what it wrote on standard error, a line that was no message,
    /// its own `host/log`.
    Log(String),
    /// It is not running: why, and how long until it is started again (`None`: it was stopped).
    Down { why: String, again_in: Option<Duration> },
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

/// Keeps the plugin of `spec` running until `stop`, telling `tell` what happens. Blocks: the
/// window gives it a thread of its own.
pub fn run(spec: &Spec, stop: &Stop, tell: &mut dyn FnMut(Event)) {
    let mut backoff = Backoff::new(spec.restart);
    while !stop.stopped() {
        let why = match Client::start(&spec.command, &spec.params) {
            Ok((client, left_out)) => {
                tell(Event::Up { manifest: client.manifest.clone(), left_out });
                // How long it was up, from its hello on: a slow start is no good run.
                let up = Instant::now();
                let ran = listen(client, stop, tell);
                backoff.ran(up.elapsed());
                match ran {
                    Ran::Stopped => {
                        tell(Event::Down { why: "stopped".into(), again_in: None });
                        return;
                    }
                    Ran::Ended => "it ended".to_owned(),
                }
            }
            Err(error) => format!("{error:#}"),
        };
        let wait = backoff.ended();
        tell(Event::Down { why, again_in: Some(wait) });
        if stop.wait(wait) {
            tell(Event::Down { why: "stopped".into(), again_in: None });
            return;
        }
    }
}

/// How a run of a plugin came to its end.
enum Ran {
    Stopped,
    Ended,
}

/// Passes on what the running plugin says until it ends or is stopped (then it is asked to end).
fn listen(mut client: Client, stop: &Stop, tell: &mut dyn FnMut(Event)) -> Ran {
    loop {
        for notice in client.notices(LISTEN) {
            match notice {
                Notice::Log(log) => tell(Event::Log(log.text)),
                other => tell(Event::Notice(other)),
            }
        }
        for line in client.said() {
            tell(Event::Log(line));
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

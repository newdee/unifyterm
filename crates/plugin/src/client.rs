//! UnifyTerm's side of a plugin: starts its program, says hello, asks and waits for the answer,
//! keeps what it says unasked, and ends it. Blocking, with a thread that writes to the plugin (so
//! that one which reads nothing makes a call time out, not hang), one that reads its lines and
//! one that reads what it writes on standard error. `ut plugin` uses it as it is; the window is
//! to use it from a thread of its own (step 3 of `docs/plan-plugins.md`).
//!
//! What a plugin sends is not trusted to be right: a line too long is not read (and not kept), a
//! line that is no message is said and passed over, a plugin that ends or does not answer in
//! time is an error to show, never a hang.

use std::io::{BufReader, Write as _};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use unifyterm_process::Started;

use crate::host::Host;
use crate::manifest::Manifest;
use crate::types::{InitializeParams, StartedFor};
use crate::wire::{self, Call, Incoming, Initialize, LINE_MOST, Notice, Shutdown};

/// How long the plugin may take to answer `initialize`.
pub const HELLO_WAIT: Duration = Duration::from_secs(10);
/// How long it may take to answer any other call.
pub const CALL_WAIT: Duration = Duration::from_secs(10);
/// How long a plugin has to end after `shutdown` before it is ended.
pub const END_WAIT: Duration = Duration::from_secs(2);

/// A call the plugin did not answer in time: it may be stuck, and is started again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoAnswer {
    pub method: &'static str,
    pub wait: Duration,
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the plugin did not answer {} within {:?}", self.method, self.wait)
    }
}

impl std::error::Error for NoAnswer {}

/// A plugin started for keepane's web page that did not say back it knows what that is
/// (`startedFor: "web"` in its hello): run so, it would show nothing and write the window's files.
/// It is ended, and not started again until asked: the person updates it first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outdated {
    pub name: String,
}

impl std::fmt::Display for Outdated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} does not know the web page (it did not say startedFor \"web\"): update it", self.name)
    }
}

impl std::error::Error for Outdated {}

/// A call the plugin answered with an error: its reason (`message`), which a form shows as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub method: &'static str,
    pub code: i64,
    pub message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the plugin refused {}: {} ({})", self.method, self.message, self.code)
    }
}

impl std::error::Error for Refused {}

/// An error as the person or an agent is told it: a refusal as the plugin wrote it (a form shows it,
/// an agent corrects itself by it), anything else as it is.
#[must_use]
pub fn as_written(error: anyhow::Error) -> anyhow::Error {
    match error.downcast::<Refused>() {
        Ok(refused) => anyhow::anyhow!(refused.message),
        Err(error) => error,
    }
}

/// What came from the plugin's side, in the order it came.
#[derive(Debug)]
enum Event {
    Message(Incoming),
    /// A line that is not a message (or too long), as said.
    Unreadable(String),
    /// A line of its standard error.
    Said(String),
    /// Its standard output closed: it ended, or will.
    Ended,
}

/// A started plugin's pipes: lines to write to it, what it says, and whether its notices are wanted.
type Pipes = (Sender<String>, Receiver<Event>, Arc<AtomicBool>);

/// A plugin started and greeted.
#[derive(Debug)]
pub struct Client {
    /// Its program, stopped with what it started.
    started: Started,
    /// Lines for the thread that writes them to the plugin; none once it is being ended (its
    /// standard input then closes).
    to_plugin: Option<Sender<String>>,
    events: Receiver<Event>,
    next_id: u64,
    /// What it offers, as checked ([`Manifest::check`]).
    pub manifest: Manifest,
    notices: Vec<Notice>,
    /// Whether its notices are wanted (the window's are; `ut mcp`'s, a tool's only, are not): the
    /// thread that reads it passes over those not wanted, so that none wait unread.
    wanted: Arc<AtomicBool>,
    said: Vec<String>,
    ended: bool,
    /// Answers what the plugin asks: its secrets, the browser.
    host: Host,
}

impl Client {
    /// Starts `command` (a program and its arguments, run as it is: no shell between), greets it
    /// with `params`, and checks what it offers; `host` answers what it asks. Also gives what of
    /// it was left out, and why.
    pub fn start(command: &[String], params: &InitializeParams, host: Host) -> Result<(Self, Vec<String>)> {
        let Some((program, arguments)) = command.split_first() else { bail!("no program to start") };
        // Found as the person's shell finds it (UnifyTerm opened from the Dock has a short PATH),
        // with no console window, and stopped with what it starts.
        let Some(place) = unifyterm_process::place(program) else {
            bail!("start {program}: program not found, in this PATH or the login shell's");
        };
        let mut launch = place.command();
        launch.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut started = unifyterm_process::spawn(&mut launch).with_context(|| format!("start {program}"))?;
        match Self::pipes(&mut started.child) {
            Ok((to_plugin, events, wanted)) => Self::greet(started, (to_plugin, events, wanted), program, params, host),
            Err(error) => {
                // Not left running with no one to end it.
                started.stop();
                Err(error)
            }
        }
    }

    /// Takes the started plugin's pipes and sets a thread to write to it and two to read it.
    fn pipes(child: &mut Child) -> Result<Pipes> {
        let mut stdin = child.stdin.take().context("the plugin's standard input")?;
        let stdout = child.stdout.take().context("the plugin's standard output")?;
        let stderr = child.stderr.take().context("the plugin's standard error")?;
        let (to_plugin, lines_in) = mpsc::channel::<String>();
        std::thread::Builder::new()
            .name("plugin-in".into())
            .spawn(move || {
                for line in lines_in {
                    if writeln!(stdin, "{line}").and_then(|()| stdin.flush()).is_err() {
                        break;
                    }
                }
            })
            .context("a thread to write to the plugin")?;
        let (send, events) = mpsc::channel();
        let lines = send.clone();
        let wanted = Arc::new(AtomicBool::new(true));
        let reader_wants = Arc::clone(&wanted);
        std::thread::Builder::new()
            .name("plugin-out".into())
            .spawn(move || read_lines(stdout, &lines, &reader_wants))
            .context("a thread to read the plugin")?;
        std::thread::Builder::new()
            .name("plugin-err".into())
            .spawn(move || {
                for line in wire::lines(BufReader::new(stderr)) {
                    let line = match line {
                        wire::Line::Text(text) => text,
                        wire::Line::TooLong => format!("a line of more than {LINE_MOST} bytes on its standard error"),
                    };
                    if send.send(Event::Said(line)).is_err() {
                        break;
                    }
                }
            })
            .context("a thread to read the plugin's errors")?;
        Ok((to_plugin, events, wanted))
    }

    /// Says hello to the started plugin and checks what it offers.
    fn greet(
        started: Started,
        (to_plugin, events, wanted): Pipes,
        program: &str,
        params: &InitializeParams,
        host: Host,
    ) -> Result<(Self, Vec<String>)> {
        let mut client = Self {
            started,
            to_plugin: Some(to_plugin),
            events,
            next_id: 0,
            manifest: Manifest::default(),
            notices: Vec::new(),
            wanted,
            said: Vec::new(),
            ended: false,
            host,
        };
        let offered = match client.call_waiting::<Initialize>(params, HELLO_WAIT) {
            Ok(offered) => offered,
            Err(error) => {
                // It did not say hello: there is nothing to ask it, it is ended.
                client.kill();
                return Err(error.context(format!("{program} did not say hello")));
            }
        };
        match offered.check() {
            Ok((manifest, _))
                if params.started_for == StartedFor::Web && manifest.started_for != Some(StartedFor::Web) =>
            {
                client.shutdown();
                Err(Outdated { name: manifest.name }.into())
            }
            Ok((manifest, left_out)) => {
                client.manifest = manifest;
                Ok((client, left_out))
            }
            Err(error) => {
                // It answers but is not used: it is asked to end, as when it is done with.
                client.shutdown();
                Err(error)
            }
        }
    }

    /// Asks `C` and waits for the answer (at most [`CALL_WAIT`]).
    pub fn call<C: Call>(&mut self, params: &C::Params) -> Result<C::Answer> {
        self.call_waiting::<C>(params, CALL_WAIT)
    }

    /// Asks `C` and waits at most `wait` for the answer.
    pub fn call_waiting<C: Call>(&mut self, params: &C::Params, wait: Duration) -> Result<C::Answer> {
        if self.ended {
            bail!("the plugin has ended");
        }
        self.next_id += 1;
        let id = self.next_id;
        let line = wire::request::<C>(id, params)?;
        if !self.write(line) {
            self.ended = true;
            bail!("the plugin no longer reads what it is sent");
        }
        let mut until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(Event::Message(Incoming::Response { id: answered, outcome })) if answered == id => {
                    return match outcome {
                        Ok(result) => wire::answer::<C>(result),
                        Err(error) => {
                            Err(Refused { method: C::METHOD, code: error.code, message: error.message }.into())
                        }
                    };
                }
                // The time UnifyTerm takes to answer what the plugin asks (the person asked whether
                // to go on, for up to two minutes) is not the plugin's.
                Ok(event @ Event::Message(Incoming::Request { .. })) => {
                    let began = Instant::now();
                    self.keep(event);
                    until += began.elapsed();
                }
                Ok(event) => self.keep(event),
                Err(RecvTimeoutError::Timeout) => return Err(NoAnswer { method: C::METHOD, wait }.into()),
                Err(RecvTimeoutError::Disconnected) => {
                    self.ended = true;
                    bail!("the plugin ended before it answered {}", C::METHOD);
                }
            }
            if self.ended {
                bail!("the plugin ended before it answered {}", C::METHOD);
            }
        }
    }

    /// Gives `line` to the thread that writes to the plugin, at once; false when that has ended.
    fn write(&self, line: String) -> bool {
        self.to_plugin.as_ref().is_some_and(|to_plugin| to_plugin.send(line).is_ok())
    }

    /// Keeps what came that is not the answer waited for: a notice, a line said, a request.
    fn keep(&mut self, event: Event) {
        match event {
            Event::Message(Incoming::Notification { method, params }) => match Notice::parse(&method, params) {
                Ok(Notice::ManifestChanged(offered)) => self.take_manifest(*offered),
                Ok(notice) if self.wanted.load(Ordering::Relaxed) => self.notices.push(notice),
                Ok(_) => {}
                Err(error) => self.said.push(format!("{error:#}")),
            },
            // Its secrets, the browser: answered at once, also while it is waited for (it may need
            // its token to answer).
            Event::Message(Incoming::Request { id, method, params }) => {
                let line = match self.host.serve(&method, params) {
                    Ok(result) => wire::response(&id, &result),
                    Err(error) => wire::error_response(&id, error.code, &error.message),
                };
                if let Ok(line) = line {
                    self.write(line);
                }
            }
            // An answer to a request given up on: too late.
            Event::Message(Incoming::Response { .. }) => {}
            Event::Unreadable(why) | Event::Said(why) => self.said.push(why),
            Event::Ended => self.ended = true,
        }
    }

    /// What the plugin offers now, said while it runs (`manifest/changed`): checked as its hello was,
    /// it is what the plugin offers from now on, and passed on (as checked) with the notices; what
    /// of it was left out is said. One that names another plugin, or that does not hold to the
    /// rules, is not taken: the one before stays.
    fn take_manifest(&mut self, offered: Manifest) {
        if offered.name != self.manifest.name {
            self.said.push(format!(
                "manifest/changed names {:?}, not {:?}: a plugin's name stays while it runs; not taken",
                offered.name, self.manifest.name
            ));
            return;
        }
        match offered.check() {
            Ok((manifest, left_out)) => {
                for why in left_out {
                    self.said.push(format!("manifest/changed: left out: {why}"));
                }
                self.manifest = manifest.clone();
                self.notices.push(Notice::ManifestChanged(Box::new(manifest)));
            }
            Err(error) => self.said.push(format!("manifest/changed not taken: {error:#}")),
        }
    }

    /// Its notices are not wanted from now on (`ut mcp` uses a plugin's tools only, and never asks
    /// for them): they are passed over as they come, those kept are let go. A changed manifest is
    /// still taken (its tools may have changed).
    pub fn notices_unwanted(&mut self) {
        self.wanted.store(false, Ordering::Relaxed);
        self.notices.clear();
    }

    /// What the plugin said unasked since the last time, waiting at most `wait` for the first.
    pub fn notices(&mut self, wait: Duration) -> Vec<Notice> {
        let until = Instant::now() + wait;
        while self.notices.is_empty() && !self.ended {
            let left = until.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left) {
                Ok(event) => self.keep(event),
                Err(_) => break,
            }
        }
        while let Ok(event) = self.events.try_recv() {
            self.keep(event);
        }
        std::mem::take(&mut self.notices)
    }

    /// Lines it wrote on standard error, and lines that were no message, since the last time.
    pub fn said(&mut self) -> Vec<String> {
        while let Ok(event) = self.events.try_recv() {
            self.keep(event);
        }
        std::mem::take(&mut self.said)
    }

    /// Whether it has ended.
    pub fn ended(&mut self) -> bool {
        while let Ok(event) = self.events.try_recv() {
            self.keep(event);
        }
        self.ended || matches!(self.started.child.try_wait(), Ok(Some(_)))
    }

    /// Asks it to end, gives it [`END_WAIT`] in all, and ends it if it has not. Its answer is not
    /// waited for: that it ends is the answer.
    pub fn shutdown(mut self) {
        if !self.ended {
            self.next_id += 1;
            if let Ok(line) = wire::request::<Shutdown>(self.next_id, &()) {
                self.write(line);
            }
        }
        self.end();
    }

    fn end(&mut self) {
        // Its standard input closes once what was given is written: one that reads until then ends.
        self.to_plugin = None;
        let until = Instant::now() + END_WAIT;
        while Instant::now() < until {
            if matches!(self.started.child.try_wait(), Ok(Some(_))) {
                self.ended = true;
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.kill();
    }

    /// Ends it now, with what it started. Only while it runs: once it has ended its number may be
    /// another program's.
    fn kill(&mut self) {
        if !matches!(self.started.child.try_wait(), Ok(Some(_))) {
            self.started.stop();
        }
        self.ended = true;
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Never left running when UnifyTerm no longer has it.
        if !matches!(self.started.child.try_wait(), Ok(Some(_))) {
            self.started.stop();
        }
    }
}

/// Reads the plugin's lines, each at most [`LINE_MOST`] (more is not kept: the rest of such a
/// line is passed over), and sends each as a message or as why it is none.
fn read_lines(stdout: impl std::io::Read, send: &mpsc::Sender<Event>, wanted: &AtomicBool) {
    for line in wire::lines(BufReader::new(stdout)) {
        let event = match line {
            wire::Line::TooLong => Event::Unreadable(format!("a line of more than {LINE_MOST} bytes: not read")),
            wire::Line::Text(text) if text.trim().is_empty() => continue,
            wire::Line::Text(text) => match wire::decode(&text) {
                // A notice not wanted is passed over here, so that none wait unread; a changed
                // manifest is still taken.
                Ok(Incoming::Notification { method, .. })
                    if !wanted.load(Ordering::Relaxed) && method != "manifest/changed" =>
                {
                    continue;
                }
                Ok(message) => Event::Message(message),
                Err(error) => Event::Unreadable(format!("{error:#}")),
            },
        };
        if send.send(event).is_err() {
            return;
        }
    }
    let _ = send.send(Event::Ended);
}

/// What a plugin is, from a look at it: its manifest as UnifyTerm uses it, what was left out of it,
/// what it wrote on its standard error, and how long its hello took.
#[derive(Debug, Clone)]
pub struct Looked {
    pub manifest: Manifest,
    pub left_out: Vec<String>,
    pub said: Vec<String>,
    pub millis: u128,
}

/// Starts `command`, greets it with `params`, and ends it; `host` answers what it asks meanwhile
/// (its secrets). For `ut plugin check` and add, and the window's plugins' panel.
pub fn look(command: &[String], params: &InitializeParams, host: Host) -> Result<Looked> {
    let started = std::time::Instant::now();
    let (mut client, left_out) = Client::start(command, params, host)?;
    let millis = started.elapsed().as_millis();
    let said = client.said();
    let manifest = client.manifest.clone();
    client.shutdown();
    Ok(Looked { manifest, left_out, said, millis })
}

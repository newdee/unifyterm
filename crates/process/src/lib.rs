//! Starting a program from UnifyTerm's window as the person would: found where their login shell
//! finds it, with no console window, and stopped with everything it started.
//!
//! UnifyTerm opened from the Dock or a launcher has the system's short `PATH` (macOS, Linux
//! desktops), without Homebrew's or the person's own directories. A program the settings name
//! (`keepane`, `pass`, an agent's command line, a plugin) is then not found, one that is a script
//! does not find the `node` or `python` it runs with, and a plugin does not find the `gh` it
//! runs. So a program is looked for in the login shell's `PATH` too, and every program found
//! runs with the person's `PATH` ([`person_path`]: the login shell's), however it was found: by
//! its full path, as a plugin installed from a source is named, too ([`place`]). Windows has one
//! `PATH` for programs however they are started.
//!
//! Every program started from the window this way: an agent's command line and the agents list,
//! `mail.on_new`, `password_command`, plugins. Also here: the machine's [`Lock`], so that of the
//! windows open one runs a mailbox's sync or a plugin.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long the person's login shell gets to say its `PATH`.
pub const SHELL_WAIT: Duration = Duration::from_secs(5);
/// How often a program waited for is looked at.
const LOOK: Duration = Duration::from_millis(50);

/// Where a program is, and the `PATH` it is to run with when that is not this process's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub program: PathBuf,
    /// The person's `PATH` ([`person_path`]), when it is not this process's own: what the program
    /// starts (the `node` of a script, the `gh` of a plugin) is found as their shell finds it.
    pub path: Option<OsString>,
}

impl Place {
    /// A command for the program, with the `PATH` it is to run with and what every program
    /// started is given ([`give_children`]).
    #[must_use]
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        for (name, value) in FOR_CHILDREN.get().into_iter().flatten() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command
    }
}

/// A variable a program started is given (`Some`), or is not given though this process has it.
pub type Given = (OsString, Option<OsString>);

/// The variables every program started through [`Place::command`] is given, set once.
static FOR_CHILDREN: std::sync::OnceLock<Vec<Given>> = std::sync::OnceLock::new();

/// Gives every program started after this through [`Place::command`] (a plugin, an agent, a
/// command it runs) `variables` over this process's own: the settings file the window reads,
/// so that a `ut` they run reads it too. Set once, as the window starts; a second call is
/// refused and given back.
///
/// # Errors
/// The variables, when they were set before.
pub fn give_children(variables: Vec<Given>) -> Result<(), Vec<Given>> {
    FOR_CHILDREN.set(variables)
}

/// Where `program` is: as named when the name is a path, else in the person's `PATH`
/// ([`person_path`]: the login shell's, then this process's own), the one it then runs with: the
/// program found is the one their shell finds (`python3` is Homebrew's, not the system's). `None`
/// when it is in none of them.
#[must_use]
pub fn place(program: &str) -> Option<Place> {
    let path = person_path();
    found(program, path.as_deref()).map(|program| Place { program, path })
}

/// Where `program` is, as [`place`] looks, with `person` the person's `PATH` when it is not this
/// process's own.
fn found(program: &str, person: Option<&OsStr>) -> Option<PathBuf> {
    if program.trim().is_empty() {
        return None;
    }
    if program.contains(['/', '\\']) {
        return with_extensions(Path::new(program));
    }
    let own = std::env::var_os("PATH").unwrap_or_default();
    find_in(program, person.unwrap_or(&own)).or_else(|| beside_this_program(program))
}

/// The `PATH` a program started from the window runs with, asked once: the login shell's, then
/// the directories of this process's own it does not have. `None` when that is this process's
/// own (Windows, a window started from a shell, a login shell that did not answer).
#[must_use]
pub fn person_path() -> Option<OsString> {
    static PATH: std::sync::OnceLock<Option<OsString>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let own = std::env::var_os("PATH").unwrap_or_default();
        login_path().and_then(|login| joined(&login, &own)).filter(|joined| *joined != own)
    })
    .clone()
}

/// The directories of `login`, then those of `own` it does not have, each once, in order. `None`
/// when they cannot be joined (a directory with the separator in its name).
fn joined(login: &OsStr, own: &OsStr) -> Option<OsString> {
    let mut directories: Vec<PathBuf> = Vec::new();
    for directory in std::env::split_paths(login).chain(std::env::split_paths(own)) {
        if !directory.as_os_str().is_empty() && !directories.contains(&directory) {
            directories.push(directory);
        }
    }
    std::env::join_paths(directories).ok()
}

/// On Windows, `program` in this program's own folder, where Windows itself looks first (and
/// where `ut` is, beside `unifyterm.exe`).
fn beside_this_program(program: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    with_extensions(&folder.join(program))
}

/// The first file called `program` in the directories of `path`. On Windows a program is named
/// without its extension: the extensions of `PATHEXT` are tried in order, so `pi` finds `pi.cmd`.
#[must_use]
pub fn find_in(program: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|directory| !directory.as_os_str().is_empty())
        .find_map(|directory| with_extensions(&directory.join(program)))
}

/// `file` when it is one; on Windows also `file` with each extension of `PATHEXT`, the name as it
/// is first (it may have its extension already).
fn with_extensions(file: &Path) -> Option<PathBuf> {
    if file.is_file() {
        return Some(file.to_owned());
    }
    if !cfg!(windows) {
        return None;
    }
    let known = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    known
        .split(';')
        .filter(|extension| !extension.is_empty())
        .map(|extension| {
            let mut named = file.as_os_str().to_owned();
            named.push(extension);
            PathBuf::from(named)
        })
        .find(|named| named.is_file())
}

/// The `PATH` the person's login shell has, asked once ([`login_path_of`] with `$SHELL`).
#[must_use]
pub fn login_path() -> Option<OsString> {
    static PATH: std::sync::OnceLock<Option<OsString>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var("SHELL").ok().and_then(|shell| login_path_of(&shell))).clone()
}

/// The `PATH` `shell` has when started as a login shell: `shell -l -c 'printenv PATH'` (bash,
/// zsh and fish all take these arguments), within [`SHELL_WAIT`]. `None` on Windows.
#[must_use]
pub fn login_path_of(shell: &str) -> Option<OsString> {
    if cfg!(windows) {
        return None;
    }
    let mut asked = Command::new(shell);
    asked.args(["-l", "-c", "printenv PATH"]);
    let unused = "programs started from the window are found in UnifyTerm's own PATH";
    let said = match output_within(asked, SHELL_WAIT) {
        Ok(said) => said,
        Err(why) => {
            log::warn!("PATH: the login shell {shell} {}: {unused}", why.words(SHELL_WAIT));
            return None;
        }
    };
    // A profile file may print lines of its own: the path is the last line that is one.
    let path =
        String::from_utf8_lossy(&said).lines().map(str::trim).rfind(|line| line.starts_with('/')).map(OsString::from);
    if path.is_none() {
        log::warn!("PATH: the login shell {shell} printed no PATH: {unused}");
    }
    path
}

/// Why a command gave nothing ([`output_within`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unsaid {
    /// It could not be started.
    NotStarted,
    /// It ended with a failure.
    Failed,
    /// It did not end in time, and was stopped.
    TooSlow,
}

impl Unsaid {
    /// Said in the log, after the program's name; `wait`: the time it was given.
    fn words(self, wait: Duration) -> String {
        match self {
            Self::NotStarted => "could not be started".into(),
            Self::Failed => "ended with a failure".into(),
            Self::TooSlow => format!("did not answer within {} s", wait.as_secs()),
        }
    }
}

/// What `command` prints when it ends well within `wait`; else why not (when it runs too long it
/// is stopped).
fn output_within(mut command: Command, wait: Duration) -> Result<Vec<u8>, Unsaid> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut started = spawn(&mut command).map_err(|_| Unsaid::NotStarted)?;
    let (send, said) = std::sync::mpsc::channel();
    if let Some(mut out) = started.child.stdout.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = std::io::Read::read_to_end(&mut out, &mut bytes);
            let _ = send.send(bytes);
        });
    }
    let deadline = Instant::now() + wait;
    loop {
        match started.child.try_wait() {
            Ok(Some(status)) if status.success() => {
                // Ended, but what it started may hold its output open past the time.
                return said
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .map_err(|_| Unsaid::TooSlow);
            }
            Ok(Some(_)) => return Err(Unsaid::Failed),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(LOOK),
            Ok(None) => {
                started.stop();
                return Err(Unsaid::TooSlow);
            }
            Err(_) => {
                started.stop();
                return Err(Unsaid::Failed);
            }
        }
    }
}

/// The machine's one run of something (a mailbox's sync, a plugin), while this is held: a file
/// locked in `directory`. Let go when dropped, and by the system when the program ends however it
/// ends. On macOS and Linux a program another thread starts at that moment holds it too until it
/// has started (it is a copy of this one until then): [`Lock::take_within`] gives that a moment.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

impl Lock {
    /// The lock `name` (`mail-me_qq.com`, `plugin-feishu`: the file `NAME.lock`), when no other
    /// program holds it.
    ///
    /// # Errors
    /// When the file cannot be made or locked for another reason than another holding it.
    pub fn take(directory: &Path, name: &str) -> std::io::Result<Option<Self>> {
        std::fs::create_dir_all(directory)?;
        let file =
            File::options().create(true).truncate(false).write(true).open(directory.join(format!("{name}.lock")))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(error)) => Err(error),
        }
    }

    /// [`Lock::take`], asked again for at most `within` while another holds it: one let go a
    /// moment ago may still be held by a program just being started.
    ///
    /// # Errors
    /// As [`Lock::take`].
    pub fn take_within(directory: &Path, name: &str, within: Duration) -> std::io::Result<Option<Self>> {
        let until = Instant::now() + within;
        loop {
            if let Some(held) = Self::take(directory, name)? {
                return Ok(Some(held));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            std::thread::sleep(LOCK_AGAIN_SOON);
        }
    }
}

/// How soon a lock held is asked for again within [`Lock::take_within`].
const LOCK_AGAIN_SOON: Duration = Duration::from_millis(25);

/// `command`'s words with each `{NAME}` that `value` knows filled in, in one pass: what is filled
/// in is not read for more of them (a subject that says `{account}` stays so). A `{NAME}` it does
/// not know stays as it is. Each word stays one word: the program gets it as one argument.
#[must_use]
pub fn fill(command: &[String], value: impl Fn(&str) -> Option<String>) -> Vec<String> {
    command
        .iter()
        .map(|word| {
            let mut filled = String::with_capacity(word.len());
            let mut rest = word.as_str();
            while let Some(open) = rest.find('{') {
                filled.push_str(&rest[..open]);
                let after = &rest[open..];
                let Some(close) = after.find('}') else {
                    // No end to it: the rest is as it is.
                    filled.push_str(after);
                    rest = "";
                    break;
                };
                match value(&after[1..close]) {
                    Some(known) => filled.push_str(&known),
                    None => filled.push_str(&after[..=close]),
                }
                rest = &after[close + 1..];
            }
            filled.push_str(rest);
            filled
        })
        .collect()
}

/// How long a program [`hand_off`] starts may run before it is stopped.
pub const HANDED_MOST: Duration = Duration::from_mins(1);

/// Starts `command` (found by [`place`], [`spawn`]ed), writes `input` to its standard input, and
/// returns: a thread waits for it, says in the log under `label` (`mail.on_new`) when it fails,
/// and stops it, with what it started, after [`HANDED_MOST`]. Its words are given to it as they are,
/// with no shell between. Nothing to run (no words) is not a failure.
///
/// # Errors
/// When the program is not found or does not start.
pub fn hand_off(command: &[String], input: &[u8], label: &str) -> Result<(), String> {
    let Some((program, arguments)) = command.split_first() else { return Ok(()) };
    let Some(place) = place(program) else { return Err(format!("{label}: {program} was not found")) };
    let mut run = place.command();
    run.args(arguments).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut started = spawn(&mut run).map_err(|error| format!("{label}: run {program}: {error}"))?;
    if let Some(mut pipe) = started.child.stdin.take() {
        // A program that reads nothing closes its input: that is not a failure.
        let _ = pipe.write_all(input);
    }
    let (name, label) = (program.clone(), label.to_owned());
    std::thread::spawn(move || {
        let begun = Instant::now();
        loop {
            match started.child.try_wait() {
                Ok(Some(status)) if !status.success() => return log::warn!("{label}: {name} ended with {status}"),
                Ok(Some(_)) => return,
                Ok(None) if begun.elapsed() > HANDED_MOST => {
                    log::warn!("{label}: {name} ran for a minute: stopped");
                    return started.stop();
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(200)),
                Err(error) => return log::warn!("{label}: {name}: {error}"),
            }
        }
    });
    Ok(())
}

/// The first line `command` prints (found by [`place`], no console window, nothing on its input),
/// as a password manager prints a password: `password_command`, `secrets.key_command`. `label`
/// begins what is said when it fails.
///
/// # Errors
/// When the program is not found, does not start, fails, or prints nothing.
pub fn first_line(command: &[String], label: &str) -> Result<String, String> {
    let Some((program, arguments)) = command.split_first().filter(|(program, _)| !program.trim().is_empty()) else {
        return Err(format!("{label}: no program named"));
    };
    let Some(place) = place(program) else { return Err(format!("{label}: {program} was not found")) };
    let mut run = place.command();
    run.args(arguments).stdin(Stdio::null());
    no_window(&mut run);
    let output = run.output().map_err(|error| format!("{label}: run {program}: {error}"))?;
    if !output.status.success() {
        return Err(format!("{label}: {program} ended with {}", output.status));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text.lines().next().unwrap_or_default().trim_end_matches('\r');
    if first.is_empty() {
        return Err(format!("{label}: {program} printed nothing"));
    }
    Ok(first.to_owned())
}

/// Starts `command` with no console window: on Windows a console program started by a window
/// program would otherwise get one. Elsewhere nothing changes.
pub fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// `CREATE_NO_WINDOW`.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// A program [`spawn`]ed: [`Started::stop`] stops it with every program it started.
#[derive(Debug)]
pub struct Started {
    pub child: Child,
    /// The job it is in, with what it starts; none when Windows did not make one (then
    /// `taskkill` ends them).
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl Started {
    /// Stops it and every program it started, and waits for it. On Windows the job they are in
    /// is ended, at once; elsewhere, and when there is no job, a program of the system's ends
    /// them ([`end_tree`]). Programs it started are not stopped otherwise: one it leaves running
    /// when it ends runs on.
    ///
    /// When it has ended already, its tree is ended by its number only while that number is
    /// still its own ([`left_behind`]): a number no longer kept may be another program's.
    pub fn stop(&mut self) {
        let running = matches!(self.child.try_wait(), Ok(None));
        #[cfg(windows)]
        let ended = self.job.as_ref().is_some_and(job::Job::end);
        #[cfg(not(windows))]
        let ended = false;
        if !ended && (running || left_behind(self.child.id())) {
            end_tree(self.child.id());
        }
        // Whatever the above did, the program itself is stopped and waited for: no zombie is left.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts `command` with no console window, set up to be stopped with everything it starts
/// ([`Started::stop`]): on Unix it leads a process group of its own; on Windows it is started
/// held, put in a job, and only then let run, so that every program it starts is in the job too.
///
/// # Errors
/// As [`Command::spawn`]; on Windows also when the program started held cannot be let run (it is
/// then ended).
pub fn spawn(command: &mut Command) -> std::io::Result<Started> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(NO_WINDOW | job::HELD);
    }
    let child = command.spawn()?;
    #[cfg(windows)]
    {
        // No job (Windows did not make one, or would not put it in one): it is ended as before.
        let job = job::Job::new().filter(|job| job.take(&child));
        if let Err(error) = job::let_run(&child) {
            let mut held = child;
            let _ = held.kill();
            let _ = held.wait();
            return Err(error);
        }
        Ok(Started { child, job })
    }
    #[cfg(not(windows))]
    {
        Ok(Started { child })
    }
}

/// Ends the program `id` and the programs below it with a program of the system's: `taskkill /T`
/// on Windows; on Unix a signal to minus its number, which goes to its whole process group.
fn end_tree(id: u32) {
    let id = id.to_string();
    let mut killer = if cfg!(windows) {
        let mut killer = Command::new("taskkill");
        killer.args(["/PID", &id, "/T", "/F"]);
        killer
    } else {
        let mut killer = Command::new("kill");
        killer.args(["-KILL", "--", &format!("-{id}")]);
        killer
    };
    killer.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    no_window(&mut killer);
    let _ = killer.status();
}

/// Whether the programs below `id`, which has ended, may still be ended by its number. On Unix,
/// while its process group has a program left in it: the system keeps a group's number for it
/// while it has one, and gives it out again once it is empty. On Windows always: the number is
/// kept while a handle of the program is held, and [`Started`] holds its own.
fn left_behind(id: u32) -> bool {
    if cfg!(windows) {
        return true;
    }
    let mut asked = Command::new("kill");
    asked.args(["-0", "--", &format!("-{id}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    asked.status().is_ok_and(|status| status.success())
}

/// Windows' job objects: the programs in one, and every program they start, are ended together.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle as _;
    use std::os::windows::process::ChildExt as _;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOBOBJECT_BASIC_LIMIT_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{CREATE_SUSPENDED, ResumeThread};

    /// Started held: its first thread does not run until it is let run ([`let_run`]).
    pub(crate) const HELD: u32 = CREATE_SUSPENDED;
    /// The exit code of the programs a job's end ends, as `taskkill /F` gives them.
    const ENDED: u32 = 1;
    /// What `ResumeThread` answers when it fails.
    const NOT_RESUMED: u32 = u32::MAX;

    /// A job object of this program's own. Programs in it stay when it is closed: only
    /// [`Job::end`] ends them. A program in it may start one outside it
    /// (`CREATE_BREAKAWAY_FROM_JOB`): a plugin does, for what it opens for the person (a
    /// document, an editor), which then stays open when the plugin is stopped.
    #[derive(Debug)]
    pub(crate) struct Job(HANDLE);

    // SAFETY: a job's handle is a number Windows gave this program: any thread may use it, and it
    // is closed once, when the job is dropped.
    unsafe impl Send for Job {}

    impl Job {
        /// A new job, which programs may leave; none when Windows does not make one. Should
        /// Windows not let them leave it, it is still a job: a program that asks to leave is then
        /// refused, and starts its program another way.
        pub(crate) fn new() -> Option<Self> {
            // SAFETY: no security attributes and no name; the handle, when one, is closed on drop.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return None;
            }
            // Leaving is an extended limit: the basic class refuses it (an invalid parameter).
            let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
                BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
                    LimitFlags: JOB_OBJECT_LIMIT_BREAKAWAY_OK,
                    ..Default::default()
                },
                ..Default::default()
            };
            let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).expect("a small struct");
            // SAFETY: the job's handle is open; `limits` is the struct this class takes, `size` its size,
            // and Windows only reads it during the call.
            unsafe {
                SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size)
            };
            Some(Self(handle))
        }

        /// Puts `child` in the job; whether it is in it.
        pub(crate) fn take(&self, child: &Child) -> bool {
            // SAFETY: the job's handle is open, and so is the child's: `Child` keeps it while it lives.
            unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) != 0 }
        }

        /// Ends every program in the job; whether it did.
        pub(crate) fn end(&self) -> bool {
            // SAFETY: the job's handle is open.
            unsafe { TerminateJobObject(self.0, ENDED) != 0 }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed once, here.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Lets `child`, started [`HELD`], run: its first thread, the one it has, is resumed.
    ///
    /// # Errors
    /// When Windows does not resume it.
    pub(crate) fn let_run(child: &Child) -> std::io::Result<()> {
        // SAFETY: the handle of the child's first thread, which `Child` keeps open while it lives,
        // with every right to it (as `CreateProcessW` gave it).
        let count = unsafe { ResumeThread(child.main_thread_handle().as_raw_handle()) };
        if count == NOT_RESUMED { Err(std::io::Error::last_os_error()) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_in_one_pass_and_unknown_ones_stay() {
        let command: Vec<String> =
            ["{a} and {b}", "{a}{a}", "{unknown}", "{open", "x{a}y{open", "none"].map(String::from).to_vec();
        let value = |name: &str| match name {
            "a" => Some("{b}".to_owned()),
            "b" => Some("B".to_owned()),
            _ => None,
        };
        assert_eq!(fill(&command, value), ["{b} and B", "{b}{b}", "{unknown}", "{open", "x{b}y{open", "none"]);
    }

    #[test]
    fn a_lock_is_held_by_one_at_a_time_and_let_go_when_dropped() {
        let directory = tempfile::tempdir().expect("a folder");
        let held = Lock::take(directory.path(), "plugin-feishu").expect("taken").expect("free");
        assert!(Lock::take(directory.path(), "plugin-feishu").expect("asked").is_none(), "one at a time");
        assert!(Lock::take(directory.path(), "plugin-other").expect("asked").is_some(), "another name is another lock");
        drop(held);
        // A program another test starts at this moment may hold it until it has started.
        let again = Lock::take_within(directory.path(), "plugin-feishu", Duration::from_secs(2)).expect("asked");
        assert!(again.is_some(), "free again");
        let started = Instant::now();
        assert!(
            Lock::take_within(directory.path(), "plugin-feishu", Duration::from_millis(200)).expect("asked").is_none()
        );
        assert!(started.elapsed() >= Duration::from_millis(200), "held: asked again until the time is up");
    }

    #[test]
    fn a_program_handed_off_gets_its_input_and_one_not_found_is_said() {
        let directory = tempfile::tempdir().expect("a folder");
        let out = directory.path().join("got");
        let command: Vec<String> = if cfg!(windows) {
            // No quotes in it: cmd does not read Rust's quoting of them (a temporary folder has no spaces).
            vec!["cmd".into(), "/c".into(), format!("findstr . > {}", out.display())]
        } else {
            vec!["sh".into(), "-c".into(), format!("cat > '{}'", out.display())]
        };
        hand_off(&command, b"{\"title\":\"Lin\"}\n", "test").expect("started");
        let until = Instant::now() + Duration::from_secs(10);
        while !std::fs::read_to_string(&out).is_ok_and(|got| got.contains("Lin")) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(std::fs::read_to_string(&out).expect("written").contains("\"title\":\"Lin\""));
        let missing = hand_off(&["unifyterm-no-such-program".into()], b"", "plugins.x.on_new").expect_err("none");
        assert_eq!(missing, "plugins.x.on_new: unifyterm-no-such-program was not found");
        assert_eq!(hand_off(&[], b"", "test"), Ok(()), "nothing to run");
    }

    #[test]
    fn a_program_is_found_in_a_path_by_its_name_and_on_windows_without_its_extension() {
        let directory = tempfile::tempdir().expect("a folder");
        let name = if cfg!(windows) { "agent.cmd" } else { "agent" };
        std::fs::write(directory.path().join(name), "").expect("a program");
        let path = std::env::join_paths([Path::new("/no/such/place"), directory.path()]).expect("a path");
        let found = find_in("agent", &path).map(|found| found.to_string_lossy().to_lowercase());
        let expected = directory.path().join(name).to_string_lossy().to_lowercase();
        assert_eq!(found, Some(expected), "the name as it is typed finds it");
        assert_eq!(find_in("other", &path), None);
        assert_eq!(find_in("agent", OsStr::new("")), None, "an empty PATH names no directory");
    }

    #[test]
    fn a_program_named_by_its_path_is_that_file() {
        let directory = tempfile::tempdir().expect("a folder");
        let file = directory.path().join(if cfg!(windows) { "tool.exe" } else { "tool" });
        std::fs::write(&file, "").expect("a program");
        let named = file.to_string_lossy().into_owned();
        // Named by its full path (a plugin installed from a source) it still runs with the
        // person's PATH: what it starts is found as their shell finds it.
        assert_eq!(place(&named), Some(Place { program: file.clone(), path: person_path() }));
        if cfg!(windows) {
            // As Windows itself finds it: a path without its extension.
            let bare = directory.path().join("tool").to_string_lossy().into_owned();
            let found = place(&bare).map(|place| place.program.to_string_lossy().to_lowercase());
            assert_eq!(found, Some(file.to_string_lossy().to_lowercase()), "Windows does not tell case apart");
        }
        assert_eq!(place(&directory.path().join("none").to_string_lossy()), None);
        assert_eq!(place("  "), None);
    }

    #[test]
    fn the_person_s_path_is_the_login_shell_s_then_what_only_this_process_has() {
        let path = |directories: &[&str]| std::env::join_paths(directories).expect("a path");
        let (brew, bin, mine) = ("/opt/homebrew/bin", "/usr/bin", "/my/tools");
        assert_eq!(
            joined(&path(&[brew, bin]), &path(&[bin, mine])),
            Some(path(&[brew, bin, mine])),
            "the login shell's first, in its order; each directory once"
        );
        assert_eq!(joined(&path(&[bin]), &path(&[bin])), Some(path(&[bin])), "the same: as it is");
        assert_eq!(joined(OsStr::new(""), &path(&[bin])), Some(path(&[bin])), "an empty one adds nothing");
        if cfg!(windows) {
            assert_eq!(person_path(), None, "Windows: one PATH however a program starts");
        }
        // Not this process's own when it is the same: nothing is set on what starts.
        let own = std::env::var_os("PATH").unwrap_or_default();
        assert_ne!(person_path(), Some(own));
    }

    #[test]
    fn a_program_in_two_places_is_the_one_the_person_s_path_names_first() {
        let (system, brew) = (tempfile::tempdir().expect("a folder"), tempfile::tempdir().expect("a folder"));
        let name = if cfg!(windows) { "tool.cmd" } else { "tool" };
        for directory in [&system, &brew] {
            std::fs::write(directory.path().join(name), "").expect("a program");
        }
        let person = std::env::join_paths([brew.path(), system.path()]).expect("a path");
        let found = found("tool", Some(&person)).map(|found| found.to_string_lossy().to_lowercase());
        assert_eq!(found, Some(brew.path().join(name).to_string_lossy().to_lowercase()), "as their shell finds it");
        assert_eq!(super::found("other", Some(&person)), None);
        assert_eq!(super::found("  ", Some(&person)), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_named_by_its_full_path_runs_with_the_person_s_path() {
        let place = place("/bin/sh").expect("a shell");
        let said = place.command().args(["-c", "printenv PATH"]).output().expect("ran");
        let own = std::env::var_os("PATH").unwrap_or_default();
        let expected = person_path().unwrap_or(own);
        // Opened from the Dock: the system's short PATH here, Homebrew's directories there too.
        eprintln!("this process: {:?}\nthe program: {:?}", std::env::var_os("PATH"), expected);
        assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), expected.to_string_lossy());
    }

    #[test]
    fn on_windows_a_program_beside_this_one_is_found_as_windows_finds_it() {
        let this = std::env::current_exe().expect("this test's program");
        let name = this.file_stem().expect("a name").to_string_lossy().into_owned();
        let found = beside_this_program(&name).map(|found| found.to_string_lossy().to_lowercase());
        if cfg!(windows) {
            assert_eq!(found, Some(this.to_string_lossy().to_lowercase()), "by its name, without .exe");
        } else {
            assert_eq!(found, None, "elsewhere a program's own folder is not looked in");
        }
    }

    #[test]
    fn a_program_found_in_the_login_shell_s_path_runs_with_that_path() {
        let place = Place { program: PathBuf::from("node-tool"), path: Some(OsString::from("/opt/tools/bin")) };
        let command = place.command();
        let set: Vec<_> = command.get_envs().filter(|(key, _)| *key == "PATH").collect();
        assert_eq!(set, [(OsStr::new("PATH"), Some(OsStr::new("/opt/tools/bin")))]);
        let own = Place { program: PathBuf::from("tool"), path: None };
        assert_eq!(own.command().get_envs().count(), 0, "one in UnifyTerm's own PATH keeps it");
    }

    /// A shell of our own making, so that the test does not read or change anybody's files: it does
    /// what a login shell does with a profile, then runs what it was asked.
    #[cfg(unix)]
    #[test]
    fn the_login_shell_is_asked_for_its_path() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = tempfile::tempdir().expect("a folder");
        let bin = home.path().join("my bin");
        std::fs::create_dir(&bin).expect("a folder");
        let program = bin.join("fake-agent");
        std::fs::write(&program, "#!/bin/sh\necho '[]'\n").expect("a program");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("runnable");
        let shell = home.path().join("login-shell");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = -l ] || exit 9\necho 'a line a profile prints'\nPATH=\"{}:$PATH\"\nshift 2\neval \"$1\"\n",
            bin.display()
        );
        std::fs::write(&shell, script).expect("a shell");
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).expect("runnable");
        let shell = shell.to_string_lossy().into_owned();
        // A script just written cannot be run while a process that another test thread is
        // starting still holds it open for writing (Linux: "Text file busy"): ask again a few times.
        let path = (0..20).find_map(|_| {
            login_path_of(&shell).or_else(|| {
                std::thread::sleep(Duration::from_millis(25));
                None
            })
        });
        let path = path.expect("the shell said its PATH");
        assert!(path.to_string_lossy().starts_with(&*bin.to_string_lossy()), "{path:?}");
        assert_eq!(find_in("fake-agent", &path), Some(program), "and the program is found in it");
        assert_eq!(login_path_of("/no/such/shell"), None, "no shell to ask");
    }

    /// A program that starts another, which writes `marker` after two seconds; its parent waits.
    fn a_tree(marker: &Path) -> Command {
        let mut command = tree_command(marker);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    #[cfg(windows)]
    fn tree_command(marker: &Path) -> Command {
        use std::os::windows::process::CommandExt as _;
        let mut command = Command::new("cmd");
        let inner = format!("ping -n 3 127.0.0.1 >nul & echo x > \"{}\"", marker.display());
        // As typed: cmd reads its line itself, and Rust's quoting is not cmd's.
        command.raw_arg(format!("/c start /b cmd /c \"{inner}\" & ping -n 30 127.0.0.1 >nul"));
        command
    }

    #[cfg(not(windows))]
    fn tree_command(marker: &Path) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("(sleep 2; echo x > '{}') & sleep 30", marker.display())]);
        command
    }

    /// How long stopping a program may take: a job ended, or a signal, is a moment; `taskkill`, on a
    /// busy machine, took seconds (CI).
    const STOP_MOST: Duration = Duration::from_secs(1);

    #[test]
    fn a_program_is_stopped_with_what_it_started_at_once() {
        let directory = tempfile::tempdir().expect("a folder");
        let (stopped, left) = (directory.path().join("stopped"), directory.path().join("left"));
        let mut started = spawn(&mut a_tree(&stopped)).expect("started");
        // On Windows in a job: ended at once, with no program started to end it.
        #[cfg(windows)]
        assert!(started.job.is_some(), "in a job of its own");
        // The same, not stopped: what shows that the one stopped would have written.
        let mut control = spawn(&mut a_tree(&left)).expect("started");
        std::thread::sleep(Duration::from_millis(500));
        let begun = Instant::now();
        started.stop();
        let took = begun.elapsed();
        eprintln!("stopped in {took:?}");
        std::thread::sleep(Duration::from_secs(4));
        let written = left.exists();
        control.stop();
        assert!(written, "the program left running wrote, as the one stopped would have");
        assert!(!stopped.exists(), "what it started was stopped with it");
        assert!(took < STOP_MOST, "stopped in {took:?}");
    }

    /// A program that starts another, which writes `marker` after a second, and ends at once.
    #[cfg(windows)]
    fn leaving_one_behind(marker: &Path) -> Command {
        use std::os::windows::process::CommandExt as _;
        let mut command = Command::new("cmd");
        let inner = format!("ping -n 2 127.0.0.1 >nul & echo x > \"{}\"", marker.display());
        // As typed: cmd reads its line itself, and Rust's quoting is not cmd's.
        command.raw_arg(format!("/c start /b cmd /c \"{inner}\""));
        command
    }

    #[cfg(not(windows))]
    fn leaving_one_behind(marker: &Path) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", &format!("(sleep 1; echo x > '{}') & exit 0", marker.display())]);
        command
    }

    #[test]
    fn a_program_left_running_by_one_that_ended_runs_on() {
        let directory = tempfile::tempdir().expect("a folder");
        let marker = directory.path().join("written");
        let mut command = leaving_one_behind(&marker);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut started = spawn(&mut command).expect("started");
        assert!(started.child.wait().expect("waited").success(), "it ended by itself");
        // Not stopped, only let go of (its job closed): what it started is not ended with it.
        drop(started);
        let until = Instant::now() + Duration::from_secs(10);
        while !marker.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(marker.exists(), "the program it left running wrote");
    }

    #[test]
    fn what_a_program_that_ended_left_behind_is_stopped_with_it() {
        let directory = tempfile::tempdir().expect("a folder");
        let marker = directory.path().join("written");
        let mut command = leaving_one_behind(&marker);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut started = spawn(&mut command).expect("started");
        assert!(started.child.wait().expect("waited").success(), "it ended by itself");
        // Ended and waited for: its number is still its group's while the program it left runs.
        let id = started.child.id();
        assert!(left_behind(id), "something is left in its group");
        started.stop();
        std::thread::sleep(Duration::from_millis(2500));
        assert!(!marker.exists(), "what it left behind was stopped with it");
        // Then the group is empty: its number is no longer ended (on Unix; Windows keeps it).
        #[cfg(unix)]
        {
            let until = Instant::now() + Duration::from_secs(10);
            while left_behind(id) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(!left_behind(id), "nothing is left in its group");
        }
    }

    #[test]
    fn a_command_that_gives_nothing_says_why() {
        #[cfg(windows)]
        let (fine, failing, slow) = {
            let cmd = |line: &str| {
                let mut command = Command::new("cmd");
                command.args(["/c", line]);
                command
            };
            (cmd("echo said"), cmd("exit 3"), cmd("ping -n 10 127.0.0.1 >nul"))
        };
        #[cfg(not(windows))]
        let (fine, failing, slow) = {
            let sh = |line: &str| {
                let mut command = Command::new("sh");
                command.args(["-c", line]);
                command
            };
            (sh("echo said"), sh("exit 3"), sh("sleep 10"))
        };
        let wait = Duration::from_secs(5);
        let said = output_within(fine, wait).expect("it said something");
        assert_eq!(String::from_utf8_lossy(&said).trim(), "said");
        assert_eq!(output_within(failing, wait), Err(Unsaid::Failed));
        let begun = Instant::now();
        assert_eq!(output_within(slow, Duration::from_millis(300)), Err(Unsaid::TooSlow));
        assert!(begun.elapsed() < Duration::from_secs(5), "stopped when its time was up: {:?}", begun.elapsed());
        assert_eq!(output_within(Command::new("no-such-program-anywhere"), wait), Err(Unsaid::NotStarted));
        assert_eq!(Unsaid::TooSlow.words(Duration::from_secs(5)), "did not answer within 5 s");
    }

    /// Where [`opening_apart`] writes, when this test program is started to be it.
    const OPEN_APART: &str = "UNIFYTERM_PROCESS_TEST_OPEN_APART";

    /// What a plugin does to open something for the person (`x`, an editor): it starts a program
    /// outside its job (Windows) or its process group (Unix), which writes `<marker>` after two
    /// seconds; then it writes `<marker>.begun` and waits. Run only by
    /// [`what_a_program_starts_apart_stays_when_it_is_stopped`], which starts this test program.
    #[test]
    #[ignore = "started by what_a_program_starts_apart_stays_when_it_is_stopped"]
    #[expect(clippy::zombie_processes, reason = "what it opens outlives it, as a document a plugin opens does")]
    fn opening_apart() {
        let Some(marker) = std::env::var_os(OPEN_APART) else { return };
        let marker = PathBuf::from(marker);
        #[cfg(windows)]
        let mut opened = {
            use std::os::windows::process::CommandExt as _;
            let mut opened = Command::new("cmd");
            opened.raw_arg(format!("/c \"ping -n 3 127.0.0.1 >nul & echo x > \"{}\"\"", marker.display()));
            opened.creation_flags(NO_WINDOW | windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB);
            opened
        };
        #[cfg(not(windows))]
        let mut opened = {
            use std::os::unix::process::CommandExt as _;
            let mut opened = Command::new("sh");
            opened.args(["-c", &format!("sleep 2; echo x > '{}'", marker.display())]).process_group(0);
            opened
        };
        opened.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        opened.spawn().expect("started apart");
        std::fs::write(marker.with_extension("begun"), "").expect("begun");
        std::thread::sleep(Duration::from_secs(30));
    }

    #[test]
    fn what_a_program_starts_apart_stays_when_it_is_stopped() {
        let directory = tempfile::tempdir().expect("a folder");
        let marker = directory.path().join("opened");
        let mut plugin = Command::new(std::env::current_exe().expect("this test program"));
        plugin.args(["--exact", "tests::opening_apart", "--ignored", "--test-threads=1"]).env(OPEN_APART, &marker);
        let said = directory.path().join("said");
        plugin.stdin(Stdio::null()).stdout(std::fs::File::create(&said).expect("a file")).stderr(Stdio::null());
        let mut started = spawn(&mut plugin).expect("started");
        let until = Instant::now() + Duration::from_secs(20);
        while !marker.with_extension("begun").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            marker.with_extension("begun").exists(),
            "it started its program: {}",
            std::fs::read_to_string(&said).unwrap_or_default()
        );
        started.stop();
        let until = Instant::now() + Duration::from_secs(10);
        while !marker.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(marker.exists(), "the program it started apart ran on after it was stopped");
    }
}

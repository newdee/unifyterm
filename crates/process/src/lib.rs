//! Starting a program from UnifyTerm's window as the person would: found where their login shell
//! finds it, with no console window, and stopped with everything it started.
//!
//! UnifyTerm opened from the Dock or a launcher has the system's short `PATH` (macOS, Linux
//! desktops), without Homebrew's or the person's own directories. A program the settings name
//! (`keepane`, `pass`, an agent's command line, a plugin) is then not found, and one that is a
//! script does not find the `node` or `python` it runs with. So a program that is not in
//! UnifyTerm's own `PATH` is looked for in the login shell's, and run with that `PATH`
//! ([`place`]). Windows has one `PATH` for programs however they are started.
//!
//! Every program started from the window this way: an agent's command line and the agents list,
//! `mail.on_new`, `password_command`, plugins.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// How long the person's login shell gets to say its `PATH`.
pub const SHELL_WAIT: Duration = Duration::from_secs(5);
/// How often a program waited for is looked at.
const LOOK: Duration = Duration::from_millis(50);

/// Where a program is, and the `PATH` it is to run with when that is not this process's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub program: PathBuf,
    /// The login shell's `PATH`, when the program was found only there: what it starts (the
    /// `node` of a script) is found there too.
    pub path: Option<OsString>,
}

impl Place {
    /// A command for the program, with the `PATH` it is to run with.
    #[must_use]
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(path) = &self.path {
            command.env("PATH", path);
        }
        command
    }
}

/// Where `program` is: as named when the name is a path, else in this process's `PATH`, else in
/// the `PATH` of the person's login shell. `None` when it is in none of them.
#[must_use]
pub fn place(program: &str) -> Option<Place> {
    if program.trim().is_empty() {
        return None;
    }
    if program.contains(['/', '\\']) {
        return with_extensions(Path::new(program)).map(|program| Place { program, path: None });
    }
    if let Some(found) = find_in(program, &std::env::var_os("PATH").unwrap_or_default()) {
        return Some(Place { program: found, path: None });
    }
    if let Some(found) = login_path().and_then(|path| find_in(program, &path).map(|found| (found, path))) {
        return Some(Place { program: found.0, path: Some(found.1) });
    }
    beside_this_program(program).map(|program| Place { program, path: None })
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
    let said = output_within(asked, SHELL_WAIT)?;
    // A profile file may print lines of its own: the path is the last line that is one.
    String::from_utf8_lossy(&said).lines().map(str::trim).rfind(|line| line.starts_with('/')).map(OsString::from)
}

/// What `command` prints when it ends well within `wait`; else it is stopped and `None`.
fn output_within(mut command: Command, wait: Duration) -> Option<Vec<u8>> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    apart(&mut command);
    let mut child = command.spawn().ok()?;
    let (send, said) = std::sync::mpsc::channel();
    if let Some(mut out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = std::io::Read::read_to_end(&mut out, &mut bytes);
            let _ = send.send(bytes);
        });
    }
    let deadline = std::time::Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return said.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())).ok();
            }
            Ok(Some(_)) => return None,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(LOOK),
            Ok(None) | Err(_) => {
                stop(&mut child);
                return None;
            }
        }
    }
}

/// Starts `command` with no console window: on Windows a console program started by a window
/// program would otherwise get one. Elsewhere nothing changes.
pub fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        /// `CREATE_NO_WINDOW`.
        const NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// [`no_window`], and set up to be stopped with everything it starts ([`stop`]): on Unix it leads
/// a process group of its own.
pub fn apart(command: &mut Command) {
    no_window(command);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
}

/// Stops a program started [`apart`] and every program it started, and waits for it.
pub fn stop(child: &mut Child) {
    let id = child.id().to_string();
    // Windows: `taskkill /T` ends the tree below the program. Unix: the program leads a process
    // group; a signal to minus its number goes to the whole group.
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
    // Whatever the above did, the program itself is stopped and waited for: no zombie is left.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(place(&named), Some(Place { program: file.clone(), path: None }));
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
        apart(&mut command);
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
    #[test]
    fn a_program_is_stopped_with_what_it_started() {
        let directory = tempfile::tempdir().expect("a folder");
        let (stopped, left) = (directory.path().join("stopped"), directory.path().join("left"));
        let mut child = a_tree(&stopped).spawn().expect("started");
        // The same, not stopped: what shows that the one stopped would have written.
        let mut control = a_tree(&left).spawn().expect("started");
        std::thread::sleep(Duration::from_millis(500));
        stop(&mut child);
        std::thread::sleep(Duration::from_secs(4));
        let written = left.exists();
        stop(&mut control);
        assert!(written, "the program left running wrote, as the one stopped would have");
        assert!(!stopped.exists(), "what it started was stopped with it");
    }
}

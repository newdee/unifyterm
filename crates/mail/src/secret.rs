//! The mailbox's password: never in the settings file. It is what a program
//! of the user's prints (`mail.password_command`), or what `ut mail login`
//! put in the system's keychain (Windows' Credential Manager, the macOS
//! Keychain, the Secret Service on Linux).

use anyhow::{Context as _, Result, bail};

/// The keychain's name for UnifyTerm's mail passwords; the login is the entry's user.
const SERVICE: &str = "unifyterm-mail";

/// Where a password comes from when there is no keychain to keep it (a Linux with no desktop).
const WITHOUT_KEYCHAIN: &str =
    "without one, give the mailbox a password_command: a program that prints the password (pass, op, keepassxc-cli)";

/// The password for `login`: from `command` when it names a program, else from the keychain.
pub fn password(login: &str, command: &[String]) -> Result<String> {
    if let Some((program, arguments)) = command.split_first().filter(|(program, _)| !program.trim().is_empty()) {
        // Found as the person's shell finds it (UnifyTerm opened from the Dock has a short PATH),
        // with no console window.
        let Some(place) = unifyterm_process::place(program) else {
            bail!("mail.password_command: {program} was not found");
        };
        let mut run = place.command();
        run.args(arguments).stdin(std::process::Stdio::null());
        unifyterm_process::no_window(&mut run);
        let output = run.output().with_context(|| format!("mail.password_command: run {program}"))?;
        if !output.status.success() {
            bail!("mail.password_command: {program} ended with {}", output.status);
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let first = text.lines().next().unwrap_or_default().trim_end_matches('\r');
        if first.is_empty() {
            bail!("mail.password_command: {program} printed nothing");
        }
        return Ok(first.to_owned());
    }
    keyring::Entry::new(SERVICE, login)
        .and_then(|entry| entry.get_password())
        .map_err(|error| kept_error(login, &error))
}

/// Why no password kept for `login` was read: none kept, or what the keychain said.
fn kept_error(login: &str, error: &keyring::Error) -> anyhow::Error {
    match error {
        keyring::Error::NoEntry => anyhow::anyhow!("no password kept for {login}: run ut mail login"),
        other => keychain(other),
    }
}

/// Keeps `password` for `login` in the system's keychain.
pub fn keep(login: &str, password: &str) -> Result<()> {
    keyring::Entry::new(SERVICE, login).and_then(|entry| entry.set_password(password)).map_err(|error| keychain(&error))
}

/// Takes the kept password away; none kept is not an error.
pub fn forget(login: &str) -> Result<()> {
    match keyring::Entry::new(SERVICE, login).and_then(|entry| entry.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(keychain(&error)),
    }
}

/// What the keychain said; when it could not be used at all, how to do without it.
fn keychain(error: &keyring::Error) -> anyhow::Error {
    match error {
        keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) => {
            anyhow::anyhow!("the keychain: {error}; {WITHOUT_KEYCHAIN}")
        }
        _ => anyhow::anyhow!("the keychain: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_keychain_to_use_says_how_to_do_without_one() {
        for none in [
            keyring::Error::PlatformFailure("no Secret Service".into()),
            keyring::Error::NoStorageAccess("locked".into()),
        ] {
            let said = keychain(&none).to_string();
            assert!(
                said.starts_with("the keychain: ") && said.contains("give the mailbox a password_command"),
                "{said}"
            );
        }
        let said = keychain(&keyring::Error::BadEncoding(vec![0xff])).to_string();
        assert!(!said.contains("password_command"), "a keychain there, an entry wrong: nothing to do without it");
    }

    #[test]
    fn a_password_not_read_says_why() {
        let none = kept_error("me@example.com", &keyring::Error::NoEntry).to_string();
        assert_eq!(none, "no password kept for me@example.com: run ut mail login");
        let locked = kept_error("me@example.com", &keyring::Error::NoStorageAccess("locked".into())).to_string();
        assert!(locked.contains("give the mailbox a password_command"), "{locked}");
    }

    #[test]
    fn a_command_gives_its_first_line_and_a_failing_one_is_said() {
        let echo: Vec<String> = if cfg!(windows) {
            ["cmd", "/c", "echo s3cret& echo second"].map(String::from).to_vec()
        } else {
            ["sh", "-c", "printf 's3cret\\nsecond\\n'"].map(String::from).to_vec()
        };
        assert_eq!(password("me@example.com", &echo).expect("password"), "s3cret");
        let fails: Vec<String> =
            if cfg!(windows) { ["cmd", "/c", "exit 3"] } else { ["sh", "-c", "exit 3"] }.map(String::from).to_vec();
        assert!(format!("{:#}", password("me@example.com", &fails).expect_err("failed")).contains("ended with"));
        let silent: Vec<String> =
            if cfg!(windows) { ["cmd", "/c", "rem"] } else { ["sh", "-c", "true"] }.map(String::from).to_vec();
        assert!(format!("{:#}", password("me@example.com", &silent).expect_err("nothing")).contains("printed nothing"));
        let missing = vec!["no-such-program-anywhere".to_owned()];
        assert!(format!("{:#}", password("me@example.com", &missing).expect_err("none")).contains("was not found"));
    }
}

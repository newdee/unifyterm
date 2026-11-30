//! The mailbox's password: never in the settings file. It is what a program of the user's prints
//! (`password_command`), or what `ut mail login` kept in UnifyTerm's secrets (sealed with the
//! master key the system's keychain holds: [`unifyterm_secrets`]).
//!
//! Before 0.11 each password was an entry of its own in the keychain. Such an entry is moved into
//! the secrets the first time it is read, and taken out of the keychain once it reads back from
//! there: the keychain is left with the master key alone.

use anyhow::{Result, bail};
use unifyterm_secrets::{Keeper, Secrets};

/// The secrets' owner of the mailboxes' passwords; the login is the name.
const OWNER: &str = "mail";
/// The keychain's name for the passwords kept before the secrets; the login is the entry's user.
const SERVICE: &str = "unifyterm-mail";

/// Where a secret was kept before UnifyTerm's secrets: an entry of its own in the keychain.
pub(crate) trait Before {
    /// What is kept for `login`; none when nothing is, or there is no keychain to keep it.
    fn get(&self, login: &str) -> Result<Option<String>>;
    /// Takes it away; none kept is not an error.
    fn delete(&self, login: &str) -> Result<()>;
}

/// The keychain's entries of the passwords, as kept before 0.11.
struct Keychain;

impl Before for Keychain {
    fn get(&self, login: &str) -> Result<Option<String>> {
        match keyring::Entry::new(SERVICE, login).and_then(|entry| entry.get_password()) {
            Ok(password) => Ok(Some(password)),
            Err(error) => none_or_error(error),
        }
    }

    fn delete(&self, login: &str) -> Result<()> {
        match keyring::Entry::new(SERVICE, login).and_then(|entry| entry.delete_credential()) {
            Ok(()) => Ok(()),
            Err(error) => none_or_error(error).map(|_| ()),
        }
    }
}

/// Nothing there: none kept, or no keychain to have kept it (a Linux with no desktop). Else an error.
pub(crate) fn none_or_error(error: keyring::Error) -> Result<Option<String>> {
    match error {
        keyring::Error::NoEntry | keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) => Ok(None),
        other => bail!("the keychain: {other}"),
    }
}

/// The secret `login` of `owner`: from the secrets, or moved there from where it was kept before
/// (and taken away there once it reads back from the secrets).
pub(crate) fn kept(secrets: &Secrets, owner: &str, login: &str, before: &dyn Before) -> Result<Option<String>> {
    if let Some(value) = secrets.get(owner, login)? {
        return Ok(Some(value));
    }
    let Some(old) = before.get(login)? else { return Ok(None) };
    secrets.set(owner, login, &old)?;
    if secrets.get(owner, login)?.as_deref() != Some(old.as_str()) {
        bail!("the secret of {login} moved from the keychain does not read back from the secrets ({owner})");
    }
    if let Err(error) = before.delete(login) {
        // Kept in the secrets and used from there: what is left in the keychain is unused.
        log::warn!("secrets: {login}'s entry was moved, and stays in the keychain too: {error:#}");
    }
    Ok(Some(old))
}

/// The password for `login`: from `command` when it names a program, else from the secrets.
pub fn password(login: &str, command: &[String], keeper: &Keeper) -> Result<String> {
    if command.first().is_some_and(|program| !program.trim().is_empty()) {
        // Found as the person's shell finds it (UnifyTerm opened from the Dock has a short PATH),
        // with no console window.
        return unifyterm_process::first_line(command, "mail.password_command").map_err(anyhow::Error::msg);
    }
    password_kept(login, &opened(keeper)?, &Keychain)
}

/// The secrets, open; where no keychain can keep their key, the error names the mailbox's other
/// way too.
fn opened(keeper: &Keeper) -> Result<Secrets> {
    keeper.open().map_err(|error| {
        let said = format!("{error:#}");
        if said.contains(unifyterm_secrets::WITHOUT_KEYCHAIN) {
            anyhow::anyhow!("{said}; or give the mailbox a password_command, and nothing is kept")
        } else {
            error
        }
    })
}

fn password_kept(login: &str, secrets: &Secrets, before: &dyn Before) -> Result<String> {
    kept(secrets, OWNER, login, before)?
        .ok_or_else(|| anyhow::anyhow!("no password kept for {login}: run ut mail login"))
}

/// Keeps `password` for `login` in the secrets.
pub fn keep(login: &str, password: &str, keeper: &Keeper) -> Result<()> {
    opened(keeper)?.set(OWNER, login, password)?;
    // One kept before is no longer the one used.
    if let Err(error) = Keychain.delete(login) {
        log::warn!("secrets: {login}'s old entry stays in the keychain: {error:#}");
    }
    Ok(())
}

/// Takes the kept password away, here and where it was kept before; none kept is not an error.
pub fn forget(login: &str, keeper: &Keeper) -> Result<()> {
    forget_kept(OWNER, login, keeper)?;
    Keychain.delete(login)
}

/// Takes the secret `login` of `owner` away. No secrets kept at all: nothing to take away, and
/// the key (the keychain) is not asked for.
pub(crate) fn forget_kept(owner: &str, login: &str, keeper: &Keeper) -> Result<()> {
    if keeper.path().exists() {
        keeper.open()?.delete(owner, login)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;

    /// A keychain of entries kept before, in memory.
    #[derive(Default)]
    pub(crate) struct Old {
        pub(crate) entries: RefCell<BTreeMap<String, String>>,
        pub(crate) deletes_fail: bool,
    }

    impl Before for Old {
        fn get(&self, login: &str) -> Result<Option<String>> {
            Ok(self.entries.borrow().get(login).cloned())
        }

        fn delete(&self, login: &str) -> Result<()> {
            if self.deletes_fail {
                bail!("locked");
            }
            self.entries.borrow_mut().remove(login);
            Ok(())
        }
    }

    pub(crate) fn secrets(folder: &std::path::Path) -> Secrets {
        let key = unifyterm_secrets::Key::from_text("a long enough key text").expect("a key");
        Keeper::given(folder.join(unifyterm_secrets::FILE), key).open().expect("the secrets")
    }

    #[test]
    fn a_password_kept_before_moves_into_the_secrets_and_leaves_the_keychain() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = secrets(folder.path());
        let old = Old::default();
        old.entries.borrow_mut().insert("me@example.com".into(), "s3cret".into());
        old.entries.borrow_mut().insert("other@example.com".into(), "theirs".into());
        assert_eq!(password_kept("me@example.com", &secrets, &old).expect("read"), "s3cret");
        assert_eq!(secrets.get(OWNER, "me@example.com").expect("read").as_deref(), Some("s3cret"), "moved");
        assert!(!old.entries.borrow().contains_key("me@example.com"), "and taken out of the keychain");
        assert!(old.entries.borrow().contains_key("other@example.com"), "another mailbox's not touched");
        assert_eq!(password_kept("me@example.com", &secrets, &old).expect("again"), "s3cret", "read from the secrets");
        let none = password_kept("nobody@example.com", &secrets, &old).expect_err("none");
        assert_eq!(none.to_string(), "no password kept for nobody@example.com: run ut mail login");
    }

    #[test]
    fn a_keychain_entry_that_will_not_go_leaves_the_password_working() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = secrets(folder.path());
        let old = Old { deletes_fail: true, ..Old::default() };
        old.entries.borrow_mut().insert("me".into(), "s3cret".into());
        assert_eq!(password_kept("me", &secrets, &old).expect("read"), "s3cret");
        assert_eq!(secrets.get(OWNER, "me").expect("read").as_deref(), Some("s3cret"), "moved all the same");
        old.entries.borrow_mut().insert("me".into(), "stale".into());
        assert_eq!(password_kept("me", &secrets, &old).expect("read"), "s3cret", "the secrets' copy is the one used");
    }

    #[test]
    fn forgetting_with_no_secrets_kept_asks_for_no_key() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join(unifyterm_secrets::FILE);
        let missing = vec!["no-such-program-anywhere".to_owned()];
        // The key could not be had: with no file, it is not asked for.
        forget_kept(OWNER, "me", &Keeper::at(path.clone(), &missing)).expect("nothing to take away");
        assert!(!path.exists(), "and no file made");
        let key = unifyterm_secrets::Key::from_text("a long enough key text").expect("a key");
        let keeper = Keeper::given(path.clone(), key);
        keeper.open().expect("open").set(OWNER, "me", "s3cret").expect("kept");
        assert!(forget_kept(OWNER, "me", &Keeper::at(path, &missing)).is_err(), "a file kept: its key is needed");
        forget_kept(OWNER, "me", &keeper).expect("taken away");
        assert_eq!(keeper.open().expect("open").get(OWNER, "me").expect("read"), None);
    }

    /// Against the system's real keychain: an entry of its own, made and moved and gone after.
    /// `cargo test -p unifyterm-mail -- --ignored real_keychain`.
    #[test]
    #[ignore = "uses the system's keychain"]
    fn a_real_keychain_entry_moves_into_the_secrets_and_leaves() {
        let login = format!("unifyterm-test-{}@example.com", std::process::id());
        let entry = keyring::Entry::new(SERVICE, &login).expect("an entry");
        entry.set_password("moved-s3cret").expect("kept in the keychain");
        let folder = tempfile::tempdir().expect("a folder");
        let key: Vec<String> = if cfg!(windows) {
            ["cmd", "/c", "echo a key printed for the test"].map(String::from).to_vec()
        } else {
            ["echo", "a key printed for the test"].map(String::from).to_vec()
        };
        let keeper = Keeper::at(folder.path().join(unifyterm_secrets::FILE), &key);
        let read = password(&login, &[], &keeper);
        let left = entry.get_password();
        let _ = entry.delete_credential();
        assert_eq!(read.expect("read").as_str(), "moved-s3cret");
        assert!(matches!(left, Err(keyring::Error::NoEntry)), "gone from the keychain: {left:?}");
        assert_eq!(keeper.open().expect("open").get(OWNER, &login).expect("read").as_deref(), Some("moved-s3cret"));
    }

    #[test]
    fn no_keychain_is_nothing_kept_there() {
        for none in [
            keyring::Error::NoEntry,
            keyring::Error::PlatformFailure("no Secret Service".into()),
            keyring::Error::NoStorageAccess("locked".into()),
        ] {
            assert_eq!(none_or_error(none).expect("nothing"), None);
        }
        assert!(none_or_error(keyring::Error::BadEncoding(vec![0xff])).is_err(), "an entry there, unreadable: said");
    }

    #[test]
    fn a_command_gives_its_first_line_and_a_failing_one_is_said() {
        let folder = tempfile::tempdir().expect("a folder");
        let keeper = Keeper::given(
            folder.path().join(unifyterm_secrets::FILE),
            unifyterm_secrets::Key::from_text("a long enough key text").expect("a key"),
        );
        let echo: Vec<String> = if cfg!(windows) {
            ["cmd", "/c", "echo s3cret& echo second"].map(String::from).to_vec()
        } else {
            ["sh", "-c", "printf 's3cret\\nsecond\\n'"].map(String::from).to_vec()
        };
        assert_eq!(password("me@example.com", &echo, &keeper).expect("password"), "s3cret");
        let fails: Vec<String> =
            if cfg!(windows) { ["cmd", "/c", "exit 3"] } else { ["sh", "-c", "exit 3"] }.map(String::from).to_vec();
        let said = format!("{:#}", password("me@example.com", &fails, &keeper).expect_err("failed"));
        assert!(said.contains("mail.password_command") && said.contains("ended with"), "{said}");
        let silent: Vec<String> =
            if cfg!(windows) { ["cmd", "/c", "rem"] } else { ["sh", "-c", "true"] }.map(String::from).to_vec();
        assert!(
            format!("{:#}", password("me@example.com", &silent, &keeper).expect_err("nothing"))
                .contains("printed nothing")
        );
        let missing = vec!["no-such-program-anywhere".to_owned()];
        assert!(
            format!("{:#}", password("me@example.com", &missing, &keeper).expect_err("none")).contains("was not found")
        );
    }
}

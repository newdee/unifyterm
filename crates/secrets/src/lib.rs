//! UnifyTerm's secrets: the passwords and tokens of its mailboxes and plugins, sealed and kept in
//! `secrets.db` in its data directory. As Chrome keeps passwords: the system's keychain holds one
//! master key (one entry for the whole machine, however many mailboxes and plugins), and each
//! secret is sealed with it (XChaCha20-Poly1305, a random nonce each, its owner and name bound in),
//! so the file alone, copied or read by another program, gives nothing.
//!
//! Where there is no keychain to use (a Linux with no desktop), `secrets.key_command` names a
//! program that prints the key (a password manager). Neither: no secret is kept, and the error
//! says how to have one. Nothing is ever kept unsealed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chacha20poly1305::aead::{Aead as _, Payload};
use chacha20poly1305::{KeyInit as _, XChaCha20Poly1305, XNonce};
use rusqlite::{Connection, OptionalExtension as _, params};

/// The file in UnifyTerm's data directory.
pub const FILE: &str = "secrets.db";
/// The keychain's entry for the master key: one for the machine.
const SERVICE: &str = "unifyterm";
const KEY_ENTRY: &str = "master-key";
const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 24;
/// What a key printed by `secrets.key_command` must at least be, in characters.
const KEY_TEXT_LEAST: usize = 16;
/// What makes a key of the text `secrets.key_command` prints (BLAKE3's key derivation).
const DERIVE_CONTEXT: &str = "UnifyTerm 2026-11-30 secrets.key_command master key";
/// The most a secret's name and a secret may be, in bytes.
pub const NAME_MOST: usize = 256;
pub const VALUE_MOST: usize = 64 * 1024;
/// What the row of no owner holds: the key that opens it is the key the secrets were kept with.
const CHECK: &[u8] = b"UnifyTerm secrets";
/// How long a program waits for another making the master key.
const KEY_WAIT: Duration = Duration::from_secs(10);
/// How long a write waits for another program's.
const BUSY_WAIT: Duration = Duration::from_secs(5);

/// How to keep a secret where the keychain cannot be used.
pub const WITHOUT_KEYCHAIN: &str =
    "without one, set secrets.key_command: a program that prints a long random key (pass, op, keepassxc-cli)";

/// The master key: 32 bytes, never written out.
#[derive(Clone)]
pub struct Key([u8; KEY_BYTES]);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    fn random() -> Result<Self> {
        let mut bytes = [0; KEY_BYTES];
        getrandom::fill(&mut bytes).map_err(|error| anyhow::anyhow!("no random bytes from the system: {error}"))?;
        Ok(Self(bytes))
    }

    /// The key made from `text`, as `secrets.key_command` prints it: the same text, the same key.
    pub fn from_text(text: &str) -> Result<Self> {
        let text = text.trim();
        if text.chars().count() < KEY_TEXT_LEAST {
            bail!("secrets.key_command printed fewer than {KEY_TEXT_LEAST} characters: too short to be a key");
        }
        Ok(Self(blake3::derive_key(DERIVE_CONTEXT, text.as_bytes())))
    }
}

/// Where the master key comes from.
#[derive(Debug, Clone)]
enum KeyFrom {
    Keychain,
    Command(Vec<String>),
    Given(Key),
}

/// Opens the secrets: the file, and the master key from where the settings say.
#[derive(Debug, Clone)]
pub struct Keeper {
    path: PathBuf,
    key: KeyFrom,
}

impl Keeper {
    /// The secrets in the data directory, their key from `key_command` (`secrets.key_command`)
    /// when it names a program, else from the system's keychain. A program named is used alone,
    /// as `password_command` is: what the person set is what is used.
    pub fn new(key_command: &[String]) -> Result<Self> {
        Ok(Self::at(unifyterm_history::data_directory()?.join(FILE), key_command))
    }

    /// [`Keeper::new`], with the file at `path`.
    #[must_use]
    pub fn at(path: PathBuf, key_command: &[String]) -> Self {
        let named = key_command.first().is_some_and(|program| !program.trim().is_empty());
        let key = if named { KeyFrom::Command(key_command.to_vec()) } else { KeyFrom::Keychain };
        Self { path, key }
    }

    /// The secrets at `path`, sealed with `key`: for tests, and what has its key already.
    #[must_use]
    pub fn given(path: PathBuf, key: Key) -> Self {
        Self { path, key: KeyFrom::Given(key) }
    }

    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The secrets, open.
    pub fn open(&self) -> Result<Secrets> {
        let key = match &self.key {
            KeyFrom::Given(key) => key.clone(),
            KeyFrom::Command(command) => Key::from_text(
                &unifyterm_process::first_line(command, "secrets.key_command").map_err(anyhow::Error::msg)?,
            )?,
            KeyFrom::Keychain => keychain_key(&self.path)?,
        };
        Secrets::open_with(&self.path, &key)
    }
}

/// The master key in the keychain; made and put there the first time, by one program at a time.
fn keychain_key(path: &Path) -> Result<Key> {
    if let Some(key) = kept_key()? {
        return Ok(key);
    }
    let directory = path.parent().context("the secrets' file has no folder")?;
    let _held = unifyterm_process::Lock::take_within(directory, "secrets", KEY_WAIT)
        .context("lock secrets.lock")?
        .context("another UnifyTerm is making the master key: try again")?;
    // Another may have made it while this waited.
    if let Some(key) = kept_key()? {
        return Ok(key);
    }
    if sealed_before(path)? {
        bail!(
            "the master key is no longer in the keychain, and the secrets in {} cannot be opened without it: \
             remove that file to begin again (passwords and sign-ins are then asked for again)",
            path.display()
        );
    }
    let key = Key::random()?;
    entry()?.set_password(&BASE64.encode(key.0)).map_err(|error| keychain(&error))?;
    let back = kept_key()?.context("the keychain did not keep the master key")?;
    if back.0 != key.0 {
        bail!("the keychain gave back another master key than it was given");
    }
    Ok(key)
}

fn entry() -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, KEY_ENTRY).map_err(|error| keychain(&error))
}

/// The master key in the keychain, if one is there.
fn kept_key() -> Result<Option<Key>> {
    let text = match entry()?.get_password() {
        Ok(text) => text,
        Err(keyring::Error::NoEntry) => return Ok(None),
        Err(error) => return Err(keychain(&error)),
    };
    let bytes = BASE64.decode(text.trim()).ok().and_then(|bytes| <[u8; KEY_BYTES]>::try_from(bytes).ok());
    bytes
        .map(|bytes| Some(Key(bytes)))
        .context("the keychain's entry unifyterm/master-key is not a key UnifyTerm wrote")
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

/// Whether secrets were kept at `path` (with a key, which a new one would not open).
fn sealed_before(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let db = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
    let table: Option<String> = db
        .query_row("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'secrets'", [], |row| row.get(0))
        .optional()?;
    if table.is_none() {
        return Ok(false);
    }
    Ok(db.query_row("SELECT EXISTS (SELECT 1 FROM secrets)", [], |row| row.get(0))?)
}

/// The secrets, open: each read and written by its owner (`mail`, `plugin:feishu`) and name.
pub struct Secrets {
    db: Connection,
    cipher: XChaCha20Poly1305,
    path: PathBuf,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secrets({})", self.path.display())
    }
}

impl Secrets {
    fn open_with(path: &Path, key: &Key) -> Result<Self> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory).with_context(|| format!("make {}", directory.display()))?;
        }
        let db = Connection::open(path).with_context(|| format!("open {}", path.display()))?;
        db.busy_timeout(BUSY_WAIT)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS secrets (
                owner TEXT NOT NULL,
                name TEXT NOT NULL,
                nonce BLOB NOT NULL,
                sealed BLOB NOT NULL,
                PRIMARY KEY (owner, name)
            );",
        )
        .with_context(|| format!("ready {}", path.display()))?;
        let secrets = Self { db, cipher: XChaCha20Poly1305::new(&key.0.into()), path: path.to_owned() };
        secrets.check()?;
        Ok(secrets)
    }

    /// The key opens what is kept: the row of no owner, written the first time, is read with it.
    fn check(&self) -> Result<()> {
        let (nonce, sealed) = self.seal("", "", CHECK)?;
        self.db.execute(
            "INSERT OR IGNORE INTO secrets (owner, name, nonce, sealed) VALUES ('', '', ?1, ?2)",
            params![nonce, sealed],
        )?;
        let opened = self.read("", "")?.and_then(|(nonce, sealed)| self.unseal("", "", &nonce, &sealed).ok());
        if opened.as_deref() != Some(CHECK) {
            bail!(
                "the master key does not open the secrets in {}: secrets.key_command prints another key than \
                 they were kept with, or the keychain's key changed",
                self.path.display()
            );
        }
        Ok(())
    }

    /// The secret `name` of `owner`, if one is kept.
    pub fn get(&self, owner: &str, name: &str) -> Result<Option<String>> {
        check_name(owner, name)?;
        let Some((nonce, sealed)) = self.read(owner, name)? else { return Ok(None) };
        let open = self.unseal(owner, name, &nonce, &sealed)?;
        String::from_utf8(open).map(Some).context("a secret that is not text")
    }

    /// Keeps `value` as the secret `name` of `owner`, in place of the one before.
    pub fn set(&self, owner: &str, name: &str, value: &str) -> Result<()> {
        check_name(owner, name)?;
        if value.len() > VALUE_MOST {
            bail!("a secret of {} bytes: more than the {VALUE_MOST} kept", value.len());
        }
        let (nonce, sealed) = self.seal(owner, name, value.as_bytes())?;
        self.db.execute(
            "INSERT INTO secrets (owner, name, nonce, sealed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (owner, name) DO UPDATE SET nonce = excluded.nonce, sealed = excluded.sealed",
            params![owner, name, nonce, sealed],
        )?;
        Ok(())
    }

    /// Takes the secret away; none kept is not an error.
    pub fn delete(&self, owner: &str, name: &str) -> Result<()> {
        check_name(owner, name)?;
        self.db.execute("DELETE FROM secrets WHERE owner = ?1 AND name = ?2", params![owner, name])?;
        Ok(())
    }

    /// Takes away every secret of `owner` (a plugin removed).
    pub fn forget_owner(&self, owner: &str) -> Result<()> {
        if owner.is_empty() {
            bail!("a secret with no owner");
        }
        self.db.execute("DELETE FROM secrets WHERE owner = ?1", params![owner])?;
        Ok(())
    }

    fn read(&self, owner: &str, name: &str) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
        Ok(self
            .db
            .query_row(
                "SELECT nonce, sealed FROM secrets WHERE owner = ?1 AND name = ?2",
                params![owner, name],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    fn seal(&self, owner: &str, name: &str, value: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut nonce = [0; NONCE_BYTES];
        getrandom::fill(&mut nonce).map_err(|error| anyhow::anyhow!("no random bytes from the system: {error}"))?;
        let aad = bound(owner, name);
        let sealed = self
            .cipher
            .encrypt(&XNonce::from(nonce), Payload { msg: value, aad: &aad })
            .map_err(|_| anyhow::anyhow!("a secret could not be sealed"))?;
        Ok((nonce.to_vec(), sealed))
    }

    fn unseal(&self, owner: &str, name: &str, nonce: &[u8], sealed: &[u8]) -> Result<Vec<u8>> {
        let nonce = <[u8; NONCE_BYTES]>::try_from(nonce).ok().context("a secret's nonce is not 24 bytes")?;
        let aad = bound(owner, name);
        self.cipher.decrypt(&XNonce::from(nonce), Payload { msg: sealed, aad: &aad }).map_err(|_| {
            anyhow::anyhow!(
                "the secret {name:?} of {owner:?} does not open: it was changed, or sealed with another key"
            )
        })
    }
}

/// What a secret is bound to: its owner and name, so that one moved to another's row does not open.
/// The owner's length first: `("a", "bc")` and `("ab", "c")` are bound apart.
fn bound(owner: &str, name: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(8 + owner.len() + name.len());
    aad.extend_from_slice(&u64::try_from(owner.len()).unwrap_or(u64::MAX).to_le_bytes());
    aad.extend_from_slice(owner.as_bytes());
    aad.extend_from_slice(name.as_bytes());
    aad
}

fn check_name(owner: &str, name: &str) -> Result<()> {
    if owner.is_empty() {
        bail!("a secret with no owner");
    }
    if name.is_empty() {
        bail!("a secret with no name");
    }
    if name.len() > NAME_MOST {
        bail!("a secret's name of {} bytes: more than {NAME_MOST}", name.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        Key::from_text(text).expect("a key")
    }

    fn opened(folder: &Path, text: &str) -> Result<Secrets> {
        Keeper::given(folder.join(FILE), key(text)).open()
    }

    #[test]
    fn a_secret_kept_is_read_back_changed_and_taken_away() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        assert_eq!(secrets.get("mail", "me@example.com").expect("read"), None, "none kept");
        secrets.set("mail", "me@example.com", "s3cret").expect("kept");
        assert_eq!(secrets.get("mail", "me@example.com").expect("read").as_deref(), Some("s3cret"));
        secrets.set("mail", "me@example.com", "other").expect("kept again");
        assert_eq!(secrets.get("mail", "me@example.com").expect("read").as_deref(), Some("other"), "in place");
        secrets.delete("mail", "me@example.com").expect("taken away");
        secrets.delete("mail", "me@example.com").expect("none kept is no error");
        assert_eq!(secrets.get("mail", "me@example.com").expect("read"), None);
        drop(secrets);
        let again = opened(folder.path(), "a long enough key text").expect("opened again");
        again.set("plugin:feishu", "token", "t").expect("kept");
        drop(again);
        let third = opened(folder.path(), "a long enough key text").expect("and again");
        assert_eq!(third.get("plugin:feishu", "token").expect("read").as_deref(), Some("t"), "kept across opens");
    }

    #[test]
    fn owners_are_apart_and_a_row_moved_to_another_does_not_open() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        secrets.set("plugin:a", "token", "of a").expect("kept");
        secrets.set("plugin:b", "token", "of b").expect("kept");
        assert_eq!(secrets.get("plugin:a", "token").expect("read").as_deref(), Some("of a"));
        assert_eq!(secrets.get("plugin:b", "token").expect("read").as_deref(), Some("of b"));
        secrets.db.execute("DELETE FROM secrets WHERE owner = 'plugin:b'", []).expect("b's taken away");
        secrets.db.execute("UPDATE secrets SET owner = 'plugin:b' WHERE owner = 'plugin:a'", []).expect("moved");
        let moved = format!("{:#}", secrets.get("plugin:b", "token").expect_err("does not open"));
        assert!(moved.contains("does not open"), "{moved}");
        assert_ne!(bound("a", "bc"), bound("ab", "c"), "owner and name are bound apart");
        secrets.set("plugin:a", "token", "again").expect("kept");
        secrets.set("plugin:a", "refresh", "r").expect("kept");
        secrets.set("plugin:ab", "token", "kept").expect("kept");
        secrets.forget_owner("plugin:a").expect("taken away");
        assert_eq!(secrets.get("plugin:a", "token").expect("read"), None);
        assert_eq!(secrets.get("plugin:a", "refresh").expect("read"), None);
        assert_eq!(secrets.get("plugin:ab", "token").expect("read").as_deref(), Some("kept"), "not another's");
    }

    #[test]
    fn the_file_holds_no_secret_and_a_changed_byte_is_found() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        secrets.set("mail", "me", "plain-words-to-find").expect("kept");
        secrets.set("mail", "you", "plain-words-to-find").expect("kept");
        let rows: Vec<(Vec<u8>, Vec<u8>)> = secrets
            .db
            .prepare("SELECT nonce, sealed FROM secrets WHERE owner = 'mail'")
            .expect("a query")
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .expect("rows")
            .collect::<rusqlite::Result<_>>()
            .expect("read");
        assert_ne!(rows[0], rows[1], "the same secret twice: two nonces, two sealings");
        drop(secrets);
        let bytes = std::fs::read(folder.path().join(FILE)).expect("the file");
        assert!(!bytes.windows(19).any(|window| window == b"plain-words-to-find"), "sealed in the file");
        let db = Connection::open(folder.path().join(FILE)).expect("open");
        db.execute("UPDATE secrets SET sealed = sealed || x'00' WHERE owner = 'mail' AND name = 'me'", [])
            .expect("changed");
        drop(db);
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        assert!(secrets.get("mail", "me").is_err(), "a changed secret does not open");
        assert_eq!(secrets.get("mail", "you").expect("read").as_deref(), Some("plain-words-to-find"), "the others do");
    }

    #[test]
    fn another_key_does_not_open_what_was_kept() {
        let folder = tempfile::tempdir().expect("a folder");
        opened(folder.path(), "a long enough key text").expect("open").set("mail", "me", "x").expect("kept");
        let other = format!("{:#}", opened(folder.path(), "another key, also long").expect_err("refused"));
        assert!(other.contains("does not open the secrets"), "{other}");
        assert!(opened(folder.path(), "a long enough key text").is_ok(), "the right key still does");
    }

    #[test]
    fn a_key_text_is_long_enough_and_makes_the_same_key_each_time() {
        assert!(Key::from_text("short").is_err(), "too short to be a key");
        assert!(Key::from_text("   fifteen chars   ").is_err(), "spaces around are not counted");
        assert_eq!(key("sixteen chars ok").0, key(" sixteen chars ok\n").0, "the same text, the same key");
        assert_ne!(key("sixteen chars ok").0, key("sixteen chars OK").0);
        assert!(!format!("{:?}", key("sixteen chars ok")).contains("16"), "a key is never written out");
    }

    #[test]
    fn a_key_command_is_run_and_what_it_prints_is_the_key() {
        let folder = tempfile::tempdir().expect("a folder");
        let echo: Vec<String> = if cfg!(windows) {
            ["cmd", "/c", "echo a key from the password manager"].map(String::from).to_vec()
        } else {
            ["sh", "-c", "echo 'a key from the password manager'"].map(String::from).to_vec()
        };
        let path = folder.path().join(FILE);
        Keeper::at(path.clone(), &echo).open().expect("open").set("mail", "me", "x").expect("kept");
        let same = Keeper::given(path.clone(), key("a key from the password manager")).open().expect("the same key");
        assert_eq!(same.get("mail", "me").expect("read").as_deref(), Some("x"));
        let missing = vec!["no-such-program-anywhere".to_owned()];
        let said = format!("{:#}", Keeper::at(path, &missing).open().expect_err("no key"));
        assert!(said.contains("secrets.key_command") && said.contains("was not found"), "{said}");
        assert!(matches!(Keeper::at(PathBuf::new(), &[" ".into()]).key, KeyFrom::Keychain), "a blank word: none");
    }

    #[test]
    fn names_and_secrets_have_limits() {
        let folder = tempfile::tempdir().expect("a folder");
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        assert!(secrets.set("", "x", "v").is_err(), "no owner");
        assert!(secrets.set("mail", "", "v").is_err(), "no name");
        assert!(secrets.set("mail", &"n".repeat(NAME_MOST + 1), "v").is_err(), "a name too long");
        assert!(secrets.set("mail", &"n".repeat(NAME_MOST), "v").is_ok(), "the longest name");
        assert!(secrets.set("mail", "big", &"v".repeat(VALUE_MOST + 1)).is_err(), "a secret too big");
        assert!(secrets.set("mail", "big", &"v".repeat(VALUE_MOST)).is_ok(), "the biggest");
        assert!(secrets.get("", "").is_err(), "the check row is no one's to read");
        assert!(secrets.forget_owner("").is_err(), "nor to take away");
    }

    #[test]
    fn a_damaged_file_odd_values_and_two_first_opens_at_once() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join(FILE);
        std::fs::write(&path, b"not a database, only words, long enough to be read as a header").expect("written");
        let damaged = format!("{:#}", opened(folder.path(), "a long enough key text").expect_err("refused"));
        assert!(damaged.contains("secrets.db"), "names the file: {damaged}");
        std::fs::remove_file(&path).expect("removed");
        let secrets = opened(folder.path(), "a long enough key text").expect("open");
        secrets.set("mail", "empty", "").expect("an empty secret");
        assert_eq!(secrets.get("mail", "empty").expect("read").as_deref(), Some(""), "kept as empty, not as none");
        secrets.set("plugin:飞书", "令牌 🔑", "密码\n第二行\0end").expect("any text");
        assert_eq!(secrets.get("plugin:飞书", "令牌 🔑").expect("read").as_deref(), Some("密码\n第二行\0end"));
        drop(secrets);
        let other = tempfile::tempdir().expect("a folder");
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let path = other.path().to_owned();
                std::thread::spawn(move || opened(&path, "a long enough key text").map(|_| ()))
            })
            .collect();
        for thread in threads {
            thread.join().expect("a thread").expect("each first open works");
        }
        let rows: i64 = Connection::open(other.path().join(FILE))
            .expect("open")
            .query_row("SELECT COUNT(*) FROM secrets", [], |row| row.get(0))
            .expect("counted");
        assert_eq!(rows, 1, "one check row however many opened it first");
    }

    #[test]
    fn a_file_with_secrets_counts_as_sealed_before() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join(FILE);
        assert!(!sealed_before(&path).expect("none"), "no file");
        std::fs::write(&path, b"").expect("an empty file");
        assert!(!sealed_before(&path).expect("empty"), "an empty file");
        drop(opened(folder.path(), "a long enough key text").expect("open"));
        assert!(sealed_before(&path).expect("read"), "a file opened once holds the check row");
    }
}

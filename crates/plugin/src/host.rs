//! What a plugin may ask of UnifyTerm (`docs/plan-plugins.md`, section 8), and the rules each ask
//! keeps to: its own secrets (`secret/get`, `secret/set`, `secret/delete`: sealed in UnifyTerm's
//! secrets, apart from every other plugin's and the mail's), the system's browser or the program
//! the system opens a file with (`host/open`: an `http` or `https` address, or a file or folder
//! that is there, given whole; only within [`OPEN_WITHIN`] of the person running one of its
//! actions, once for each), and asking the person whether to go on
//! (`person/confirm`: only from a tool, where the agent's program can ask; [`crate::confirm`]).
//!
//! Asked while UnifyTerm waits for one of its answers too: a plugin that needs its token to answer
//! asks for it first.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use unifyterm_secrets::Keeper;

use crate::confirm::{Answered, Asked, Confirm};
use crate::types::{HostOpen, SecretGot, SecretName, SecretSet};
use crate::wire::{INVALID_PARAMS, METHOD_NOT_FOUND, RpcError};

/// How long after the person ran one of its actions a plugin may open the browser, or a file.
pub const OPEN_WITHIN: Duration = Duration::from_secs(10);
/// JSON-RPC's code for an ask UnifyTerm understood and refused, or could not do.
pub const REFUSED: i64 = -32000;
/// The longest address, or path, opened.
const URL_MOST: usize = 8 * 1024;

/// What a plugin asked UnifyTerm to open, and was let.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open {
    /// An address, for the system's browser.
    Url(String),
    /// A file or folder, for the program the system opens it with (a folder: its file manager).
    Path(PathBuf),
}

/// What is shared with the side that runs the plugin: when the person last ran one of its
/// actions, and what to open.
#[derive(Debug, Default)]
struct Shared {
    acted: Option<Instant>,
    opens: Vec<Open>,
}

/// Answers a plugin's asks.
#[derive(Debug, Clone)]
pub struct Host {
    /// Its secrets' owner: `plugin:` and its name in the settings (two accounts, two names).
    owner: String,
    /// Where its secrets are; none: it keeps none (`ut plugin check` without settings).
    secrets: Option<Keeper>,
    shared: Arc<Mutex<Shared>>,
    /// Whether it may ask the person, and how (`person/confirm`); by default it cannot.
    confirm: Confirm,
}

/// The secrets' owner of the plugin `name` (as the settings name it).
#[must_use]
pub fn owner(name: &str) -> String {
    format!("plugin:{name}")
}

impl Host {
    /// The host of the plugin `name` (as the settings name it), its secrets with `secrets`.
    #[must_use]
    pub fn new(name: &str, secrets: Option<Keeper>) -> Self {
        Self { owner: owner(name), secrets, shared: Arc::default(), confirm: Confirm::default() }
    }

    /// The same, the person asked through `confirm` when the plugin asks from a tool.
    #[must_use]
    pub fn asking(self, confirm: Confirm) -> Self {
        Self { confirm, ..self }
    }

    /// Whether it may ask the person, and how: opened for each call of one of its tools.
    #[must_use]
    pub fn confirm(&self) -> &Confirm {
        &self.confirm
    }

    /// The person ran one of its actions now: it may open the browser, or a file, for a moment.
    pub fn acted(&self) {
        self.shared().acted = Some(Instant::now());
    }

    /// What it asked to open, and was let, since the last time.
    #[must_use]
    pub fn opens(&self) -> Vec<Open> {
        std::mem::take(&mut self.shared().opens)
    }

    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The answer to the plugin's ask `method` with `params`, or why there is none.
    pub fn serve(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        match method {
            "secret/get" => {
                let asked: SecretName = read(method, params)?;
                let value = self.secrets(|secrets, owner| secrets.get(owner, &asked.name))?;
                answer(&SecretGot { value })
            }
            "secret/set" => {
                let asked: SecretSet = read(method, params)?;
                self.secrets(|secrets, owner| secrets.set(owner, &asked.name, &asked.value))?;
                Ok(Value::Null)
            }
            "secret/delete" => {
                let asked: SecretName = read(method, params)?;
                self.secrets(|secrets, owner| secrets.delete(owner, &asked.name))?;
                Ok(Value::Null)
            }
            "host/open" => {
                let asked: HostOpen = read(method, params)?;
                let open = match (asked.url, asked.path) {
                    (Some(url), None) => web(url)?,
                    (None, Some(path)) => there(path)?,
                    _ => {
                        return Err(RpcError {
                            code: INVALID_PARAMS,
                            message: "host/open: give exactly one of url and path".to_owned(),
                        });
                    }
                };
                self.open(open)?;
                Ok(Value::Null)
            }
            "person/confirm" => {
                let asked: Asked = read(method, params)?;
                answer(&Answered { answer: self.confirm.ask(&asked) })
            }
            other => Err(RpcError { code: METHOD_NOT_FOUND, message: format!("{other}: not offered") }),
        }
    }

    /// One of its secrets, read for UnifyTerm's own use (an entry's secret field, before it is
    /// changed); none when there is none.
    pub(crate) fn secret(&self, name: &str) -> Result<Option<String>, String> {
        self.secrets(|secrets, owner| secrets.get(owner, name)).map_err(|error| error.message)
    }

    /// One of its secrets kept, for UnifyTerm's own use (an entry's secret field).
    pub(crate) fn keep_secret(&self, name: &str, value: &str) -> Result<(), String> {
        self.secrets(|secrets, owner| secrets.set(owner, name, value)).map_err(|error| error.message)
    }

    /// One of its secrets taken away, for UnifyTerm's own use (an entry removed, or refused).
    pub(crate) fn forget_secret(&self, name: &str) -> Result<(), String> {
        self.secrets(|secrets, owner| secrets.delete(owner, name)).map_err(|error| error.message)
    }

    /// Does `work` with its secrets open.
    fn secrets<T>(
        &self,
        work: impl FnOnce(&unifyterm_secrets::Secrets, &str) -> anyhow::Result<T>,
    ) -> Result<T, RpcError> {
        let keeper = self.secrets.as_ref().ok_or_else(|| refused("no secrets are kept here"))?;
        let secrets = keeper.open().map_err(|error| refused(&format!("{error:#}")))?;
        work(&secrets, &self.owner).map_err(|error| refused(&format!("{error:#}")))
    }

    /// Lets `open` be opened when the person ran an action just now; the action lets one thing be
    /// opened.
    fn open(&self, open: Open) -> Result<(), RpcError> {
        let mut shared = self.shared();
        if shared.acted.is_none_or(|acted| acted.elapsed() > OPEN_WITHIN) {
            return Err(refused("it is opened only just after the person runs one of the plugin's actions"));
        }
        shared.acted = None;
        shared.opens.push(open);
        Ok(())
    }
}

/// `url` to open, when it is a web address.
fn web(url: String) -> Result<Open, RpcError> {
    let lower = url.to_ascii_lowercase();
    let web = (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.len() <= URL_MOST
        && !url.chars().any(char::is_control);
    if web { Ok(Open::Url(url)) } else { Err(refused("only an http or https address is opened")) }
}

/// `path` to open, when it is a whole path to a file or folder that is there. It is given to the
/// system as a path, never in a shell's words.
fn there(path: String) -> Result<Open, RpcError> {
    if path.len() > URL_MOST || path.chars().any(char::is_control) {
        return Err(refused("a path is opened only when it is a path"));
    }
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(refused(&format!("{} is not a whole path (from the top of a drive)", path.display())));
    }
    if !Path::exists(&path) {
        return Err(refused(&format!("there is nothing at {}", path.display())));
    }
    Ok(Open::Path(path))
}

fn read<T: DeserializeOwned>(method: &str, params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params)
        .map_err(|error| RpcError { code: INVALID_PARAMS, message: format!("{method}: {error}") })
}

fn answer(value: &impl Serialize) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|error| refused(&error.to_string()))
}

fn refused(why: &str) -> RpcError {
    RpcError { code: REFUSED, message: why.to_owned() }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn keeper(folder: &std::path::Path) -> Keeper {
        let key = unifyterm_secrets::Key::from_text("a long enough key text").expect("a key");
        Keeper::given(folder.join(unifyterm_secrets::FILE), key)
    }

    #[test]
    fn a_plugin_keeps_its_own_secrets_apart_from_another_s() {
        let folder = tempfile::tempdir().expect("a folder");
        let feishu = Host::new("feishu", Some(keeper(folder.path())));
        let other = Host::new("github", Some(keeper(folder.path())));
        assert_eq!(feishu.serve("secret/get", json!({"name": "token"})), Ok(json!({"value": null})), "none yet");
        assert_eq!(feishu.serve("secret/set", json!({"name": "token", "value": "t1"})), Ok(Value::Null));
        assert_eq!(feishu.serve("secret/get", json!({"name": "token"})), Ok(json!({"value": "t1"})));
        assert_eq!(other.serve("secret/get", json!({"name": "token"})), Ok(json!({"value": null})), "not another's");
        let opened = keeper(folder.path()).open().expect("open");
        assert_eq!(opened.get("plugin:feishu", "token").expect("read").as_deref(), Some("t1"), "under its own name");
        assert_eq!(opened.get("mail", "token").expect("read"), None);
        assert_eq!(feishu.serve("secret/delete", json!({"name": "token"})), Ok(Value::Null));
        assert_eq!(feishu.serve("secret/get", json!({"name": "token"})), Ok(json!({"value": null})), "taken away");
    }

    #[test]
    fn an_ask_it_cannot_take_says_why() {
        let folder = tempfile::tempdir().expect("a folder");
        let host = Host::new("feishu", Some(keeper(folder.path())));
        let code = |method: &str, params: Value| host.serve(method, params).expect_err(method).code;
        assert_eq!(code("secret/get", json!({})), INVALID_PARAMS, "no name");
        assert_eq!(code("secret/set", json!({"name": "x"})), INVALID_PARAMS, "no value");
        assert_eq!(code("secret/set", json!({"name": "", "value": "v"})), REFUSED, "a name of nothing");
        assert_eq!(code("secret/set", json!({"name": "x", "value": "v".repeat(70_000)})), REFUSED, "too big");
        assert_eq!(code("files/delete", json!({})), METHOD_NOT_FOUND);
        assert_eq!(code("secret/set", json!({"name": "x", "value": 5})), INVALID_PARAMS, "a value not text");
        assert_eq!(code("secret/get", Value::Null), INVALID_PARAMS, "no params at all");
        assert_eq!(code("host/open", json!({"url": ["https://x.com"]})), INVALID_PARAMS);
        assert_eq!(code("host/open", json!({"path": 5})), INVALID_PARAMS, "a path not text");
        assert_eq!(code("person/confirm", json!({})), INVALID_PARAMS, "no message");
        assert_eq!(
            host.serve("person/confirm", json!({"message": "Delete?"})),
            Ok(json!({"answer": "cannot"})),
            "a host that cannot ask: the window's"
        );
        let none = Host::new("feishu", None);
        let said = none.serve("secret/get", json!({"name": "token"})).expect_err("none kept here");
        assert_eq!((said.code, said.message.as_str()), (REFUSED, "no secrets are kept here"));
    }

    #[test]
    fn the_browser_opens_a_web_address_once_just_after_an_action() {
        let host = Host::new("feishu", None);
        let open = |url: &str| host.serve("host/open", json!({"url": url}));
        assert_eq!(open("https://example.com/login").expect_err("no action yet").code, REFUSED);
        host.acted();
        for bad in ["file:///etc/passwd", "javascript:alert(1)", "calc.exe", "https://x\n.com", "  https://x.com"] {
            assert_eq!(open(bad).expect_err(bad).code, REFUSED, "{bad}");
        }
        let longest = format!("https://example.com/{}", "a".repeat(URL_MOST - 20));
        assert_eq!(open(&format!("{longest}a")).expect_err("too long").code, REFUSED, "one byte too long");
        assert_eq!(open("HTTPS://example.com/login"), Ok(Value::Null), "after an action");
        assert_eq!(open("https://example.com/again").expect_err("once").code, REFUSED, "one address an action");
        assert_eq!(host.opens(), [Open::Url("HTTPS://example.com/login".into())]);
        assert!(host.opens().is_empty(), "given once");
        host.acted();
        assert_eq!(open(&longest), Ok(Value::Null), "the longest address");
        assert_eq!(host.opens(), [Open::Url(longest)]);
        host.shared().acted = Some(Instant::now().checked_sub(OPEN_WITHIN + Duration::from_secs(1)).expect("then"));
        assert_eq!(open("https://example.com/late").expect_err("too late").code, REFUSED);
    }

    #[test]
    fn a_file_or_folder_that_is_there_opens_once_just_after_an_action() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = folder.path().join("notes.txt");
        std::fs::write(&file, "x").expect("a file");
        let host = Host::new("files", None);
        let open = |path: &Path| host.serve("host/open", json!({"path": path}));
        assert_eq!(open(&file).expect_err("no action yet").code, REFUSED);
        host.acted();
        let missing = folder.path().join("gone.txt");
        let said = open(&missing).expect_err("not there");
        assert_eq!((said.code, said.message), (REFUSED, format!("there is nothing at {}", missing.display())));
        for bad in [Path::new("notes.txt"), Path::new("./notes.txt"), Path::new("")] {
            assert_eq!(open(bad).expect_err("not whole").code, REFUSED, "{}", bad.display());
        }
        #[cfg(windows)]
        assert_eq!(open(Path::new("/Windows")).expect_err("no drive").code, REFUSED, "a path from no drive's top");
        let broken = format!("{}\n", file.display());
        assert_eq!(host.serve("host/open", json!({"path": broken})).expect_err("a line end").code, REFUSED);
        assert_eq!(open(&file), Ok(Value::Null), "after an action");
        assert_eq!(open(folder.path()).expect_err("once").code, REFUSED, "one thing an action, a file or an address");
        assert_eq!(host.opens(), [Open::Path(file.clone())]);
        host.acted();
        assert_eq!(open(folder.path()), Ok(Value::Null), "a folder");
        assert_eq!(host.opens(), [Open::Path(folder.path().to_path_buf())]);
        host.acted();
        let both = host.serve("host/open", json!({"url": "https://example.com", "path": file}));
        assert_eq!(both.expect_err("both").code, INVALID_PARAMS, "exactly one");
        assert_eq!(host.serve("host/open", json!({})).expect_err("neither").code, INVALID_PARAMS);
        assert_eq!(open(&file), Ok(Value::Null), "the action is not used up by an ask it refused");
    }
}

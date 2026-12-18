//! UnifyTerm's plugin protocol (`docs/plan-plugins.md`).
//!
//! A plugin is a program of its own. UnifyTerm starts it and the two speak JSON-RPC 2.0 on its
//! standard input and output, one message a line. The plugin gives data and actions; UnifyTerm
//! draws them, with the keys of the mail. Here: the messages ([`types`]), what a plugin says it
//! offers and the rules that holds to ([`manifest`]), the keys UnifyTerm takes before an action's
//! ([`keys`]), the lines on the wire ([`wire`]), UnifyTerm's
//! side of a plugin ([`client`]) and what it may ask of UnifyTerm ([`host`]), keeping one running
//! ([`runtime`]), its tools for agents ([`tools`]) and `on_new` ([`hook`]).
//! Drawing a plugin's views is the window's.

pub mod client;
pub mod confirm;
pub mod entries;
pub mod hook;
pub mod host;
pub mod keys;
pub mod made;
pub mod manifest;
pub mod runtime;
pub mod schema;
pub mod sent;
pub mod serve;
pub mod source;
pub mod tools;
pub mod types;
pub mod wire;

/// The protocol's version. A change that an older plugin or UnifyTerm would misread adds one.
pub const PROTOCOL: u32 = 1;

/// The plugin `name`'s own folder in UnifyTerm's data directory (`dataDir`): what it keeps, the
/// files it hands over. `name` is its name in the settings, which keeps the rules of a name.
#[must_use]
pub fn folder(data: &std::path::Path, name: &str) -> std::path::PathBuf {
    data.join("plugins").join(name)
}

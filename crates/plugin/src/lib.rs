//! UnifyTerm's plugin protocol (`docs/plan-plugins.md`).
//!
//! A plugin is a program of its own. UnifyTerm starts it and the two speak JSON-RPC 2.0 on its
//! standard input and output, one message a line. The plugin gives data and actions; UnifyTerm
//! draws them, with the keys of the mail. This crate is the protocol alone: the messages
//! ([`types`]), what a plugin says it offers and the rules that holds to ([`manifest`]), and the
//! lines on the wire ([`wire`]). Starting plugins and drawing their views are UnifyTerm's.

pub mod client;
pub mod manifest;
pub mod runtime;
pub mod types;
pub mod wire;

/// The protocol's version. A change that an older plugin or UnifyTerm would misread adds one.
pub const PROTOCOL: u32 = 1;

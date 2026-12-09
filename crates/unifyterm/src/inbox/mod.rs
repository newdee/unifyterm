//! An inbox, as the window draws it: a side, a list, a conversation and what is being written,
//! taken by the same keys. The mail's view is one; a plugin's is to be another
//! (`docs/plan-plugins.md`). What is shown comes from the inbox's source (the mail's store, a
//! plugin); how it is taken ([`keys`]) and drawn ([`look`]) is here.

pub(crate) mod body;
pub(crate) mod files;
pub(crate) mod keys;
pub(crate) mod look;
pub(crate) mod page;

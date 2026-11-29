//! An inbox, as the window draws it: a side, a list, a conversation and what is being written,
//! taken by the same keys. The mail's view is one; a plugin's is to be another
//! (`docs/plan-plugins.md`). What is shown comes from the inbox's source (the mail's store, a
//! plugin); how it is taken is here ([`keys`]), and how it is drawn is to come here too.

pub(crate) mod keys;

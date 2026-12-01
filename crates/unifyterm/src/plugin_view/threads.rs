//! The conversations read, kept: one chosen again shows at once as it was read last, while the
//! plugin is asked for it anew (that can take a while: a chat's server is asked).

use std::collections::VecDeque;

use unifyterm_plugin::types::Thread;

/// The most conversations kept; the one read longest ago goes first.
pub(crate) const KEPT_MOST: usize = 50;

/// The conversations read, each with the view it was read in, the one read last at the end.
#[derive(Debug, Clone, Default)]
pub(crate) struct Kept {
    threads: VecDeque<(String, Thread)>,
}

impl Kept {
    /// The conversation `id` of `view`, as it was read last.
    pub(crate) fn get(&self, view: &str, id: &str) -> Option<&Thread> {
        self.threads.iter().find(|(kept_view, thread)| kept_view == view && thread.id == id).map(|(_, thread)| thread)
    }

    /// `thread`, read in `view`, kept in place of what was kept of it; past [`KEPT_MOST`], the one
    /// read longest ago goes.
    pub(crate) fn keep(&mut self, view: &str, thread: Thread) {
        self.threads.retain(|(kept_view, kept)| !(kept_view == view && kept.id == thread.id));
        self.threads.push_back((view.to_owned(), thread));
        while self.threads.len() > KEPT_MOST {
            self.threads.pop_front();
        }
    }

    /// Nothing kept: another run of the plugin may not give what the one before gave.
    pub(crate) fn clear(&mut self) {
        self.threads.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.threads.len()
    }
}

/// Where the cursor goes as the conversation read replaces what shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cursor {
    /// On the message it was on (read again in place).
    Kept,
    /// On the last message when it was on the last, or nothing of this conversation showed (it
    /// was just chosen); else on the message it was on.
    FollowsLast,
}

/// The place of the cursor in `got` once it replaces `shown` (with the cursor at `at`): on the
/// same message when it is still there, as `cursor` says; else on the last.
pub(crate) fn cursor_after(shown: Option<&Thread>, at: usize, got: &Thread, cursor: Cursor) -> usize {
    let last = got.messages.len().saturating_sub(1);
    let Some(shown) = shown.filter(|shown| shown.id == got.id) else { return last };
    if cursor == Cursor::FollowsLast && at + 1 >= shown.messages.len() {
        return last;
    }
    shown.messages.get(at).and_then(|was| got.messages.iter().position(|message| message.id == was.id)).unwrap_or(last)
}

#[cfg(test)]
mod tests {
    use unifyterm_plugin::types::Message;

    use super::*;

    fn thread(id: &str, messages: &[&str]) -> Thread {
        Thread {
            id: id.to_owned(),
            title: id.to_owned(),
            messages: messages
                .iter()
                .map(|message| Message { id: (*message).to_owned(), text: (*message).to_owned(), ..Message::default() })
                .collect(),
            ..Thread::default()
        }
    }

    #[test]
    fn a_conversation_is_kept_by_its_view_and_its_id_the_last_read_in_place() {
        let mut kept = Kept::default();
        kept.keep("chats", thread("a", &["1"]));
        kept.keep("chats", thread("b", &["1"]));
        kept.keep("others", thread("a", &["x"]));
        kept.keep("chats", thread("a", &["1", "2"]));
        assert_eq!(kept.len(), 3, "a read again is in place of the one before");
        assert_eq!(kept.get("chats", "a").map(|thread| thread.messages.len()), Some(2), "the last read");
        assert_eq!(kept.get("others", "a").map(|thread| thread.messages[0].id.as_str()), Some("x"), "by view");
        assert!(kept.get("chats", "c").is_none());
        kept.clear();
        assert!(kept.get("chats", "a").is_none());
    }

    #[test]
    fn past_the_most_the_one_read_longest_ago_goes() {
        let mut kept = Kept::default();
        for at in 0..=KEPT_MOST {
            kept.keep("chats", thread(&at.to_string(), &["1"]));
        }
        assert_eq!(kept.len(), KEPT_MOST);
        assert!(kept.get("chats", "0").is_none(), "the first read went");
        assert!(kept.get("chats", "1").is_some() && kept.get("chats", &KEPT_MOST.to_string()).is_some());
        // Read again: the newest, so not the next to go.
        kept.keep("chats", thread("1", &["1"]));
        kept.keep("chats", thread("new", &["1"]));
        assert!(kept.get("chats", "1").is_some() && kept.get("chats", "2").is_none());
    }

    #[test]
    fn the_cursor_follows_the_last_or_stays_on_its_message() {
        let old = thread("a", &["1", "2", "3"]);
        let new = thread("a", &["1", "2", "3", "4"]);
        assert_eq!(cursor_after(None, 0, &new, Cursor::FollowsLast), 3, "nothing showed: the last");
        assert_eq!(cursor_after(Some(&thread("b", &["9"])), 0, &new, Cursor::Kept), 3, "another conversation showed");
        // Its messages' ids may be the same as this one's (numbered in each chat): not looked at.
        assert_eq!(cursor_after(Some(&thread("b", &["1", "2"])), 0, &new, Cursor::Kept), 3, "another, same ids");
        assert_eq!(cursor_after(Some(&old), 2, &new, Cursor::FollowsLast), 3, "on the last: on the new last");
        assert_eq!(cursor_after(Some(&old), 1, &new, Cursor::FollowsLast), 1, "moved up: stays");
        assert_eq!(cursor_after(Some(&old), 2, &new, Cursor::Kept), 2, "read again in place: stays");
        assert_eq!(
            cursor_after(Some(&old), 1, &thread("a", &["1", "3"]), Cursor::Kept),
            1,
            "its message gone: the last"
        );
        assert_eq!(cursor_after(Some(&old), 0, &thread("a", &[]), Cursor::Kept), 0, "nothing in it");
    }
}

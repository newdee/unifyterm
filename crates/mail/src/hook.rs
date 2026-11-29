//! `mail.on_new`: a program run for each new mail from someone else. Its
//! words may hold `{thread}`, `{from}`, `{subject}`, `{snippet}` and `{account}` (the
//! mailbox's name); the mail
//! is also written to its standard input as JSON. It is given its arguments
//! directly, with no shell between: what a mail says is never run as a
//! command. What the program does with it (hand it to an agent) is its own.

use anyhow::Result;

use crate::net::NewMail;

/// The program's words with the placeholders filled in.
pub fn words(command: &[String], mail: &NewMail) -> Vec<String> {
    unifyterm_process::fill(command, |name| match name {
        "thread" => Some(mail.thread.to_string()),
        "from" => Some(mail.from.full()),
        "subject" => Some(mail.subject.clone()),
        "snippet" => Some(mail.snippet.clone()),
        "account" => Some(mail.mailbox.clone()),
        _ => None,
    })
}

/// Starts the program for `mail` and returns; a thread waits for it, and stops it after a minute
/// ([`unifyterm_process::hand_off`]).
pub fn run(command: &[String], mail: &NewMail) -> Result<()> {
    let json = serde_json::to_vec(mail)?;
    unifyterm_process::hand_off(&words(command, mail), &json, "mail.on_new").map_err(anyhow::Error::msg)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::Address;

    #[test]
    fn placeholders_are_filled_and_each_word_stays_one_argument() {
        let mail = NewMail {
            account: "me@qq.com".into(),
            mailbox: "qq".into(),
            thread: 42,
            from: Address::new("林晓", "lin@example.com"),
            subject: "周五; rm -rf /".into(),
            snippet: "能提前吗".into(),
            at_ms: 0,
        };
        let command: Vec<String> =
            ["keepane", "send-message", "--to", "%3", "{account} 新邮件 {thread}，来自 {from}：{subject}"]
                .map(String::from)
                .to_vec();
        let filled = words(&command, &mail);
        assert_eq!(filled.len(), 5, "a subject with ; is still one argument: no shell reads it");
        assert_eq!(filled[4], "qq 新邮件 42，来自 林晓 <lin@example.com>：周五; rm -rf /");
        // What a mail says is not read for placeholders: a subject that names one stays as it is.
        let naming = NewMail { subject: "about {account}".into(), ..mail.clone() };
        assert_eq!(words(&["{subject}".to_owned()], &naming), ["about {account}"]);
        assert!(run(&[], &mail).is_ok(), "no program: nothing to run");
        assert!(run(&["no-such-program-anywhere".into()], &mail).is_err(), "said, not hidden");
    }
}

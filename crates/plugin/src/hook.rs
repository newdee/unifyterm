//! `[plugins.NAME] on_new`: a program run for each new thing a plugin tells of (`notify`), as
//! `mail.on_new` is for a new mail. Its words may hold the plugin's own names, `{title}` (who or
//! what it is, as `Lin`), `{body}`, `{view}`, `{item}` and `{plugin}` (the plugin's name in the
//! settings); and the mail's, which take the same places: `{from}` is the title, `{subject}` and
//! `{snippet}` the body, `{thread}` the item, `{account}` the plugin. The notice is also written to
//! its standard input as JSON. Each word stays one argument: what a message says is never run.

use serde::Serialize;

use crate::types::Notify;

/// The program's words with the placeholders filled in.
#[must_use]
pub fn words(command: &[String], plugin: &str, notify: &Notify) -> Vec<String> {
    let item = notify.item.as_deref().unwrap_or_default();
    unifyterm_process::fill(command, |name| {
        let value = match name {
            "title" | "from" => notify.title.as_str(),
            "body" | "subject" | "snippet" => notify.body.as_str(),
            "view" => notify.view.as_str(),
            "item" | "thread" => item,
            "plugin" | "account" => plugin,
            _ => return None,
        };
        Some(value.to_owned())
    })
}
/// What the program reads on its standard input: the notice and the plugin's name, as JSON.
#[must_use]
pub fn input(plugin: &str, notify: &Notify) -> Vec<u8> {
    #[derive(Serialize)]
    struct Told<'a> {
        plugin: &'a str,
        #[serde(flatten)]
        notify: &'a Notify,
    }
    serde_json::to_vec(&Told { plugin, notify }).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notify() -> Notify {
        Notify {
            view: "chats".into(),
            item: Some("c1".into()),
            title: "Lin".into(),
            body: "Can the release move to Thursday? {title}; rm -rf /".into(),
        }
    }

    #[test]
    fn the_plugin_s_names_and_the_mail_s_are_filled_and_each_word_stays_one_argument() {
        let command: Vec<String> = [
            "keepane",
            "send-message",
            "--to",
            "%3",
            "Feishu {title}: {body}",
            "{from}|{subject}|{thread}|{account}|{view}|{item}|{plugin}",
        ]
        .map(String::from)
        .to_vec();
        let filled = words(&command, "feishu", &notify());
        assert_eq!(filled.len(), 6, "a message with ; is still one argument: no shell reads it");
        assert_eq!(
            filled[4], "Feishu Lin: Can the release move to Thursday? {title}; rm -rf /",
            "what is filled in is not filled again"
        );
        assert_eq!(filled[5], "Lin|Can the release move to Thursday? {title}; rm -rf /|c1|feishu|chats|c1|feishu");
        let others: Vec<String> = ["{unknown} {title", "%3"].map(String::from).to_vec();
        assert_eq!(words(&others, "feishu", &notify()), others, "what is no placeholder stays as it is");
        let without = Notify { item: None, ..notify() };
        assert_eq!(words(&["[{item}]".to_owned()], "feishu", &without), ["[]"]);
    }

    #[test]
    fn the_input_is_the_notice_with_the_plugin_s_name() {
        let read: serde_json::Value = serde_json::from_slice(&input("feishu", &notify())).expect("JSON");
        assert_eq!(read["plugin"], "feishu");
        assert_eq!(
            (read["title"].as_str(), read["item"].as_str(), read["view"].as_str()),
            (Some("Lin"), Some("c1"), Some("chats"))
        );
    }
}

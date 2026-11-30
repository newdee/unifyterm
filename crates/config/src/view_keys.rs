//! The keys of the plugins' views (`docs/plan-plugins.md`, the plugins' panel): a plugin gives
//! each view its keys in its hello (`views[].keys`), and the settings may give a view others
//! (`[plugins.NAME.view_keys]`). One function shares them out, for the window's bindings, the
//! panel and `ut plugin check` alike: the window's own keys first, then the keys the settings
//! give plugins (checked when the settings are read: no two have one), then the plugins' own, in
//! the settings' order and each plugin's views' order. A key someone has already is not given,
//! and who has it is said.

use unifyterm_plugin::manifest::View;

use crate::Config;

/// Where a view's key comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyFrom {
    /// The plugin's hello.
    Plugin,
    /// `[plugins.NAME.view_keys]`, written in the settings.
    Settings,
}

/// One key of one view, and whether it opens that view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewKey {
    pub plugin: String,
    pub view: String,
    pub key: String,
    pub from: KeyFrom,
    /// Who has the key already, when it is not given: `keys.new_tab`, `plugins.github`.
    pub taken_by: Option<String>,
}

impl ViewKey {
    /// Whether the key opens its view.
    #[must_use]
    pub fn given(&self) -> bool {
        self.taken_by.is_none()
    }
}

impl Config {
    /// The keys of the plugins' views. `views` gives the views of each plugin that has said hello;
    /// a plugin not there yet has only the keys the settings give its views.
    #[must_use]
    pub fn view_keys(&self, views: &dyn Fn(&str) -> Option<Vec<View>>) -> Vec<ViewKey> {
        let mut taken: Vec<(String, String)> = self
            .keys
            .all()
            .into_iter()
            .flat_map(|(name, keys)| keys.iter().map(move |key| (key.clone(), format!("keys.{name}"))))
            .collect();
        for (name, plugin) in &self.plugins {
            let owner = format!("plugins.{name}");
            taken.extend(plugin.keys.iter().map(|key| (key.clone(), owner.clone())));
            taken.extend(plugin.view_keys.values().flatten().map(|key| (key.clone(), owner.clone())));
        }
        let mut shared = Vec::new();
        for (name, plugin) in &self.plugins {
            for (view, keys) in &plugin.view_keys {
                shared.extend(keys.iter().map(|key| ViewKey {
                    plugin: name.clone(),
                    view: view.clone(),
                    key: key.clone(),
                    from: KeyFrom::Settings,
                    taken_by: None,
                }));
            }
            for view in views(name).unwrap_or_default() {
                // A view the settings give keys has those, and none of its own.
                if plugin.view_keys.contains_key(&view.id) {
                    continue;
                }
                for key in view.keys {
                    let taken_by = taken.iter().find(|(held, _)| *held == key).map(|(_, owner)| owner.clone());
                    if taken_by.is_none() {
                        taken.push((key.clone(), format!("plugins.{name}")));
                    }
                    shared.push(ViewKey {
                        plugin: name.clone(),
                        view: view.id.clone(),
                        key,
                        from: KeyFrom::Plugin,
                        taken_by,
                    });
                }
            }
        }
        shared
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(id: &str, keys: &[&str]) -> View {
        serde_json::from_value(serde_json::json!({"id": id, "kind": "inbox", "title": id, "keys": keys}))
            .expect("a view")
    }

    fn settings(text: &str) -> Config {
        Config::parse(text).expect("settings")
    }

    #[test]
    fn a_plugin_s_keys_are_given_in_order_and_one_taken_is_said() {
        let config = settings(
            "[plugins.a]\ncommand = [\"a\"]\n[plugins.b]\ncommand = [\"b\"]\n[plugins.c]\ncommand = [\"c\"]\nkeys = [\"f9\"]",
        );
        let views = |name: &str| match name {
            "a" => Some(vec![view("chats", &["ctrl-alt-f"]), view("agenda", &["ctrl-alt-r", "f9"])]),
            "b" => Some(vec![view("inbox", &["ctrl-alt-f", "ctrl-alt-g"])]),
            "c" => None,
            _ => unreachable!("only three"),
        };
        let shared = config.view_keys(&views);
        let given: Vec<(&str, &str, &str)> = shared
            .iter()
            .filter(|one| one.given())
            .map(|one| (one.plugin.as_str(), one.view.as_str(), one.key.as_str()))
            .collect();
        assert_eq!(given, [("a", "chats", "ctrl-alt-f"), ("a", "agenda", "ctrl-alt-r"), ("b", "inbox", "ctrl-alt-g")]);
        let refused: Vec<(&str, Option<&str>)> =
            shared.iter().filter(|one| !one.given()).map(|one| (one.key.as_str(), one.taken_by.as_deref())).collect();
        assert_eq!(
            refused,
            [("f9", Some("plugins.c")), ("ctrl-alt-f", Some("plugins.a"))],
            "the settings' first, then the first to ask"
        );
    }

    #[test]
    fn the_settings_change_or_take_away_a_view_s_keys_and_the_window_s_keys_come_first() {
        let config = settings(
            "[keys]\nexplain = [\"ctrl-alt-e\"]\n[plugins.a]\ncommand = [\"a\"]\n[plugins.a.view_keys]\nchats = [\"f8\"]\nagenda = []",
        );
        let views = |_: &str| {
            Some(vec![view("chats", &["ctrl-alt-f"]), view("agenda", &["ctrl-alt-r"]), view("todo", &["ctrl-alt-e"])])
        };
        let shared = config.view_keys(&views);
        let seen: Vec<(&str, &str, KeyFrom, bool)> =
            shared.iter().map(|one| (one.view.as_str(), one.key.as_str(), one.from, one.given())).collect();
        assert_eq!(
            seen,
            [("chats", "f8", KeyFrom::Settings, true), ("todo", "ctrl-alt-e", KeyFrom::Plugin, false)],
            "chats has the settings' key, agenda none, todo's is the window's"
        );
        assert_eq!(shared[1].taken_by.as_deref(), Some("keys.explain"));
        // Before its hello: the settings' keys only.
        assert_eq!(config.view_keys(&|_| None).len(), 1);
        // Nothing to share: nothing.
        assert!(settings("").view_keys(&|_| None).is_empty());
    }
}

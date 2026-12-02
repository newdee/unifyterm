//! The person's own entries (0.21, a view of kind `sources`): what the window gives for an entry
//! added or changed, and its secret fields, kept by UnifyTerm before the plugin is asked and put
//! back as they were when the plugin refuses (`docs/plan-plugins.md`, 15.2).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Result, anyhow};

use crate::client::{Client, Refused};
use crate::host::Host;
use crate::types::{SourceAddParams, SourceAdded, SourceDone, SourceRemoveParams, SourceUpdateParams, SourceValue};
use crate::wire::{AddSource, RemoveSource, UpdateSource};

/// The longest name a secret may have, as `secret/set` takes it.
const SECRET_NAME_MOST: usize = 256;

/// A field as the person left it in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entered {
    Text(String),
    /// A secret field given a value: kept under `name` (an entry's own, when it is changed), or
    /// under a name UnifyTerm makes (a new entry).
    Secret {
        value: String,
        name: Option<String>,
    },
    /// A secret field left as it was: its name.
    Kept(String),
}

/// An entry added (`id` none) or changed, as the window gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub view: String,
    pub id: Option<String>,
    pub fields: BTreeMap<String, Entered>,
    /// An agent's proposal the new entry takes (0.22).
    pub proposal: Option<String>,
}

/// What came of an entry saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Added(SourceAdded),
    Changed(SourceDone),
}

/// What was done to the plugin's secrets for an entry, to be put back if it is refused.
#[derive(Default)]
struct Undo {
    /// Names made for it: taken away.
    made: Vec<String>,
    /// Names whose values were replaced, and the values before: given back (or taken away).
    replaced: Vec<(String, Option<String>)>,
}

impl Undo {
    fn put_back(self, host: &Host) {
        for name in self.made {
            let _ = host.forget_secret(&name);
        }
        for (name, before) in self.replaced {
            let _ = match before {
                Some(value) => host.keep_secret(&name, &value),
                None => host.forget_secret(&name),
            };
        }
    }
}

/// Saves `edit`: its secret fields kept first, then the plugin asked (`sources/add` or
/// `sources/update`, waiting at most `within`). Refused, or not answered: the secrets are as they
/// were before, and the plugin's reason is the error.
pub(crate) fn save(client: &mut Client, host: &Host, edit: Edit, within: Duration) -> Result<Saved> {
    let mut undo = Undo::default();
    let fields = match keep_secrets(host, &edit, &mut undo) {
        Ok(fields) => fields,
        Err(error) => {
            undo.put_back(host);
            return Err(error);
        }
    };
    let asked = match edit.id {
        None => client
            .call_waiting::<AddSource>(&SourceAddParams { view: edit.view, fields, proposal: edit.proposal }, within)
            .map(Saved::Added),
        Some(id) => client
            .call_waiting::<UpdateSource>(&SourceUpdateParams { view: edit.view, id, fields }, within)
            .map(Saved::Changed),
    };
    if asked.is_err() {
        undo.put_back(host);
    }
    // Refused: the plugin's reason as it said it, for the form.
    asked.map_err(|error| match error.downcast::<Refused>() {
        Ok(refused) => anyhow!(refused.message),
        Err(error) => error,
    })
}

/// The fields as the plugin gets them: a secret given a value is kept first, and named.
fn keep_secrets(host: &Host, edit: &Edit, undo: &mut Undo) -> Result<BTreeMap<String, SourceValue>> {
    let mut fields = BTreeMap::new();
    for (id, entered) in &edit.fields {
        let value = match entered {
            Entered::Text(text) => SourceValue::Text(text.clone()),
            Entered::Kept(name) => SourceValue::Secret { secret: name.clone() },
            Entered::Secret { value, name } => {
                let name = if let Some(name) = name {
                    let before = host.secret(name).map_err(|why| anyhow!("{why}"))?;
                    undo.replaced.push((name.clone(), before));
                    name.clone()
                } else {
                    let name = secret_name(&edit.view, id)?;
                    undo.made.push(name.clone());
                    name
                };
                host.keep_secret(&name, value).map_err(|why| anyhow!("{why}"))?;
                SourceValue::Secret { secret: name }
            }
        };
        fields.insert(id.clone(), value);
    }
    Ok(fields)
}

/// Removes the entry `id` of `view` (`sources/remove`); once the plugin has, the secrets its fields
/// named (`secrets`, from the last `sources/list`) go too.
pub(crate) fn remove(
    client: &mut Client,
    host: &Host,
    (view, id): (String, String),
    secrets: &[String],
    within: Duration,
) -> Result<SourceDone> {
    let done = client.call_waiting::<RemoveSource>(&SourceRemoveParams { view, id }, within)?;
    for name in secrets {
        let _ = host.forget_secret(name);
    }
    Ok(done)
}

/// A new name for a secret field `field` of an entry of `view`: `source:<view>:<12 hex>:<field>`.
fn secret_name(view: &str, field: &str) -> Result<String> {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| u64::try_from(since.as_nanos()).unwrap_or(u64::MAX));
    let mixed = now ^ (u64::from(std::process::id()) << 32) ^ MADE.fetch_add(1, Ordering::Relaxed).rotate_left(17);
    let name = format!("source:{view}:{:012x}:{field}", mixed & 0xffff_ffff_ffff);
    if name.len() > SECRET_NAME_MOST {
        return Err(anyhow!("the view's and the field's ids are too long to name a secret by"));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_s_name_says_its_view_and_field_and_is_new_each_time() {
        let one = secret_name("feeds", "token").expect("named");
        let two = secret_name("feeds", "token").expect("named");
        assert!(one.starts_with("source:feeds:") && one.ends_with(":token"), "{one}");
        assert_eq!(one.len(), "source:feeds:".len() + 12 + ":token".len());
        assert_ne!(one, two, "each entry its own");
        assert!(secret_name(&"v".repeat(250), "token").is_err(), "too long a name is refused");
    }
}

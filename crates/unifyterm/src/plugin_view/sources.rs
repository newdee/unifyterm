//! A sources view (0.21, `docs/plan-plugins.md` 15.2): the person's own entries (feeds,
//! calendars), drawn as a table ([`super::table`]): a column for each field, a secret one as dots,
//! then where it comes from, how it is, when it was read, how many it holds. `a` adds one, `e`
//! changes one, `x` removes one; the forms are UnifyTerm's ([`super::form`]), and an entry from the
//! settings is read only here.
//!
//! What the keys ask and what the forms hold is here, apart from the window, and tested.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use unifyterm_plugin::entries::Entered;
use unifyterm_plugin::manifest::{Column, ColumnKind, Field, FieldKind, Form};
use unifyterm_plugin::types::{FormValue, Proposal, Row, RowsList, Source, SourceFrom, SourceValue, Tone};

use super::table::Move;
use crate::inbox::keys::Key;

/// A field's column is named after the field, apart from the columns UnifyTerm adds.
const FIELD: &str = "field:";
const FROM: &str = "from";
const STATE: &str = "state";
const READ: &str = "read";
const COUNT: &str = "count";
/// What a secret field shows.
const DOTS: &str = "•••";
/// What a secret field says in the form that changes an entry.
const KEPT_HINT: &str = "left empty, it stays as it is";

/// An entry a form adds (`source` none) or changes, in the view `view`; `asked` tells its answer
/// from one to a form before.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) view: String,
    pub(crate) source: Option<Source>,
    pub(crate) asked: u64,
    /// The agent's proposal a new entry takes.
    pub(crate) proposal: Option<String>,
}

/// A proposal's row id: apart from every entry's (a plugin's ids have no control character).
const PROPOSAL_ROW: &str = "\u{1f}proposal:";

/// The proposal a row is, when it is one.
pub(crate) fn proposal_of(row: &str) -> Option<&str> {
    row.strip_prefix(PROPOSAL_ROW)
}

/// What a key on the entries asks for, when it is one of theirs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    Move(Move),
    Add,
    Change,
    Remove,
    /// An agent's proposal taken (its form opened), or declined.
    Take,
    Decline,
}

/// What a key asks of the entries; none: another's (a search, the plugin's actions, leaving).
/// The keys are those of [`unifyterm_plugin::keys`]'s entries.
pub(crate) fn asked_of(key: &Key) -> Option<Asked> {
    if key.ctrl {
        return None;
    }
    Some(match (key.name.as_str(), key.typed) {
        (_, Some('j')) | ("down", _) => Asked::Move(Move::By(1)),
        (_, Some('k')) | ("up", _) => Asked::Move(Move::By(-1)),
        (_, Some('g')) | ("home", _) => Asked::Move(Move::First),
        (_, Some('G')) | ("end", _) => Asked::Move(Move::Last),
        ("pagedown", _) => Asked::Move(Move::By(20)),
        ("pageup", _) => Asked::Move(Move::By(-20)),
        (_, Some('a')) => Asked::Add,
        (_, Some('e')) => Asked::Change,
        (_, Some('x')) => Asked::Remove,
        (_, Some('y')) => Asked::Take,
        (_, Some('n')) => Asked::Decline,
        _ => return None,
    })
}

/// The table's columns: each field (the first grows), then From, State, Read, Count.
pub(crate) fn columns(fields: &[Field]) -> Vec<Column> {
    let column = |id: String, title: &str, kind: ColumnKind, grow: bool| Column {
        id,
        title: title.to_owned(),
        kind,
        grow,
        rule: None,
    };
    let mut columns: Vec<Column> = fields
        .iter()
        .enumerate()
        .map(|(at, field)| column(format!("{FIELD}{}", field.id), &field.label, ColumnKind::Text, at == 0))
        .collect();
    columns.extend([
        column(FROM.to_owned(), "From", ColumnKind::Text, false),
        column(STATE.to_owned(), "State", ColumnKind::Tag, false),
        column(READ.to_owned(), "Read", ColumnKind::Time, false),
        column(COUNT.to_owned(), "Count", ColumnKind::Number, false),
    ]);
    columns
}

/// A field's cells: a secret as dots (its name is never shown).
fn field_cells(values: &BTreeMap<String, SourceValue>, fields: &[Field]) -> BTreeMap<String, Value> {
    fields
        .iter()
        .filter_map(|field| {
            let shown = match values.get(&field.id)? {
                SourceValue::Secret { .. } => DOTS.to_owned(),
                SourceValue::Text(_) if field.kind == FieldKind::Secret => DOTS.to_owned(),
                SourceValue::Text(text) => text.clone(),
            };
            Some((format!("{FIELD}{}", field.id), json!(shown)))
        })
        .collect()
}

/// The entries as the table's rows, then the agents' proposals, waiting.
pub(crate) fn rows(sources: &[Source], proposals: &[Proposal], fields: &[Field]) -> RowsList {
    let waiting = proposals.iter().map(|proposal| {
        let mut cells = field_cells(&proposal.fields, fields);
        let by = if proposal.by.trim().is_empty() { "an agent" } else { proposal.by.trim() };
        cells.insert(FROM.to_owned(), json!(format!("proposed by {by}")));
        cells.insert(STATE.to_owned(), json!({"text": "proposed", "color": "yellow"}));
        Row { id: format!("{PROPOSAL_ROW}{}", proposal.id), cells, tone: None, parent: None }
    });
    let rows = sources
        .iter()
        .map(|source| {
            let mut cells = field_cells(&source.fields, fields);
            let from = if read_only(source) { "settings" } else { "here" };
            cells.insert(FROM.to_owned(), json!(from));
            if let Some(state) = &source.state {
                let color = match state.tone {
                    Tone::Fine => "green",
                    Tone::Waiting => "yellow",
                    Tone::Wrong => "red",
                };
                cells.insert(STATE.to_owned(), json!({"text": state.text, "color": color}));
            }
            if let Some(read) = source.read {
                cells.insert(READ.to_owned(), json!(read));
            }
            if let Some(count) = source.count {
                cells.insert(COUNT.to_owned(), json!(count));
            }
            Row { id: source.id.clone(), cells, tone: None, parent: None }
        })
        .chain(waiting)
        .collect();
    RowsList { rows, next: None, ..RowsList::default() }
}

/// Whether an entry is read only here: one from the settings (or from where this version does
/// not know).
pub(crate) fn read_only(source: &Source) -> bool {
    source.from != SourceFrom::Here
}

/// The secrets an entry's fields name: they go once it is removed.
pub(crate) fn secrets_of(source: &Source) -> Vec<String> {
    source
        .fields
        .values()
        .filter_map(|value| match value {
            SourceValue::Secret { secret } => Some(secret.clone()),
            SourceValue::Text(_) => None,
        })
        .collect()
}

/// The form that takes an agent's proposal: the add form, holding what it proposed (a secret is the
/// person's to give).
pub(crate) fn take_form(fields: &[Field], proposal: &Proposal, view: &str) -> Form {
    let mut form = add_form(fields, view);
    form.title = format!(
        "Add to {view}: proposed by {}",
        if proposal.by.trim().is_empty() { "an agent" } else { proposal.by.trim() }
    );
    for field in &mut form.fields {
        if let (Some(SourceValue::Text(text)), false) =
            (proposal.fields.get(&field.id), field.kind == FieldKind::Secret)
        {
            field.value = Some(FormValue::Text(text.clone()));
        }
    }
    form
}

/// The form that adds an entry: every field, as the plugin gave them.
pub(crate) fn add_form(fields: &[Field], view: &str) -> Form {
    Form { title: format!("Add to {view}"), fields: fields.to_vec(), submit: Some("Add".to_owned()) }
}

/// The form that changes `source`: the fields that may be changed, holding what they hold now (a
/// secret empty: left so, it stays). None: nothing of it may be changed.
pub(crate) fn change_form(fields: &[Field], editable: &[String], source: &Source, view: &str) -> Option<Form> {
    let fields: Vec<Field> = fields
        .iter()
        .filter(|field| editable.contains(&field.id))
        .map(|field| {
            let mut field = field.clone();
            match source.fields.get(&field.id) {
                Some(SourceValue::Text(text)) if field.kind != FieldKind::Secret => {
                    field.value = Some(FormValue::Text(text.clone()));
                }
                // A secret is not shown: a new one replaces it, none keeps it.
                Some(_) if field.kind == FieldKind::Secret => {
                    field.value = None;
                    field.required = false;
                    KEPT_HINT.clone_into(&mut field.hint);
                }
                _ => field.value = None,
            }
            field
        })
        .collect();
    (!fields.is_empty()).then(|| Form { title: format!("Change in {view}"), fields, submit: Some("Change".to_owned()) })
}

/// What the form gave, as the plugin is given it: a secret with words in it is kept (under the
/// entry's own name when it has one); an empty secret is the entry's as it was, or nothing.
pub(crate) fn entered(
    fields: &[Field],
    values: &BTreeMap<String, FormValue>,
    source: Option<&Source>,
) -> BTreeMap<String, Entered> {
    fields
        .iter()
        .filter_map(|field| {
            let text = match values.get(&field.id)? {
                FormValue::Text(text) => text.clone(),
                FormValue::Many(many) => many.join(", "),
            };
            let had = source.and_then(|source| match source.fields.get(&field.id) {
                Some(SourceValue::Secret { secret }) => Some(secret.clone()),
                _ => None,
            });
            let entered = match (field.kind, text.is_empty(), had) {
                (FieldKind::Secret, true, Some(name)) => Entered::Kept(name),
                (FieldKind::Secret, true, None) => return None,
                (FieldKind::Secret, false, name) => Entered::Secret { value: text, name },
                _ => Entered::Text(text),
            };
            Some((field.id.clone(), entered))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<Field> {
        serde_json::from_value(json!([
            {"id": "url", "label": "Address", "kind": "text", "required": true},
            {"id": "name", "label": "Name", "kind": "text"},
            {"id": "token", "label": "Token", "kind": "secret", "required": true}
        ]))
        .expect("fields")
    }

    fn source(from: SourceFrom, token: Option<&str>) -> Source {
        let mut fields = BTreeMap::from([("url".to_owned(), SourceValue::Text("https://a.example/feed".into()))]);
        if let Some(token) = token {
            fields.insert("token".into(), SourceValue::Secret { secret: token.into() });
        }
        Source { id: "s".into(), fields, from, state: None, read: None, count: Some(4) }
    }

    fn typed(c: char) -> Key {
        Key { name: c.to_string(), typed: Some(c), ctrl: false, shift: false }
    }

    #[test]
    fn the_entries_keys_are_moves_and_add_change_remove_and_no_others() {
        assert_eq!(asked_of(&typed('j')), Some(Asked::Move(Move::By(1))));
        assert_eq!(asked_of(&typed('G')), Some(Asked::Move(Move::Last)));
        assert_eq!(asked_of(&typed('a')), Some(Asked::Add));
        assert_eq!(asked_of(&typed('e')), Some(Asked::Change));
        assert_eq!(asked_of(&typed('x')), Some(Asked::Remove));
        assert_eq!(asked_of(&typed('y')), Some(Asked::Take));
        assert_eq!(asked_of(&typed('n')), Some(Asked::Decline));
        for c in ['s', 'S', ' ', 'r', 'f', '/'] {
            assert_eq!(asked_of(&typed(c)), None, "{c:?} is not the entries' own");
        }
    }

    #[test]
    fn an_entry_is_a_row_its_secret_as_dots_and_where_it_comes_from() {
        let mut here = source(SourceFrom::Here, Some("url:old"));
        here.state = Some(unifyterm_plugin::types::Status { text: "read".into(), tone: Tone::Fine });
        let rows = rows(&[here, source(SourceFrom::Settings, None), source(SourceFrom::Unknown, None)], &[], &fields());
        let columns: Vec<String> = columns(&fields()).into_iter().map(|column| column.id).collect();
        assert_eq!(columns, ["field:url", "field:name", "field:token", "from", "state", "read", "count"]);
        let cells = &rows.rows[0].cells;
        assert_eq!(cells["field:token"], json!(DOTS), "the secret's name is never shown");
        assert_eq!(cells["state"], json!({"text": "read", "color": "green"}));
        assert_eq!((cells["from"].clone(), cells["count"].clone()), (json!("here"), json!(4)));
        assert!(!cells.contains_key("field:name") && !cells.contains_key("read"), "what it has not, empty");
        let from: Vec<Value> = rows.rows.iter().map(|row| row.cells["from"].clone()).collect();
        assert_eq!(
            from,
            [json!("here"), json!("settings"), json!("settings")],
            "one from where it is not known, read only"
        );
    }

    #[test]
    fn a_change_shows_what_may_be_changed_holding_it_and_a_secret_empty() {
        let mut had = source(SourceFrom::Here, Some("url:old"));
        had.fields.insert("name".into(), SourceValue::Text("Old".into()));
        let editable = ["name".to_owned(), "token".to_owned()];
        let form = change_form(&fields(), &editable, &had, "Feeds").expect("a form");
        let ids: Vec<&str> = form.fields.iter().map(|field| field.id.as_str()).collect();
        assert_eq!(ids, ["name", "token"]);
        assert_eq!(form.fields[0].value, Some(FormValue::Text("Old".into())));
        assert_eq!((form.fields[1].value.clone(), form.fields[1].required), (None, false), "a secret is never shown");
        assert_eq!(change_form(&fields(), &[], &had, "Feeds"), None, "nothing may be changed");
        assert_eq!(add_form(&fields(), "Feeds").fields, fields());
    }

    #[test]
    fn a_secret_written_is_kept_under_the_entry_s_name_and_one_left_empty_stays() {
        let text = |text: &str| FormValue::Text(text.into());
        let had = source(SourceFrom::Here, Some("url:old"));
        let values = BTreeMap::from([("name".into(), text("New")), ("token".into(), text(""))]);
        let kept = entered(&fields(), &values, Some(&had));
        assert_eq!(kept["token"], Entered::Kept("url:old".into()));
        assert_eq!(kept["name"], Entered::Text("New".into()));
        let values = BTreeMap::from([("token".into(), text("t2"))]);
        assert_eq!(
            entered(&fields(), &values, Some(&had))["token"],
            Entered::Secret { value: "t2".into(), name: Some("url:old".into()) }
        );
        // A new entry: a secret written gets a name UnifyTerm makes; one left empty goes not at all.
        assert_eq!(entered(&fields(), &values, None)["token"], Entered::Secret { value: "t2".into(), name: None });
        let values = BTreeMap::from([("url".into(), text("https://b.example")), ("token".into(), text(""))]);
        let new = entered(&fields(), &values, None);
        assert_eq!(new.keys().collect::<Vec<_>>(), ["url"]);
        assert_eq!(secrets_of(&had), ["url:old"]);
    }

    #[test]
    fn an_agent_s_proposal_waits_after_the_entries_and_its_form_holds_what_it_proposed() {
        let proposal = Proposal {
            id: "p1".into(),
            fields: BTreeMap::from([("url".into(), SourceValue::Text("https://b.example".into()))]),
            by: "helper".into(),
        };
        let rows = rows(&[source(SourceFrom::Here, None)], std::slice::from_ref(&proposal), &fields());
        let last = rows.rows.last().expect("a row");
        assert_eq!((rows.rows.len(), proposal_of(&last.id)), (2, Some("p1")), "after the entries, by its id");
        assert_eq!(proposal_of(&rows.rows[0].id), None, "an entry is no proposal");
        assert_eq!(last.cells["from"], json!("proposed by helper"));
        assert_eq!(last.cells["state"], json!({"text": "proposed", "color": "yellow"}));
        let form = take_form(&fields(), &proposal, "Feeds");
        assert_eq!(form.fields[0].value, Some(FormValue::Text("https://b.example".into())));
        assert_eq!((form.fields[2].value.clone(), form.fields[2].required), (None, true), "the secret is the person's");
        assert!(form.title.ends_with("proposed by helper"), "{}", form.title);
    }
}

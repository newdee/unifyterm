//! `ut plugin schema` (0.41): the JSON Schema (draft 2020-12) of the plugin protocol and of
//! `ut plugin serve`'s messages, made from the types themselves, for keepane's web page to check
//! its own against. The same text is kept in `docs/plugin-schema.json`; a test sees that it is.
//!
//! A field that holds a path on this machine is marked `"x-ut-path": true`: keepane gives the web
//! page a token in its place, never the path.
//!
//! The text is fixed: keys in order, two spaces, `\n`, one at the end; alike on every system.

use schemars::JsonSchema;
use schemars::generate::{SchemaGenerator, SchemaSettings};
use serde_json::{Map, Value, json};

use crate::confirm;
use crate::manifest::Manifest;
use crate::serve;
use crate::types::{
    Badge, ChartPoints, HostOpen, Log, LogEnded, LogLines, Notify, SecretGot, SecretName, SecretSet, Status,
    ViewChanged,
};
use crate::wire::{self, Call};

/// The schema of UnifyTerm `version`'s plugin protocol and bridge, as its text.
#[must_use]
pub fn schema(version: &str) -> String {
    let mut generator = SchemaSettings::draft2020_12().into_generator();
    let mut methods = Map::new();
    method::<wire::Initialize>(&mut generator, &mut methods);
    method::<wire::ListItems>(&mut generator, &mut methods);
    method::<wire::GetThread>(&mut generator, &mut methods);
    method::<wire::GetFile>(&mut generator, &mut methods);
    method::<wire::RunAction>(&mut generator, &mut methods);
    method::<wire::ListEvents>(&mut generator, &mut methods);
    method::<wire::SuggestPeople>(&mut generator, &mut methods);
    method::<wire::ListRows>(&mut generator, &mut methods);
    method::<wire::GetRow>(&mut generator, &mut methods);
    method::<wire::ListSources>(&mut generator, &mut methods);
    method::<wire::AddSource>(&mut generator, &mut methods);
    method::<wire::UpdateSource>(&mut generator, &mut methods);
    method::<wire::ProposeSource>(&mut generator, &mut methods);
    method::<wire::DeclineSource>(&mut generator, &mut methods);
    method::<wire::RemoveSource>(&mut generator, &mut methods);
    method::<wire::OpenLog>(&mut generator, &mut methods);
    method::<wire::ListSeries>(&mut generator, &mut methods);
    method::<wire::GetStats>(&mut generator, &mut methods);
    method::<wire::ListSpans>(&mut generator, &mut methods);
    method::<wire::CloseLog>(&mut generator, &mut methods);
    method::<wire::CallTool>(&mut generator, &mut methods);
    method::<wire::Shutdown>(&mut generator, &mut methods);
    let notifications = json!({
        "badge": of::<Badge>(&mut generator),
        "notify": of::<Notify>(&mut generator),
        "view/changed": of::<ViewChanged>(&mut generator),
        "status": of::<Status>(&mut generator),
        "host/log": of::<Log>(&mut generator),
        "log/lines": of::<LogLines>(&mut generator),
        "log/ended": of::<LogEnded>(&mut generator),
        "chart/points": of::<ChartPoints>(&mut generator),
        "manifest/changed": of::<Manifest>(&mut generator),
    });
    let host = json!({
        "secret/get": {"params": of::<SecretName>(&mut generator), "result": of::<SecretGot>(&mut generator)},
        "secret/set": {"params": of::<SecretSet>(&mut generator), "result": nothing()},
        "secret/delete": {"params": of::<SecretName>(&mut generator), "result": nothing()},
        "host/open": {"params": of::<HostOpen>(&mut generator), "result": nothing()},
        "person/confirm": {"params": of::<confirm::Asked>(&mut generator), "result": of::<confirm::Answered>(&mut generator)},
    });
    let bridge_methods = json!({
        "hello": {"params": of::<serve::Hello>(&mut generator), "result": of::<serve::Greeted>(&mut generator)},
        "plugins/list": {"params": {"type": "object"}, "result": of::<serve::Listed>(&mut generator)},
        "plugin/start": {"params": of::<serve::Named>(&mut generator), "result": of::<serve::Shown>(&mut generator)},
        "plugin/stop": {"params": of::<serve::Named>(&mut generator), "result": nothing()},
        "plugin/call": {
            "params": of::<serve::Called>(&mut generator),
            "result": {"description": "the method's result in x-methods; action/run's is ActionAnswer"},
        },
    });
    let bridge_notifications = json!({
        "plugin/notice": of::<serve::PluginNotice>(&mut generator),
        "plugin/state": of::<serve::Shown>(&mut generator),
    });
    let action_answer = of::<serve::ActionAnswer>(&mut generator);
    let confirming = of::<serve::Confirming>(&mut generator);
    let errors = json!({
        serve::WRONG_BRIDGE.to_string(): "the bridge is not the one spoken, or hello has not come first",
        serve::NO_PLUGIN.to_string(): "no plugin of that name in the settings",
        serve::NOT_OFFERED.to_string(): "a method or an action the web page may not use",
        serve::NOT_RUNNING.to_string(): "the plugin is not running (message: why)",
        serve::NOT_CONFIRMED.to_string(): {"description": "the action asks first: data is Confirming", "data": confirming},
        serve::REFUSED.to_string(): "what the plugin refused or did not answer in time (message: its words, or why)",
    });
    let document = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "UnifyTerm plugin protocol and ut plugin serve",
        "x-ut": version,
        "x-protocol": crate::PROTOCOL,
        "x-bridge": serve::BRIDGE,
        "x-methods": methods,
        "x-notifications": notifications,
        "x-host": host,
        "x-bridge-methods": bridge_methods,
        "x-bridge-notifications": bridge_notifications,
        "x-bridge-action-answer": action_answer,
        "x-bridge-errors": errors,
        "$defs": generator.take_definitions(true),
    });
    let mut text = serde_json::to_string_pretty(&sorted(document)).unwrap_or_default();
    text.push('\n');
    text
}

/// The schema of `T`: a reference to its definition, for a type that has one.
fn of<T: JsonSchema>(generator: &mut SchemaGenerator) -> Value {
    generator.subschema_for::<T>().to_value()
}

/// No result: `null`.
fn nothing() -> Value {
    json!({"type": "null"})
}

fn method<C: Call>(generator: &mut SchemaGenerator, methods: &mut Map<String, Value>)
where
    C::Params: JsonSchema,
    C::Answer: JsonSchema,
{
    let entry = json!({"params": of::<C::Params>(generator), "result": of::<C::Answer>(generator)});
    methods.insert(C::METHOD.to_owned(), entry);
}

/// `value` with every object's keys in order, whatever order the map keeps.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut entries: Vec<(String, Value)> = object.into_iter().collect();
            entries.sort_by(|(one, _), (other, _)| one.cmp(other));
            Value::Object(entries.into_iter().map(|(key, value)| (key, sorted(value))).collect())
        }
        Value::Array(values) => Value::Array(values.into_iter().map(sorted).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed schema, from this crate.
    fn committed() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plugin-schema.json")
    }

    /// Fields whose name says path, file, folder or dir but which hold no path on this machine:
    /// a message's files (their ids and names, fetched with file/get), whether an opened path is a folder.
    const NOT_PATHS: [&str; 2] = ["/$defs/Message.files", "/$defs/BridgeOpened/anyOf.folder"];

    #[test]
    fn the_committed_schema_is_the_one_the_types_make() {
        let made = schema(env!("CARGO_PKG_VERSION"));
        if std::env::var_os("UT_WRITE_SCHEMA").is_some() {
            std::fs::write(committed(), &made).expect("written");
        }
        let kept = std::fs::read_to_string(committed()).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            kept == made,
            "docs/plugin-schema.json is not what the types make: run `UT_WRITE_SCHEMA=1 cargo test -p unifyterm-plugin schema` and look at the difference"
        );
    }

    #[test]
    fn the_schema_is_the_same_each_time_and_in_order() {
        let made = schema("0.0.0");
        assert_eq!(made, schema("0.0.0"));
        assert!(made.ends_with("}\n") && !made.contains('\r'));
        let value: Value = serde_json::from_str(&made).expect("JSON");
        assert_eq!(
            (value["x-ut"].as_str(), value["x-bridge"].as_u64()),
            (Some("0.0.0"), Some(u64::from(serve::BRIDGE)))
        );
    }

    /// Every field named like a path is marked, or said not to be one.
    #[test]
    fn a_field_named_like_a_path_is_marked_as_one() {
        let value: Value = serde_json::from_str(&schema("0.0.0")).expect("JSON");
        let mut unmarked = Vec::new();
        let mut marked = Vec::new();
        walk(&value, "", &mut |at, name, field| {
            let lower = name.to_ascii_lowercase();
            let pathlike = ["path", "file", "folder", "dir", "preview"].iter().any(|word| lower.contains(word));
            let whole = format!("{at}.{name}");
            if field.get("x-ut-path") == Some(&Value::Bool(true)) {
                marked.push(whole);
            } else if pathlike && !NOT_PATHS.contains(&whole.as_str()) {
                unmarked.push(whole);
            }
        });
        assert!(unmarked.is_empty(), "named like a path, not marked: {unmarked:?}");
        for field in
            ["FileGot.path", "RowDetails.file", "ActionDone.preview", "InitializeParams.dataDir", "HostOpen.path"]
        {
            assert!(marked.iter().any(|at| at.ends_with(field)), "{field} marked: {marked:?}");
        }
    }

    /// Calls `seen` with each property of each object schema in `value`: where, its name, its schema.
    fn walk(value: &Value, at: &str, seen: &mut impl FnMut(&str, &str, &Value)) {
        match value {
            Value::Object(object) => {
                for (key, inner) in object {
                    if key == "properties"
                        && let Some(properties) = inner.as_object()
                    {
                        for (name, field) in properties {
                            seen(at, name, field);
                        }
                    }
                    walk(inner, &format!("{at}/{key}"), seen);
                }
            }
            Value::Array(values) => values.iter().for_each(|inner| walk(inner, at, seen)),
            _ => {}
        }
    }
}

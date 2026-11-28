// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Launcher/Model/LauncherFileFormat.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// `SettingsFileJSON` becomes an order-preserving `serde_json::Value`.

//! A launcher item's row as settings.json spells it: shortcut, alias and launcher visibility.

use std::collections::HashMap;

use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub shortcut: Option<String>,
    pub alias: Option<String>,
    pub show_in_launcher: bool,
}

impl Default for Record {
    fn default() -> Self {
        Self { shortcut: None, alias: None, show_in_launcher: true }
    }
}

impl Record {
    pub fn is_empty(&self) -> bool {
        self.shortcut.is_none() && self.alias.is_none() && self.show_in_launcher
    }
}

pub struct Decoded {
    pub records: HashMap<String, Record>,
    pub problems: Vec<String>,
}

/// Every field is written, absent ones as `null`, in the order the records are given.
pub fn json(records: &[(String, Record)]) -> Value {
    let mut object = Map::new();
    for (name, record) in records {
        let mut fields = Map::new();
        fields.insert("shortcut".into(), text(&record.shortcut));
        fields.insert("alias".into(), text(&record.alias));
        fields.insert("showInLauncher".into(), Value::Bool(record.show_in_launcher));
        object.insert(name.clone(), Value::Object(fields));
    }
    Value::Object(object)
}

/// `None` when the value isn't an object. A field left out or mistyped keeps `current`'s value.
pub fn records(json: &Value, current: impl Fn(&str) -> Record) -> Option<Decoded> {
    let members = json.as_object()?;
    let mut decoded = Decoded { records: HashMap::new(), problems: Vec::new() };
    for (key, fields) in members {
        let Some(fields) = fields.as_object() else {
            decoded.records.insert(key.clone(), current(key));
            decoded.problems.push(format!("“{key}” needs an object"));
            continue;
        };
        let mut record = current(key);
        read_text(fields.get("shortcut"), "shortcut", key, &mut record.shortcut, &mut decoded.problems);
        read_text(fields.get("alias"), "alias", key, &mut record.alias, &mut decoded.problems);
        match fields.get("showInLauncher") {
            None => {}
            Some(Value::Bool(shown)) => record.show_in_launcher = *shown,
            Some(_) => decoded.problems.push(format!("“{key}”: “showInLauncher” needs true or false")),
        }
        decoded.records.insert(key.clone(), record);
    }
    Some(decoded)
}

fn text(value: &Option<String>) -> Value {
    value.clone().map_or(Value::Null, Value::String)
}

fn read_text(json: Option<&Value>, field: &str, name: &str, value: &mut Option<String>, problems: &mut Vec<String>) {
    match json {
        None => {}
        Some(Value::Null) => *value = None,
        Some(Value::String(text)) => *value = Some(text.clone()),
        Some(_) => problems.push(format!("“{name}”: “{field}” needs quotes, or null")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json as j;

    use super::*;

    // LauncherFileTests `testRoundTrip`.
    #[test]
    fn round_trip() {
        let safari = Record { shortcut: Some("hyper+s".into()), alias: Some("web".into()), show_in_launcher: true };
        let hidden = Record { shortcut: None, alias: None, show_in_launcher: false };
        let value = json(&[("com.apple.Safari".into(), safari.clone()), ("com.example.hidden".into(), hidden.clone())]);
        let keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["com.apple.Safari", "com.example.hidden"], "records keep the order given");
        let fields: Vec<&String> = value["com.example.hidden"].as_object().unwrap().keys().collect();
        assert_eq!(fields, ["shortcut", "alias", "showInLauncher"], "every field is written");
        assert_eq!(value["com.example.hidden"]["shortcut"], Value::Null, "…an absent one as null");
        let decoded = records(&value, |_| Record::default()).unwrap();
        assert_eq!(
            decoded.records,
            HashMap::from([("com.apple.Safari".to_string(), safari), ("com.example.hidden".to_string(), hidden.clone())]),
            "the records read back"
        );
        assert!(decoded.problems.is_empty(), "with nothing to report");
        assert!(Record::default().is_empty(), "a default record is empty");
        assert!(!hidden.is_empty(), "a hidden one is not");
    }

    // LauncherFileTests `testHandEdits`.
    #[test]
    fn hand_edits() {
        let current = Record { shortcut: Some("hyper+l".into()), alias: Some("old".into()), show_in_launcher: false };
        let decoded = records(
            &j!({
                "lock-screen": {"alias": "lock"},
                "sleep": {"shortcut": 5, "alias": true, "showInLauncher": "no"},
                "log-out": {"shortcut": null, "alias": null, "showInLauncher": true},
                "restart": "cmd+r"
            }),
            |_| current.clone(),
        )
        .unwrap();
        assert_eq!(
            decoded.records["lock-screen"],
            Record { shortcut: Some("hyper+l".into()), alias: Some("lock".into()), show_in_launcher: false },
            "a field left out keeps its value"
        );
        assert_eq!(decoded.records["sleep"], current, "a field of the wrong type keeps its value");
        assert_eq!(decoded.records["log-out"], Record::default(), "null clears");
        assert_eq!(decoded.records["restart"], current, "a record that isn't an object keeps its value");
        assert_eq!(decoded.problems.len(), 4, "each mistake is reported");
        assert!(records(&j!([]), |_| Record::default()).is_none(), "a list is not an object");
    }
}

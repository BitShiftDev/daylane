//! Mail-Regeln als Datei, zum Sichern vor dem Abmelden und zum Mitnehmen.
//!
//! Die Datei ist JSON und enthält die Regeln, wie sie in der Datenbank liegen,
//! nur mit dem Pfad des Zielordners statt seiner ID: Die gilt nur in einem
//! Postfach. Beim Lesen wird der Ordner nach diesem Pfad gesucht. Jede Regel
//! steht für sich, damit eine unlesbare die übrigen nicht aufhält.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db::FolderEntry;
use crate::rules::{Definition, Rule, RuleAction, validate_name};
use crate::texts;

const FORMAT: &str = "daylane-mail-rules";
const VERSION: u32 = 1;
/// Größer ist keine Datei von Daylane.
pub const MAX_SIZE: usize = 5 * 1024 * 1024;
/// So viele Regeln darf eine Datei enthalten.
pub const MAX_RULES: usize = 500;
/// So tief liegt kein Ordner; schützt vor einem Kreis.
const MAX_FOLDER_DEPTH: usize = 50;

#[derive(Debug, Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    rules: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    name: String,
    enabled: bool,
    definition: Value,
}

/// Eine Regel aus einer Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRule {
    pub name: String,
    pub enabled: bool,
    /// `None`, wenn diese Version die Regel nicht lesen kann.
    pub definition: Option<Definition>,
    /// Pfad des Zielordners, den es hier nicht gibt. Die ID in der Definition
    /// ist dann leer, und jemand muss einen anderen wählen.
    pub missing_folder: Option<String>,
}

/// Schreibt die lesbaren Regeln als Datei.
pub fn write(rules: &[Rule], folders: &[FolderEntry]) -> serde_json::Result<String> {
    let rules = rules
        .iter()
        .filter_map(|rule| Some((rule, rule.definition.as_ref()?)))
        .map(|(rule, definition)| {
            let mut definition = serde_json::to_value(definition)?;
            for action in moves(&mut definition) {
                let id = action.remove("folderId");
                let id = id.as_ref().and_then(Value::as_str).unwrap_or_default();
                action.insert("folder".into(), json!(folder_path(folders, id)));
            }
            Ok(json!({
                "name": rule.name,
                "enabled": rule.enabled,
                "definition": definition,
            }))
        })
        .collect::<serde_json::Result<_>>()?;
    let mut text = serde_json::to_string_pretty(&File {
        format: FORMAT.into(),
        version: VERSION,
        rules,
    })?;
    text.push('\n');
    Ok(text)
}

/// Liest eine Datei und sucht die Zielordner; der Fehler ist für den Benutzer.
pub fn read(content: &str, folders: &[FolderEntry]) -> Result<Vec<FileRule>, String> {
    if content.len() > MAX_SIZE {
        return Err(texts::rules::backup_too_large().into());
    }
    // Manche Editoren setzen eine Markierung an den Anfang.
    let content = content.trim_start_matches('\u{feff}');
    let file = serde_json::from_str::<File>(content)
        .ok()
        .filter(|f| f.format == FORMAT)
        .ok_or(texts::rules::not_a_backup())?;
    if file.version != VERSION {
        return Err(texts::rules::backup_newer_version().into());
    }
    if file.rules.len() > MAX_RULES {
        return Err(texts::rules::backup_too_long(MAX_RULES));
    }
    file.rules
        .into_iter()
        .map(|rule| {
            serde_json::from_value::<Entry>(rule)
                .ok()
                .filter(|entry| validate_name(&entry.name).is_ok())
                .map(|entry| to_rule(entry, folders))
                .ok_or_else(|| texts::rules::backup_damaged().to_owned())
        })
        .collect()
}

fn to_rule(entry: Entry, folders: &[FolderEntry]) -> FileRule {
    let Entry {
        name,
        enabled,
        mut definition,
    } = entry;
    let mut missing_folder = None;
    for action in moves(&mut definition) {
        let path = action
            .remove("folder")
            .and_then(|p| serde_json::from_value::<Vec<String>>(p).ok())
            .unwrap_or_default();
        let id = find_folder(folders, &path);
        if id.is_none() {
            missing_folder = Some(path.join(" / "));
        }
        action.insert("folderId".into(), json!(id.unwrap_or_default()));
    }
    let definition = Definition::parse(&definition.to_string());
    FileRule {
        missing_folder: missing_folder.filter(|_| definition.is_some()),
        name: name.trim().to_owned(),
        enabled,
        definition,
    }
}

/// Die Aktionen „verschieben“ einer Definition als JSON.
fn moves(definition: &mut Value) -> impl Iterator<Item = &mut serde_json::Map<String, Value>> {
    definition
        .get_mut("actions")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
        .filter(|a| a.get("action").and_then(Value::as_str) == Some("move"))
}

/// Namen von oben bis zum Ordner; leer, wenn es ihn nicht mehr gibt.
fn folder_path(folders: &[FolderEntry], id: &str) -> Vec<String> {
    let mut path = Vec::new();
    let mut next = Some(id);
    while let Some(entry) = next.and_then(|id| folders.iter().find(|f| f.folder.id == id)) {
        if path.len() == MAX_FOLDER_DEPTH {
            break;
        }
        path.push(entry.folder.display_name.clone().unwrap_or_default());
        next = entry.folder.parent_id.as_deref();
    }
    path.reverse();
    path
}

/// Wie beim Anbieter zählt Groß- und Kleinschreibung in Ordnernamen nicht.
fn find_folder(folders: &[FolderEntry], path: &[String]) -> Option<String> {
    let normalize = |path: &[String]| path.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>();
    let wanted = normalize(path);
    if wanted.is_empty() {
        return None;
    }
    folders
        .iter()
        .find(|f| normalize(&folder_path(folders, &f.folder.id)) == wanted)
        .map(|f| f.folder.id.clone())
}

/// Fehlt der Definition der Zielordner, den jemand noch wählen muss?
pub fn lacks_folder(definition: &Definition) -> bool {
    definition
        .actions
        .iter()
        .any(|a| matches!(a, RuleAction::Move { folder_id } if folder_id.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MailFolder;
    use crate::rules::{Condition, TextMatch, Wait};
    use crate::texts::tests_support::in_english;

    fn folder(id: &str, parent: Option<&str>, name: &str) -> FolderEntry {
        FolderEntry {
            folder: MailFolder {
                id: id.into(),
                // Der oberste Ordner hat einen Elternordner, den Daylane nicht kennt.
                parent_id: Some(parent.unwrap_or("root").into()),
                display_name: Some(name.into()),
                ..MailFolder::default()
            },
            well_known_name: None,
        }
    }

    fn rule(name: &str, actions: Vec<RuleAction>) -> Rule {
        Rule {
            id: format!("id-{name}"),
            name: name.into(),
            enabled: name != "Pausiert",
            definition: Some(Definition {
                version: 1,
                when: Condition::From {
                    matching: TextMatch::Contains,
                    values: vec!["shop".into()],
                },
                actions,
                stop: false,
                wait: Some(Wait {
                    days: 7,
                    only_read: true,
                }),
            }),
        }
    }

    fn to(id: &str) -> RuleAction {
        RuleAction::Move {
            folder_id: id.into(),
        }
    }

    #[test]
    fn finds_folders_by_path_in_another_mailbox() {
        let here = [
            folder("a", None, "Kunden"),
            folder("b", Some("a"), "Rechnungen"),
            folder("c", None, "Rechnungen"),
        ];
        let rules = [
            rule("Nach unten", vec![RuleAction::Flag, to("b")]),
            rule("Pausiert", vec![RuleAction::Archive]),
        ];
        let text = write(&rules, &here).unwrap();
        assert!(!text.contains("folderId"), "{text}");
        assert!(!text.contains("id-"), "{text}");

        let there = [
            folder("x", None, "Rechnungen"),
            folder("y", None, "kunden"),
            folder("z", Some("y"), "Rechnungen"),
        ];
        let read = read(&text, &there).unwrap();
        assert_eq!(read[0].name, "Nach unten");
        assert_eq!(read[0].missing_folder, None);
        let definition = read[0].definition.as_ref().unwrap();
        assert_eq!(definition.actions, [RuleAction::Flag, to("z")]);
        assert_eq!(definition.wait, rules[0].definition.as_ref().unwrap().wait);
        assert!(read[0].enabled);
        assert!(!read[1].enabled);
        assert_eq!(read[1].definition, rules[1].definition);
    }

    #[test]
    fn names_the_folder_that_is_missing() {
        let here = [folder("a", None, "Kunden"), folder("b", Some("a"), "Nord")];
        let text = write(&[rule("r", vec![to("b")])], &here).unwrap();
        let read = read(&text, &here[..1]).unwrap();
        assert_eq!(read[0].missing_folder.as_deref(), Some("Kunden / Nord"));
        assert!(lacks_folder(read[0].definition.as_ref().unwrap()));

        // Beim Sichern fehlte er schon.
        let text = write(&[rule("r", vec![to("weg")])], &here).unwrap();
        let read = super::read(&text, &here).unwrap();
        assert_eq!(read[0].missing_folder.as_deref(), Some(""));
    }

    #[test]
    fn keeps_the_other_rules_when_one_is_from_a_newer_version() {
        let mut newer = rule("Neu", vec![RuleAction::Flag]);
        newer.definition.as_mut().unwrap().version = 9;
        let text = write(&[newer, rule("Alt", vec![RuleAction::Flag])], &[]).unwrap();
        let read = read(&text, &[]).unwrap();
        assert_eq!(read[0].definition, None);
        assert!(read[1].definition.is_some());
    }

    #[test]
    fn skips_unreadable_rules_when_writing() {
        let mut unreadable = rule("Unlesbar", vec![]);
        unreadable.definition = None;
        let text = write(&[unreadable], &[]).unwrap();
        assert_eq!(read(&text, &[]).unwrap(), []);
    }

    #[test]
    fn a_circle_of_folders_ends() {
        let circle = [folder("a", Some("b"), "A"), folder("b", Some("a"), "B")];
        assert_eq!(folder_path(&circle, "a").len(), MAX_FOLDER_DEPTH);
    }

    #[test]
    fn rejects_other_files() {
        for other in [
            "",
            "[]",
            r#"{"rules": []}"#,
            r#"{"format": "x", "version": 1, "rules": []}"#,
        ] {
            assert!(read(other, &[]).is_err(), "{other}");
        }
        let newer = r#"{"format": "daylane-mail-rules", "version": 2, "rules": []}"#;
        assert!(read(newer, &[]).unwrap_err().contains("neueren Version"));
        let broken = r#"{"format": "daylane-mail-rules", "version": 1, "rules": [{"name": ""}]}"#;
        assert!(read(broken, &[]).unwrap_err().contains("beschädigt"));
        let marked = "\u{feff}{\"format\": \"daylane-mail-rules\", \"version\": 1, \"rules\": []}";
        assert_eq!(read(marked, &[]).unwrap(), []);
    }

    #[test]
    fn says_in_english_why_a_file_does_not_load() {
        let _english = in_english();
        let error = |content: &str| read(content, &[]).unwrap_err();
        assert_eq!(error("{}"), "This is not a backup of Daylane rules.");
        assert_eq!(
            error(&" ".repeat(MAX_SIZE + 1)),
            "The file is too large to be a backup of rules."
        );
    }
}

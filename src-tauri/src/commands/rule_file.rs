//! Mail-Regeln als Datei sichern und wieder laden (`rule_file.rs`). Die Datei
//! landet im Download-Ordner; gelesen wird sie in der Oberfläche, der Kern
//! bekommt nur ihren Inhalt und keinen Pfad.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::attachments::{downloads, write_new};
use super::rules::supported;
use super::{AppState, CommandError, CommandResult, ErrorKind, SavedFile};
use crate::auth;
use crate::db::{self, NewRule};
use crate::provider::Capabilities;
use crate::rule_file::{self, FileRule, MAX_RULES, lacks_folder};
use crate::rules::{Definition, Targets, validate_name};
use crate::sync::rules::rule_targets;
use crate::texts;

/// Eine Regel aus einer Datei, vor dem Laden.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadRule {
    #[serde(flatten)]
    rule: FileRule,
    /// Eine Regel mit denselben Bedingungen und Aktionen gibt es schon.
    known: bool,
    /// Warum sie sich nicht laden lässt.
    problem: Option<String>,
}

/// Eine Regel, die geladen werden soll.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleToLoad {
    name: String,
    enabled: bool,
    definition: Definition,
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(ErrorKind::Invalid, message)
}

/// Sichert alle Regeln in eine neue Datei im Download-Ordner.
#[tauri::command]
pub async fn export_mail_rules(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> CommandResult<SavedFile> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let rules = db::mail_rules(&state.db, account_id).await?;
    let folders = db::list_folder_entries(&state.db, account_id).await?;
    let failed = |e: String| CommandError::new(ErrorKind::Other, texts::rules::not_backed_up(&e));
    let text = rule_file::write(&rules, &folders).map_err(|e| failed(e.to_string()))?;
    let dir = downloads(&app)?;
    let path = tauri::async_runtime::spawn_blocking(move || {
        write_new(&dir, texts::rules::backup_file(), text.as_bytes())
    })
    .await
    .map_err(|e| failed(e.to_string()))?
    .map_err(|e| failed(e.to_string()))?;
    Ok(SavedFile::at(&path))
}

/// Liest den Inhalt einer Sicherung, ohne etwas zu ändern.
#[tauri::command]
pub async fn read_mail_rules(
    state: State<'_, AppState>,
    account_id: String,
    content: String,
) -> CommandResult<Vec<ReadRule>> {
    let account = state.account(&account_id)?;
    let account_id = account.id();
    let mut folders = db::list_folder_entries(&state.db, account_id).await?;
    // Ein gelöschter Zielordner fehlt; jemand wählt dafür einen anderen.
    let trashed = db::trashed_folders(&folders);
    folders.retain(|f| !trashed.contains(&f.folder.id));
    let targets = rule_targets(&state.db, account_id).await?;
    let present: Vec<Definition> = db::mail_rules(&state.db, account_id)
        .await?
        .into_iter()
        .filter_map(|r| r.definition)
        .collect();
    Ok(rule_file::read(&content, &folders)
        .map_err(invalid)?
        .into_iter()
        .map(|rule| ReadRule {
            known: rule
                .definition
                .as_ref()
                .is_some_and(|d| present.contains(d)),
            problem: problem(&rule, &targets, account.capabilities()),
            rule,
        })
        .collect())
}

fn problem(rule: &FileRule, targets: &Targets, account: Capabilities) -> Option<String> {
    let Some(definition) = &rule.definition else {
        return Some(texts::rules::newer_version().into());
    };
    supported(definition, account)
        .and_then(|()| {
            if lacks_folder(definition) {
                // Den Ordner wählt jemand noch; den Rest prüft das Laden.
                definition.validate_conditions()
            } else {
                definition.validate(targets)
            }
        })
        .err()
}

/// Legt Regeln aus einer Sicherung am Ende der Reihenfolge an, alle oder
/// keine. Gibt zurück, wie viele es sind.
#[tauri::command]
pub async fn import_mail_rules(
    state: State<'_, AppState>,
    account_id: String,
    rules: Vec<RuleToLoad>,
) -> CommandResult<usize> {
    let account = state.mailbox_able(&account_id, |c| c.rules)?;
    let account_id = account.id();
    let targets = rule_targets(&state.db, account_id).await?;
    let rules = checked(rules, &targets, account.capabilities()).map_err(invalid)?;
    db::insert_mail_rules(&state.db, account_id, &rules).await?;
    Ok(rules.len())
}

fn checked(
    rules: Vec<RuleToLoad>,
    targets: &Targets,
    account: Capabilities,
) -> Result<Vec<NewRule>, String> {
    if rules.len() > MAX_RULES {
        return Err(texts::rules::too_many_to_load(MAX_RULES));
    }
    rules
        .into_iter()
        .map(|rule| {
            let name = rule.name.trim().to_owned();
            validate_name(&name)?;
            supported(&rule.definition, account)
                .and_then(|()| rule.definition.validate(targets))
                .map_err(|e| texts::rules::in_rule(&name, &e))?;
            Ok(NewRule {
                id: auth::pkce::random_token(),
                name,
                enabled: rule.enabled,
                definition: rule.definition,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{Condition, RuleAction, TextMatch};
    use crate::texts::tests_support::in_english;

    fn definition(folder_id: &str) -> Definition {
        Definition {
            version: 1,
            when: Condition::Subject {
                matching: TextMatch::Contains,
                values: vec!["Rechnung".into()],
            },
            actions: vec![RuleAction::Move {
                folder_id: folder_id.into(),
            }],
            stop: false,
            wait: None,
        }
    }

    fn targets() -> Targets {
        Targets {
            folders: ["f-1".into(), "inbox".into()].into(),
            forbidden: ["inbox".into()].into(),
            ..Targets::default()
        }
    }

    fn to_load(name: &str, folder_id: &str) -> RuleToLoad {
        RuleToLoad {
            name: name.into(),
            enabled: false,
            definition: definition(folder_id),
        }
    }

    fn from_file(definition: Option<Definition>) -> FileRule {
        FileRule {
            name: "Rechnungen".into(),
            enabled: true,
            definition,
            missing_folder: None,
        }
    }

    #[test]
    fn says_why_a_rule_cannot_be_loaded() {
        let problem =
            |definition| problem(&from_file(definition), &targets(), Capabilities::default());
        assert_eq!(problem(Some(definition("f-1"))), None);
        // Dafür lässt sich noch ein Ordner wählen.
        assert_eq!(problem(Some(definition(""))), None);
        assert!(problem(None).unwrap().contains("neueren Version"));
        assert!(problem(Some(definition("inbox"))).is_some());
        let mut empty = definition("");
        empty.when = Condition::Subject {
            matching: TextMatch::Contains,
            values: vec![],
        };
        assert!(problem(Some(empty)).is_some());
    }

    #[test]
    fn loads_all_rules_or_none() {
        let good = checked(
            vec![to_load(" A ", "f-1"), to_load("B", "f-1")],
            &targets(),
            Capabilities::default(),
        )
        .unwrap();
        assert_eq!(good[0].name, "A");
        assert!(!good[0].enabled);
        assert_ne!(good[0].id, good[1].id);

        let error = checked(
            vec![to_load("A", "f-1"), to_load("B", "")],
            &targets(),
            Capabilities::default(),
        )
        .unwrap_err();
        assert!(error.starts_with("„B“: "), "{error}");
    }

    #[test]
    fn categories_need_an_account_that_has_them() {
        let mut rule = definition("");
        rule.actions.push(RuleAction::Categorize {
            categories: vec!["Projekt".into()],
        });
        let problem = |account| problem(&from_file(Some(rule.clone())), &targets(), account);
        let with = Capabilities {
            categories: true,
            ..Capabilities::default()
        };
        assert_eq!(problem(with), None);
        let without = problem(Capabilities::default());
        assert_eq!(without.unwrap(), "Dieses Konto kennt keine Kategorien.");
    }

    #[test]
    fn speaks_english_down_to_the_name_of_the_file() {
        assert_eq!(texts::rules::backup_file(), "Daylane-Regeln.json");
        let _english = in_english();
        assert_eq!(texts::rules::backup_file(), "Daylane rules.json");
        assert_eq!(
            problem(&from_file(None), &targets(), Capabilities::default()).unwrap(),
            "This rule comes from a newer version of Daylane."
        );
        let error =
            checked(vec![to_load("B", "")], &targets(), Capabilities::default()).unwrap_err();
        assert_eq!(error, "“B”: The target folder no longer exists.");
    }
}

//! Einstellungen für die Oberfläche: lesen und speichern (`settings.json`),
//! dazu, was die Seite „Einstellungen“ unter „Konten“ über die Einrichtung zeigt.

use serde::Serialize;
use tauri::State;

use super::{AppState, CommandError, CommandResult, ErrorKind};
use crate::language::{self, LanguageInfo};
use crate::settings::{self, Loaded, Problem, Settings};
use crate::{db, texts};

/// Einstellungen im Speicher, samt dem, was beim Start beim Lesen auffiel.
pub(super) struct SettingsSlot {
    pub(super) settings: Settings,
    /// Es gibt noch keine Datei; gilt bis zum ersten Speichern.
    fresh: bool,
    problem: Option<Problem>,
}

impl From<Loaded> for SettingsSlot {
    fn from(loaded: Loaded) -> Self {
        let mut settings = loaded.settings;
        if loaded.fresh {
            settings.general.language = language::for_new_installation();
        }
        Self {
            settings,
            fresh: loaded.fresh,
            problem: loaded.problem,
        }
    }
}

impl SettingsSlot {
    /// Neue Texte des Kerns entstehen ab jetzt in der eingestellten Sprache.
    pub(super) fn apply_language(&self) {
        texts::set_language(language::effective(self.settings.general.language));
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsState {
    settings: Settings,
    /// Noch keine `settings.json`: Die Oberfläche übernimmt einmalig ihre
    /// Werte aus dem `localStorage` und speichert sie.
    fresh: bool,
    /// Warum die Datei beim Start nicht gelesen werden konnte.
    problem: Option<String>,
    setup: SetupInfo,
}

/// Wie die Anmeldung eingerichtet ist; ändern lässt sich das nur in
/// `config.json` oder über Umgebungsvariablen.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    settings_path: String,
    config_path: String,
    client_id: Option<String>,
    tenant: Option<String>,
    /// Vorschläge aus `/me/people` sind eingeschaltet.
    people: bool,
}

#[tauri::command]
pub fn settings(state: State<'_, AppState>) -> SettingsState {
    let slot = state.settings.read().expect("Sperre nicht vergiftet");
    let config = state.config.as_ref().ok();
    SettingsState {
        settings: slot.settings.clone(),
        fresh: slot.fresh,
        problem: slot.problem.as_ref().map(Problem::to_string),
        setup: SetupInfo {
            settings_path: state.settings_path.display().to_string(),
            config_path: state.config_path.display().to_string(),
            client_id: config.map(|c| c.client_id.clone()),
            tenant: config.map(|c| c.tenant.clone()),
            people: config.is_some_and(|c| c.people),
        },
    }
}

/// Sprache für die Oberfläche; sie fragt danach, bevor sie sonst etwas lädt.
#[tauri::command]
pub fn language() -> LanguageInfo {
    LanguageInfo::new(texts::language())
}

/// Speichert alle Einstellungen auf einmal und liefert sie so zurück, wie sie
/// gelten: Werte außerhalb ihres Bereichs werden zurechtgerückt. Wer die
/// Vorschläge für Regeln abschaltet, löscht damit, worauf sie beruhen.
#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> CommandResult<Settings> {
    let settings = store(&state, settings.normalize())?;
    if !settings.mail.suggest_rules {
        db::clear_filings(&state.db).await?;
    }
    Ok(settings)
}

fn store(state: &AppState, settings: Settings) -> CommandResult<Settings> {
    let mut slot = state.settings.write().expect("Sperre nicht vergiftet");
    settings::save(&state.settings_path, &settings).map_err(|e| {
        CommandError::new(
            ErrorKind::Other,
            texts::common::settings_not_saved(&e.to_string()),
        )
    })?;
    let interval_changed = slot.settings.sync_interval() != settings.sync_interval();
    slot.settings = settings.clone();
    slot.fresh = false;
    slot.problem = None;
    slot.apply_language();
    drop(slot);
    if interval_changed {
        state.settings_changed.send_replace(());
    }
    Ok(settings)
}

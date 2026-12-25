//! Einstellungen für die Oberfläche: lesen und speichern (`settings.json`),
//! dazu, was die Seite „Einstellungen“ unter „Konten“ über die Einrichtung zeigt.

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::notifications::MAIN_WINDOW;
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
            settings.general.language = language::FALLBACK;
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

/// Datums- und Uhrzeitfelder zeichnet WebKit selbst, in der ersten Sprache aus
/// dieser Liste und sonst in der des Systems. Gilt auch für die offene Seite.
#[cfg(target_os = "linux")]
pub fn apply_locale_to_fields(app: &AppHandle) {
    use webkit2gtk::{WebContextExt, WebViewExt};

    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let locale = LanguageInfo::new(texts::language()).locale;
    let applied = window.with_webview(move |webview| {
        if let Some(context) = webview.inner().context() {
            context.set_preferred_languages(&[&locale]);
        }
    });
    if let Err(e) = applied {
        eprintln!("Sprache der Datumsfelder nicht gesetzt: {e}");
    }
}

#[cfg(not(target_os = "linux"))]
pub fn apply_locale_to_fields(_app: &AppHandle) {}

/// Speichert alle Einstellungen auf einmal und liefert sie so zurück, wie sie
/// gelten: Werte außerhalb ihres Bereichs werden zurechtgerückt. Wer die
/// Vorschläge für Regeln abschaltet, löscht damit, worauf sie beruhen.
#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CommandResult<Settings> {
    let before = texts::language();
    let settings = store(&state, settings.normalize())?;
    if texts::language() != before {
        apply_locale_to_fields(&app);
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::language::{Language, tests::effective_on};

    /// Sprache nach einem Start mit `file` als `settings.json`, je `LANG` des
    /// Systems; der nächste Start darf daran nichts ändern.
    fn started(name: &str, file: Option<&str>) -> [Language; 3] {
        let dir = std::env::temp_dir().join(format!("daylane-start-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(settings::SETTINGS_FILE);
        if let Some(text) = file {
            std::fs::write(&path, text).unwrap();
        }
        let slot = SettingsSlot::from(settings::load_at_start(&path));
        let next = SettingsSlot::from(settings::load_at_start(&path));
        assert_eq!(
            next.settings.general.language, slot.settings.general.language,
            "{name}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        ["de_DE.UTF-8", "en_US.UTF-8", "fr_FR.UTF-8"]
            .map(|lang| effective_on(lang, slot.settings.general.language))
    }

    #[test]
    fn language_after_the_start() {
        use Language::{De, En};
        let system = [De, En, En];
        assert_eq!(started("new", None), system);

        // Vorhandene Installationen: ohne Angabe bleibt es bei Deutsch.
        assert_eq!(started("old", Some(r#"{"mail": {}}"#)), [De; 3]);
        let chosen = |choice| format!(r#"{{"general": {{"language": "{choice}"}}}}"#);
        assert_eq!(started("de", Some(&chosen("de"))), [De; 3]);
        assert_eq!(started("en", Some(&chosen("en"))), [En; 3]);
        assert_eq!(started("system", Some(&chosen("system"))), system);

        // Beschädigt: die Wahl von vorher, wenn sie noch zu lesen ist.
        assert_eq!(
            started(
                "value",
                Some(r#"{"general": {"language": "en", "theme": 7}}"#)
            ),
            [En; 3]
        );
        assert_eq!(
            started("cut", Some(r#"{"general": {"language": "de", "th"#)),
            [De; 3]
        );
        // Aus der Zeit vor der Sprachwahl, auch wenn sie abgeschnitten ist.
        assert_eq!(
            started("cut-old", Some(r#"{"general":{"theme":"li"#)),
            [De; 3]
        );
        assert_eq!(
            started("value-old", Some(r#"{"general": {"theme": "bunt"}}"#)),
            [De; 3]
        );
        // Nichts zu erkennen.
        assert_eq!(started("cut-early", Some(r#"{"general": {"#)), system);
        assert_eq!(started("empty", Some("")), system);
    }
}

//! Sprache der App: welche gilt, und in welcher Region Zahlen und Daten stehen.
//!
//! Es gilt die Wahl aus `settings.json` ([`resolve`]). Fehlt sie in einer
//! vorhandenen Datei, bleibt es bei Deutsch, denn so kannten es alle vor der
//! Sprachwahl. Neue Installationen folgen dem System; ist dessen Sprache nicht
//! dabei, gilt Englisch. Aus einer beschädigten Datei rettet [`rescue`] die Wahl.
//!
//! Zum Testen geht die Umgebungsvariable [`LANGUAGE_VAR`] allem vor.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `de` oder `en` legt die Sprache fest, alles andere zählt nicht. Nur zum Testen.
pub const LANGUAGE_VAR: &str = "DAYLANE_LANGUAGE";

/// Woher die Sprache kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Vorgegeben, die Einstellungen zählen nicht.
    Fixed(Language),
    Settings,
}

impl Mode {
    fn read() -> Self {
        Self::from_var(&std::env::var(LANGUAGE_VAR).unwrap_or_default())
    }

    fn from_var(var: &str) -> Self {
        Language::from_tag(var).map_or(Mode::Settings, Mode::Fixed)
    }

    fn language(self, choice: Option<LanguageChoice>, system: &SystemLocale) -> Language {
        match self {
            Mode::Fixed(language) => language,
            Mode::Settings => resolve(choice, system),
        }
    }
}

/// Sprachen, für die es Texte gibt (`crate::texts` und `src/app/texts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    De,
    En,
}

/// Wahl in den Einstellungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LanguageChoice {
    /// Folgt dem System.
    System,
    De,
    En,
}

/// Wahl neuer Installationen und wenn sich eine frühere nicht mehr feststellen lässt.
pub const FALLBACK: Option<LanguageChoice> = Some(LanguageChoice::System);

/// Was die Oberfläche beim Start erfährt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanguageInfo {
    pub language: Language,
    /// Sprache samt Region für Zahlen und Daten, etwa `en-GB`.
    pub locale: String,
}

impl Language {
    /// Kürzel nach BCP 47, etwa für `<html lang>`.
    pub fn tag(self) -> &'static str {
        match self {
            Language::De => "de",
            Language::En => "en",
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        [Language::De, Language::En]
            .into_iter()
            .find(|l| l.tag() == tag)
    }
}

/// Sprache und Region des Systems, wie sie glibc aus der Umgebung liest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemLocale {
    /// Sprachen in der gewünschten Reihenfolge, etwa `["fr", "de"]`.
    languages: Vec<String>,
    /// Region für Zahlen und Daten, etwa `US`.
    region: Option<String>,
}

impl SystemLocale {
    pub fn read() -> Self {
        Self::from_vars(|name| std::env::var(name).ok())
    }

    fn from_vars(var: impl Fn(&str) -> Option<String>) -> Self {
        let first = |names: [&str; 3]| {
            names
                .into_iter()
                .find_map(|n| var(n).filter(|v| !v.is_empty()))
        };
        let messages = first(["LC_ALL", "LC_MESSAGES", "LANG"]);
        let formats = first(["LC_ALL", "LC_TIME", "LANG"]);
        let main = messages.as_deref().and_then(parse);
        // Wie bei gettext gilt die Liste in LANGUAGE nur, wenn überhaupt eine Sprache gesetzt ist.
        let list = main
            .as_ref()
            .and_then(|_| var("LANGUAGE"))
            .unwrap_or_default();
        let languages = list
            .split(':')
            .filter_map(parse)
            .chain(main)
            .map(|(language, _)| language)
            .collect();
        let region = formats.as_deref().and_then(parse).and_then(|(_, r)| r);
        Self { languages, region }
    }
}

/// `("en", Some("US"))` aus `en_US.UTF-8`; `None` für `C` und `POSIX`.
fn parse(value: &str) -> Option<(String, Option<String>)> {
    let name = value.split(['.', '@']).next()?;
    let mut parts = name.split('_');
    let language = parts.next()?;
    if !(2..=3).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let region = parts
        .next()
        .filter(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase()));
    Some((language.to_owned(), region.map(str::to_owned)))
}

/// Sprache zur Wahl aus den Einstellungen; `None` steht für eine Datei ohne Angabe.
fn resolve(choice: Option<LanguageChoice>, system: &SystemLocale) -> Language {
    match choice {
        Some(LanguageChoice::De) | None => Language::De,
        Some(LanguageChoice::En) => Language::En,
        Some(LanguageChoice::System) => system
            .languages
            .iter()
            .find_map(|tag| Language::from_tag(tag))
            .unwrap_or(Language::En),
    }
}

/// Sprache, die mit dieser Wahl gerade gilt.
pub fn effective(choice: Option<LanguageChoice>) -> Language {
    Mode::read().language(choice, &SystemLocale::read())
}

/// Wahl aus dem Text einer beschädigten `settings.json`. Lässt sich nicht
/// erkennen, welche darin stand, gilt das System. Eine lesbare Datei ohne
/// Angabe ist dagegen eine aus der Zeit vor der Sprachwahl: `None`, also Deutsch.
pub fn rescue(text: &str) -> Option<LanguageChoice> {
    match serde_json::from_str::<Value>(text) {
        // Nur einzelne Werte passen nicht, der Aufbau stimmt.
        Ok(Value::Object(file)) => match file.get("general").and_then(|g| g.get("language")) {
            Some(value) => serde_json::from_value(value.clone()).unwrap_or(FALLBACK),
            None => None,
        },
        Ok(_) => FALLBACK,
        // Etwa abgeschnitten. Im Text eines anderen Feldes stünden vor den
        // Anführungszeichen Schrägstriche; so geschrieben ist es immer der Schlüssel.
        Err(_) => text
            .split_once("\"language\"")
            .and_then(|(_, rest)| rest.trim_start().strip_prefix(':'))
            .and_then(|rest| {
                let end = rest.find([',', '}', '\n']).unwrap_or(rest.len());
                serde_json::from_str(&rest[..end]).ok()
            })
            .unwrap_or(FALLBACK),
    }
}

impl LanguageInfo {
    pub fn new(language: Language) -> Self {
        Self::with_system(language, &SystemLocale::read())
    }

    /// Auf Englisch gilt die Region des Systems, wenn es selbst auf Englisch
    /// steht, sonst die britische Form: 24 Stunden und Tag vor Monat.
    fn with_system(language: Language, system: &SystemLocale) -> Self {
        let english_system = system.languages.first().is_some_and(|l| l == "en");
        let locale = match (language, &system.region) {
            (Language::De, _) => "de-DE".to_owned(),
            (Language::En, Some(region)) if english_system => format!("en-{region}"),
            (Language::En, _) => "en-GB".to_owned(),
        };
        Self { language, locale }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Sprache zur Wahl auf einem System mit diesem `LANG`.
    pub(crate) fn effective_on(lang: &str, choice: Option<LanguageChoice>) -> Language {
        resolve(choice, &system(&[("LANG", lang)]))
    }

    fn system(vars: &[(&str, &str)]) -> SystemLocale {
        SystemLocale::from_vars(|name| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn choice_wins_over_system() {
        let english = system(&[("LANG", "en_US.UTF-8")]);
        let german = system(&[("LANG", "de_DE.UTF-8")]);
        assert_eq!(resolve(Some(LanguageChoice::De), &english), Language::De);
        assert_eq!(resolve(Some(LanguageChoice::En), &german), Language::En);
        // Eine Datei aus der Zeit vor der Sprachwahl.
        assert_eq!(resolve(None, &english), Language::De);
    }

    #[test]
    fn new_installations_follow_the_system_or_get_english() {
        for (lang, expected) in [
            ("de_DE.UTF-8", Language::De),
            ("de_AT@euro", Language::De),
            ("en_US.UTF-8", Language::En),
            ("fr_FR.UTF-8", Language::En),
            ("C.UTF-8", Language::En),
            ("POSIX", Language::En),
            ("", Language::En),
        ] {
            assert_eq!(
                resolve(FALLBACK, &system(&[("LANG", lang)])),
                expected,
                "{lang}"
            );
        }
    }

    #[test]
    fn system_language_follows_the_order_of_gettext() {
        let german = |vars| resolve(Some(LanguageChoice::System), &system(vars)) == Language::De;
        assert!(german(&[("LC_ALL", "de_DE"), ("LANG", "en_US")]));
        assert!(german(&[
            ("LC_ALL", ""),
            ("LC_MESSAGES", "de_DE"),
            ("LANG", "en_US")
        ]));
        // Von mehreren gewünschten zählt die erste, für die es Texte gibt.
        assert!(german(&[("LANGUAGE", "fr:de:en"), ("LANG", "fr_FR.UTF-8")]));
        assert!(!german(&[("LANGUAGE", "de"), ("LANG", "C.UTF-8")]));
        assert!(!german(&[("LC_TIME", "de_DE"), ("LANG", "en_US")]));
    }

    #[test]
    fn the_variable_wins_over_the_settings() {
        let english = system(&[("LANG", "en_US.UTF-8")]);
        let language = |var, choice| Mode::from_var(var).language(choice, &english);
        assert_eq!(language("en", Some(LanguageChoice::De)), Language::En);
        assert_eq!(language("de", Some(LanguageChoice::En)), Language::De);
        for var in ["", "fr", "EN", "settings"] {
            assert_eq!(language(var, None), Language::De, "{var:?}");
            for choice in [LanguageChoice::En, LanguageChoice::System] {
                assert_eq!(language(var, Some(choice)), Language::En, "{var:?}");
            }
        }
    }

    #[test]
    fn rescue_finds_the_choice_in_a_damaged_file() {
        use LanguageChoice::{De, En, System};
        for (text, expected) in [
            // Aufbau in Ordnung, ein anderer Wert passt nicht.
            (r#"{"general": {"language": "en"}, "mail": 1}"#, Some(En)),
            (
                r#"{"general": {"theme": "bunt", "language": "de"}}"#,
                Some(De),
            ),
            // Aus der Zeit vor der Sprachwahl.
            (r#"{"general": {"language": null}, "mail": 1}"#, None),
            (r#"{"general": {"theme": "bunt"}}"#, None),
            (r#"{"mail": {"threaded": "ja"}}"#, None),
            // Die Wahl selbst ist unbrauchbar.
            (r#"{"general": {"language": "xx"}}"#, Some(System)),
            // Kein gültiges JSON mehr.
            (
                "{\n  \"general\": {\n    \"language\": \"en\",\n    \"the",
                Some(En),
            ),
            (r#"{"general": {"language" : "de"}, "mail": {"#, Some(De)),
            (
                r#"{"general": {"language": "system", "theme"}}"#,
                Some(System),
            ),
            (r#"{"general": {"language": null, "mail"}"#, None),
            (r#"{"general": {"language": "en""#, Some(En)),
            (r#"{"general": {"language": "e"#, Some(System)),
            (
                r#"{"mail": {"signature": "\"language\": \"en\", "#,
                Some(System),
            ),
            (r#"{"general": {"theme": "li"#, Some(System)),
            ("\0\0\0", Some(System)),
            ("[]", Some(System)),
            ("", Some(System)),
        ] {
            assert_eq!(rescue(text), expected, "{text}");
        }
    }

    #[test]
    fn english_formats_follow_an_english_system() {
        let locale =
            |language, vars: &[_]| LanguageInfo::with_system(language, &system(vars)).locale;
        let english = |vars| locale(Language::En, vars);
        assert_eq!(english(&[("LANG", "en_US.UTF-8")]), "en-US");
        assert_eq!(english(&[("LANG", "en_US"), ("LC_TIME", "de_DE")]), "en-DE");
        for vars in [
            &[("LANG", "de_DE.UTF-8")][..],
            &[("LANG", "de_DE.UTF-8"), ("LC_TIME", "en_US.UTF-8")],
            &[("LANG", "en_US.UTF-8"), ("LC_TIME", "C.UTF-8")],
            &[("LANG", "en")],
            &[("LANG", "C.UTF-8")],
            &[],
        ] {
            assert_eq!(english(vars), "en-GB", "{vars:?}");
        }
        assert_eq!(locale(Language::De, &[("LANG", "en_US.UTF-8")]), "de-DE");
    }

    #[test]
    fn interface_gets_short_names() {
        let info = LanguageInfo {
            language: Language::En,
            locale: "en-GB".into(),
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({ "language": "en", "locale": "en-GB" })
        );
    }
}

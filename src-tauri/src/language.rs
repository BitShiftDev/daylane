//! Sprache der App: welche gilt, und in welcher Region Zahlen und Daten stehen.
//!
//! Vorgesehen sind diese Regeln: Es gilt die Wahl aus `settings.json`
//! ([`resolve`]). Fehlt sie in einer vorhandenen Datei, bleibt es bei Deutsch,
//! denn so kannten es alle bisher. Neue Installationen folgen dem System
//! ([`for_new_installation`]); ist dessen Sprache nicht dabei, gilt Englisch.
//!
//! Noch ist die Sprachwahl nicht freigeschaltet: Wirksam ist allein die
//! Umgebungsvariable [`LANGUAGE_VAR`], ohne sie gilt Deutsch. Zum Freischalten
//! genügt es, dass [`Mode::from_var`] ohne sie `Settings` liefert.

use serde::{Deserialize, Serialize};

/// `de` oder `en` legt die Sprache fest, mit `settings` gelten schon die Regeln
/// für später. Nur zum Testen; alles andere zählt nicht.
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
        match var {
            "settings" => Mode::Settings,
            _ => Mode::Fixed(Language::from_tag(var).unwrap_or(Language::De)),
        }
    }

    fn language(self, choice: Option<LanguageChoice>, system: &SystemLocale) -> Language {
        match self {
            Mode::Fixed(language) => language,
            Mode::Settings => resolve(choice, system),
        }
    }

    /// Solange die Wahl nicht zählt, steht sie auch nicht in der Datei: Wer
    /// Daylane bis dahin auf Deutsch einrichtet, soll dabei bleiben.
    fn for_new_installation(self) -> Option<LanguageChoice> {
        (self == Mode::Settings).then_some(LanguageChoice::System)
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

/// Wahl, mit der eine neue Installation beginnt, solange es keine
/// `settings.json` gibt. Das erste Speichern hält sie fest.
pub fn for_new_installation() -> Option<LanguageChoice> {
    Mode::read().for_new_installation()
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
mod tests {
    use super::*;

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
            let choice = Mode::Settings.for_new_installation();
            assert_eq!(
                resolve(choice, &system(&[("LANG", lang)])),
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
    fn only_the_variable_counts_for_now() {
        let english = system(&[("LANG", "en_US.UTF-8")]);
        let language = |var, choice| Mode::from_var(var).language(choice, &english);
        for var in ["", "de", "fr", "EN"] {
            assert_eq!(
                language(var, Some(LanguageChoice::En)),
                Language::De,
                "{var:?}"
            );
            assert_eq!(Mode::from_var(var).for_new_installation(), None, "{var:?}");
        }
        assert_eq!(language("en", Some(LanguageChoice::De)), Language::En);
        assert_eq!(language("settings", Some(LanguageChoice::En)), Language::En);
        assert_eq!(language("settings", None), Language::De);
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

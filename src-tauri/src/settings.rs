//! Einstellungen der App in `settings.json`, neben `config.json` im
//! Konfigurationsordner.
//!
//! Anders als die Datenbank überlebt die Datei das Abmelden. Die Oberfläche
//! liest und schreibt sie über die Kommandos in `commands/settings.rs`; der
//! Rust-Kern liest daraus, was er selbst braucht (Abstand der Abrufe,
//! Benachrichtigungen, Weiterlaufen bei geschlossenem Fenster, Vorschläge für
//! Regeln).
//!
//! Fehlende Felder bekommen ihre Vorgabe, unbekannte werden ignoriert, und
//! unsinnige Werte rückt `normalize` zurecht. Ist die Datei gar nicht lesbar,
//! wird sie als `settings.json.bak` beiseitegelegt und mit Vorgaben begonnen;
//! nur die Sprache bleibt, soweit sie sich noch erkennen lässt (`language::rescue`).

use std::collections::{BTreeMap, HashSet};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::language::{self, LanguageChoice};
use crate::texts;

pub const SETTINGS_FILE: &str = "settings.json";
const BACKUP_SUFFIX: &str = ".bak";

/// Abstand der Abrufe im Hintergrund: Vorgabe und erlaubter Bereich (Sekunden).
pub const DEFAULT_SYNC_INTERVAL_SECS: u32 = 60;
const MIN_SYNC_INTERVAL_SECS: u32 = 60;
const MAX_SYNC_INTERVAL_SECS: u32 = 60 * 60;

/// Bedenkzeit nach „Senden“: Vorgabe und Höchstwert (Sekunden).
const DEFAULT_SEND_DELAY_SECS: u32 = 10;
pub const MAX_SEND_DELAY_SECS: u32 = 30;

/// Erlaubte Breiten der Spalten in der klassischen Oberfläche (Pixel), gleich
/// denen in `src/app/features/classic/pane-store.ts`.
const SIDE_WIDTH: RangeInclusive<u16> = 180..=360;
const LIST_WIDTH: RangeInclusive<u16> = 280..=560;

/// Längster Name einer Farbrolle, damit die Datei nicht beliebig wächst.
const MAX_COLOR_ROLE_LEN: usize = 40;

/// Längste Erinnerung, die Outlook anbietet: vier Wochen vorher.
const MAX_REMINDER_MINUTES: u32 = 4 * 7 * 24 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub general: GeneralSettings,
    pub mail: MailSettings,
    pub calendar: CalendarSettings,
    pub colors: ColorSettings,
    pub classic: ClassicSettings,
    pub notifications: NotificationSettings,
    pub background: BackgroundSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Area {
    #[default]
    Mail,
    Calendar,
    Contacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum StartArea {
    /// Der zuletzt geöffnete Bereich.
    #[default]
    Last,
    Mail,
    Calendar,
    Contacts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Folgt dem Design des Systems.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// Oberfläche rund um die Zeitspur.
    #[default]
    Lane,
    /// Bereiche nebeneinander, Umschalten über die Leiste links.
    Classic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub start_area: StartArea,
    /// Zuletzt geöffneter Bereich, für `StartArea::Last`.
    pub last_area: Area,
    /// Gewählte Sprache; `None` in Dateien aus der Zeit vor der Sprachwahl. Was
    /// gilt, entscheidet `language.rs`. Muss vor `theme` stehen: Daran erkennt
    /// `language::rescue` eine alte Datei, auch wenn sie beschädigt ist.
    pub language: Option<LanguageChoice>,
    pub theme: Theme,
    pub layout: Layout,
    /// Dayli, das Maskottchen, zeigen; sonst stehen an ihren Stellen Symbole.
    pub show_mascot: bool,
    /// Die Einführung in „Angekommen“ ist weggeklickt.
    pub intro_seen: bool,
    /// Zuletzt gezeigtes Konto (ID beim Anbieter); mit ihm beginnt der nächste Start.
    pub last_account: Option<String>,
    /// Statt eines Kontos zeigt die Oberfläche alle zusammen.
    pub all_accounts: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_area: StartArea::default(),
            last_area: Area::default(),
            language: None,
            theme: Theme::default(),
            layout: Layout::default(),
            show_mascot: true,
            intro_seen: false,
            last_account: None,
            all_accounts: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MailSettings {
    /// Liste nach Konversationen gruppieren.
    pub threaded: bool,
    /// Eine ungelesene Mail beim Öffnen als gelesen markieren.
    pub mark_read_on_open: bool,
    /// Regeln vorschlagen, wenn jemand Mails immer wieder gleich wegräumt.
    pub suggest_rules: bool,
    /// So lange wartet eine Mail nach „Senden“, damit man sie zurückholen kann; 0 sendet sofort.
    pub send_delay_secs: u32,
    /// Signaturen in der Reihenfolge, in der sie dazukamen. Sie gehören keinem Konto.
    pub signature_list: Vec<Signature>,
    /// Welche Signatur ein Konto (ID beim Anbieter) von selbst einsetzt. Wer
    /// keine hat, steht nicht darin.
    pub signature_defaults: BTreeMap<String, SignatureDefaults>,
    /// Bis 0.5.0 die Signaturen als HTML, je Konto eine. Die Oberfläche macht
    /// daraus Einträge in `signature_list`, denn nur sie kennt die Adressen für
    /// die Namen; danach stehen dieses und die beiden folgenden nicht mehr in der Datei.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub signatures: BTreeMap<String, String>,
    /// Noch davor die Signatur des einzigen Kontos.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    /// Bis 0.5.0: Die Signatur steht auch unter Antworten und Weiterleitungen.
    #[serde(skip_serializing_if = "is_true")]
    pub signature_on_replies: bool,
    /// Konten, die der Abwesenheitsnotiz schon zugestimmt haben (IDs beim
    /// Anbieter). Nur für sie fragt die Oberfläche beim Start nach der Notiz.
    pub auto_reply_accounts: Vec<String>,
    /// Bis Version 1.0 das einzige Konto dieser Liste; nur noch gelesen.
    #[serde(skip_serializing)]
    auto_reply_account: Option<String>,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            threaded: true,
            mark_read_on_open: true,
            suggest_rules: true,
            send_delay_secs: DEFAULT_SEND_DELAY_SECS,
            signature_list: Vec::new(),
            signature_defaults: BTreeMap::new(),
            signatures: BTreeMap::new(),
            signature: String::new(),
            signature_on_replies: true,
            auto_reply_accounts: Vec::new(),
            auto_reply_account: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Signature {
    pub id: String,
    /// Frei gewählt; darf leer sein oder doppelt vorkommen.
    pub name: String,
    /// HTML aus dem Editor; leer, solange niemand etwas geschrieben hat.
    pub html: String,
}

/// IDs aus `signature_list`; `None` heißt „Keine“.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SignatureDefaults {
    pub new_mail: Option<String>,
    /// Für Antworten und Weiterleitungen.
    pub replies: Option<String>,
}

fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CalendarView {
    #[serde(rename = "timeGridDay")]
    Day,
    #[default]
    #[serde(rename = "timeGridWeek")]
    Week,
    #[serde(rename = "dayGridMonth")]
    Month,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarSettings {
    /// Zuletzt gewählte Ansicht, Namen wie in FullCalendar.
    pub view: CalendarView,
    /// Ausgeblendete Kalender (IDs beim Anbieter).
    pub hidden_calendars: Vec<String>,
    /// Erster Tag der Woche, 0 = Sonntag bis 6 = Samstag.
    pub first_day: u8,
    /// Bis zu dieser Uhrzeit (Minuten nach Mitternacht) rollen Tag und Woche beim Öffnen.
    pub day_start_minutes: u16,
    /// Erinnerung neuer Termine in Minuten vorher; `None` ohne Erinnerung.
    pub default_reminder: Option<u32>,
    /// Erinnerung neuer ganztägiger Termine.
    pub default_all_day_reminder: Option<u32>,
}

impl Default for CalendarSettings {
    fn default() -> Self {
        Self {
            view: CalendarView::default(),
            hidden_calendars: Vec::new(),
            first_day: 1,
            day_start_minutes: 7 * 60 + 30,
            default_reminder: Some(15),
            default_all_day_reminder: Some(24 * 60),
        }
    }
}

/// Eigene Farben für die Farbrollen der Oberfläche, je Design. Welche Rollen es
/// gibt, weiß nur die Oberfläche (`color-roles.ts`); unbekannte beachtet sie nicht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ColorSettings {
    /// Farbe (`#rrggbb`) je Rolle, ohne `--` davor.
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
}

/// Spalten der klassischen Oberfläche, wie der Benutzer sie eingestellt hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClassicSettings {
    /// Die Spalte mit Ordnern bzw. Kalendern ist ausgeblendet.
    pub side_hidden: bool,
    pub side_width: u16,
    /// Breite der Mail- und der Kontaktliste.
    pub list_width: u16,
}

impl Default for ClassicSettings {
    fn default() -> Self {
        Self {
            side_hidden: false,
            side_width: 216,
            list_width: 360,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotificationSettings {
    /// Neue Mails im Posteingang melden.
    pub new_mail: bool,
    /// Erinnerungen an Termine melden.
    pub reminders: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            new_mail: true,
            reminders: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackgroundSettings {
    /// Abstand der Abrufe im Hintergrund in Sekunden.
    pub sync_interval_secs: u32,
    /// Schließen versteckt das Fenster nur; Abruf, Benachrichtigungen und
    /// Erinnerungen laufen weiter. Ein zweiter Start holt das Fenster zurück.
    pub keep_running: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            sync_interval_secs: DEFAULT_SYNC_INTERVAL_SECS,
            keep_running: false,
        }
    }
}

impl MailSettings {
    fn normalize_signatures(&mut self) {
        self.signatures
            .retain(|id, html| !id.is_empty() && !html.is_empty());

        let mut known = HashSet::new();
        self.signature_list
            .retain(|s| !s.id.is_empty() && known.insert(s.id.clone()));
        self.signature_defaults.retain(|account, defaults| {
            for id in [&mut defaults.new_mail, &mut defaults.replies] {
                id.take_if(|id| !known.contains(id));
            }
            !account.is_empty() && *defaults != SignatureDefaults::default()
        });
    }
}

impl Settings {
    /// Rückt Werte außerhalb ihres Bereichs zurecht, statt sie abzulehnen.
    pub fn normalize(mut self) -> Self {
        self.mail.send_delay_secs = self.mail.send_delay_secs.min(MAX_SEND_DELAY_SECS);
        let auto_reply = &mut self.mail.auto_reply_accounts;
        auto_reply.extend(self.mail.auto_reply_account.take());
        auto_reply.retain(|id| !id.is_empty());
        auto_reply.sort();
        auto_reply.dedup();

        self.mail.normalize_signatures();
        self.general.last_account.take_if(|id| id.is_empty());

        let calendar = &mut self.calendar;
        if calendar.first_day > 6 {
            calendar.first_day = CalendarSettings::default().first_day;
        }
        if calendar.day_start_minutes >= 24 * 60 {
            calendar.day_start_minutes = CalendarSettings::default().day_start_minutes;
        }
        for minutes in [
            &mut calendar.default_reminder,
            &mut calendar.default_all_day_reminder,
        ]
        .into_iter()
        .flatten()
        {
            *minutes = (*minutes).min(MAX_REMINDER_MINUTES);
        }
        calendar.hidden_calendars.retain(|id| !id.is_empty());
        calendar.hidden_calendars.sort();
        calendar.hidden_calendars.dedup();

        for colors in [&mut self.colors.light, &mut self.colors.dark] {
            colors.retain(|role, color| is_color_role(role) && is_hex_color(color));
            for color in colors.values_mut() {
                color.make_ascii_lowercase();
            }
        }

        let classic = &mut self.classic;
        classic.side_width = clamp_to(classic.side_width, &SIDE_WIDTH);
        classic.list_width = clamp_to(classic.list_width, &LIST_WIDTH);

        self.background.sync_interval_secs = self
            .background
            .sync_interval_secs
            .clamp(MIN_SYNC_INTERVAL_SECS, MAX_SYNC_INTERVAL_SECS);
        self
    }

    pub fn sync_interval(&self) -> Duration {
        Duration::from_secs(self.background.sync_interval_secs.into())
    }
}

fn clamp_to(value: u16, range: &RangeInclusive<u16>) -> u16 {
    value.clamp(*range.start(), *range.end())
}

/// Name einer Farbrolle, etwa `accent-fg`.
fn is_color_role(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_COLOR_ROLE_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Farbe als `#rrggbb`. Nichts anderes gelangt in die Stile der Oberfläche.
fn is_hex_color(color: &str) -> bool {
    color
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Ergebnis des Lesens beim Start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    /// Die Datei gab es noch nicht; die Oberfläche übernimmt dann einmalig
    /// ihre Werte aus dem `localStorage`.
    pub fresh: bool,
    /// Warum die vorhandene Datei nicht gelesen werden konnte.
    pub problem: Option<Problem>,
}

/// Warum eine `settings.json` beim Start nicht galt. Den Text dazu gibt es erst
/// beim Anzeigen: Beim Lesen steht die Sprache noch nicht fest.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("{}", texts::common::settings_unreadable(.0))]
    Unreadable(String),
    /// Die Datei war fehlerhaft und liegt jetzt unter `kept`, falls das ging.
    #[error("{}", reset(.reason, .kept.as_deref()))]
    Reset {
        reason: String,
        kept: Option<PathBuf>,
    },
}

fn reset(reason: &str, kept: Option<&Path>) -> String {
    match kept {
        Some(path) => texts::common::settings_reset_and_kept(reason, &path.display().to_string()),
        None => texts::common::settings_reset(reason),
    }
}

/// Liest `settings.json`. Eine unlesbare Datei wird beiseitegelegt, damit das
/// nächste Speichern sie nicht stillschweigend überschreibt.
pub fn load(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded {
                settings: Settings::default(),
                fresh: true,
                problem: None,
            };
        }
        Err(e) => {
            // Mit ungültigen Zeichen lässt sie sich zumindest überfliegen. Ohne
            // Leserechte bleibt der Text leer, und es gilt die Sprache des Systems.
            let bytes = std::fs::read(path).unwrap_or_default();
            return Loaded {
                settings: defaults_after(&String::from_utf8_lossy(&bytes)),
                fresh: false,
                problem: Some(Problem::Unreadable(e.to_string())),
            };
        }
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => Loaded {
            settings: settings.normalize(),
            fresh: false,
            problem: None,
        },
        Err(e) => {
            let backup = backup_path(path);
            let kept = std::fs::rename(path, &backup).is_ok();
            Loaded {
                settings: defaults_after(&text),
                fresh: false,
                problem: Some(Problem::Reset {
                    reason: e.to_string(),
                    kept: kept.then_some(backup),
                }),
            }
        }
    }
}

/// Wie [`load`], für den Start der App: Lag eine beschädigte Datei da, entsteht
/// gleich eine neue. Sonst sähe der nächste Start wie eine neue Installation
/// aus, und die gerettete Sprache wäre weg.
pub fn load_at_start(path: &Path) -> Loaded {
    let loaded = load(path);
    if let Some(Problem::Reset { kept: Some(_), .. }) = &loaded.problem
        && let Err(e) = save(path, &loaded.settings)
    {
        eprintln!("Einstellungen nach dem Zurücksetzen nicht gespeichert: {e}");
    }
    loaded
}

/// Vorgaben statt der beschädigten Datei mit diesem Text, in deren Sprache.
fn defaults_after(damaged: &str) -> Settings {
    let mut settings = Settings::default();
    settings.general.language = language::rescue(damaged);
    settings
}

/// Schreibt die Einstellungen über eine temporäre Datei, damit ein Absturz
/// keine halbe Datei hinterlässt.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    text.push('\n');
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(BACKUP_SUFFIX);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("daylane-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_is_fresh_with_defaults() {
        let dir = temp_dir("missing");
        let loaded = load(&dir.join(SETTINGS_FILE));
        assert!(loaded.fresh);
        assert_eq!(loaded.problem, None);
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.settings.sync_interval(), Duration::from_secs(60));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn partial_file_keeps_defaults_and_ignores_unknown_fields() {
        let dir = temp_dir("partial");
        let path = dir.join(SETTINGS_FILE);
        std::fs::write(
            &path,
            r#"{"mail": {"threaded": false}, "calendar": {"view": "dayGridMonth"}, "spaeter": 1}"#,
        )
        .unwrap();
        let loaded = load(&path);
        assert!(!loaded.fresh);
        assert_eq!(loaded.problem, None);
        assert!(!loaded.settings.mail.threaded);
        assert!(loaded.settings.mail.mark_read_on_open);
        assert!(loaded.settings.mail.suggest_rules);
        assert_eq!(loaded.settings.mail.send_delay_secs, 10);
        assert_eq!(loaded.settings.mail.signature, "");
        assert!(loaded.settings.mail.signature_on_replies);
        assert_eq!(loaded.settings.calendar.view, CalendarView::Month);
        assert_eq!(loaded.settings.general.layout, Layout::Lane);
        assert_eq!(loaded.settings.general.language, None);
        assert!(loaded.settings.general.show_mascot);
        assert!(!loaded.settings.general.intro_seen);
        assert_eq!(loaded.settings.calendar.default_reminder, Some(15));
        assert_eq!(loaded.settings.classic, ClassicSettings::default());
        assert_eq!(loaded.settings.colors, ColorSettings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn signature(id: &str, html: &str) -> Signature {
        Signature {
            id: id.into(),
            name: "Arbeit".into(),
            html: html.into(),
        }
    }

    fn defaults(new_mail: Option<&str>, replies: Option<&str>) -> SignatureDefaults {
        SignatureDefaults {
            new_mail: new_mail.map(Into::into),
            replies: replies.map(Into::into),
        }
    }

    /// Bis die Oberfläche sie umzieht, müssen die alten Signaturen jedes Speichern überstehen.
    #[test]
    fn a_file_from_0_5_0_keeps_everything_until_its_signatures_have_moved() {
        let dir = temp_dir("signatures");
        let path = dir.join(SETTINGS_FILE);
        std::fs::write(
            &path,
            r##"{
  "general": {"startArea": "mail", "lastArea": "mail", "language": "en", "theme": "dark", "layout": "classic"},
  "mail": {
    "threaded": false,
    "sendDelaySecs": 20,
    "signatures": {"user-1": "<p>Alex</p>", "user-2": ""},
    "signature": "<p>Früher</p>",
    "signatureOnReplies": false,
    "autoReplyAccounts": ["user-1"]
  },
  "calendar": {"hiddenCalendars": ["cal-2"]},
  "colors": {"light": {"accent": "#102030"}, "dark": {}},
  "background": {"syncIntervalSecs": 300, "keepRunning": true}
}"##,
        )
        .unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.problem, None);
        let mut settings = loaded.settings;
        assert_eq!(settings.general.language, Some(LanguageChoice::En));
        assert_eq!(settings.general.theme, Theme::Dark);
        assert_eq!(settings.general.layout, Layout::Classic);
        assert!(!settings.mail.threaded);
        assert_eq!(settings.mail.send_delay_secs, 20);
        assert_eq!(settings.mail.auto_reply_accounts, ["user-1"]);
        assert_eq!(settings.calendar.hidden_calendars, ["cal-2"]);
        assert_eq!(settings.colors.light["accent"], "#102030");
        assert_eq!(settings.background.sync_interval_secs, 300);
        assert!(settings.background.keep_running);

        save(&path, &settings).unwrap();
        assert_eq!(load(&path).settings, settings);
        assert_eq!(
            settings.mail.signatures,
            BTreeMap::from([("user-1".to_owned(), "<p>Alex</p>".to_owned())])
        );
        assert_eq!(settings.mail.signature, "<p>Früher</p>");
        assert!(!settings.mail.signature_on_replies);

        settings.mail.signatures.clear();
        settings.mail.signature.clear();
        settings.mail.signature_on_replies = true;
        settings.mail.signature_list = vec![signature("s-1", "<p>Alex</p>")];
        save(&path, &settings).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for old in ["\"signatures\"", "\"signature\"", "\"signatureOnReplies\""] {
            assert!(!text.contains(old), "{text}");
        }
        assert_eq!(load(&path).settings, settings);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalize_tidies_signatures_and_their_defaults() {
        let mut settings = Settings::default();
        let empty = signature("s-2", "");
        settings.mail.signature_list = vec![
            signature("s-1", "<p>Alex</p>"),
            signature("", "<p>Ohne ID</p>"),
            empty.clone(),
            signature("s-1", "<p>Doppelt</p>"),
        ];
        settings.mail.signature_defaults = [
            ("user-1", defaults(Some("s-1"), Some("weg"))),
            ("user-2", defaults(Some("weg"), Some("s-2"))),
            ("user-3", defaults(Some("weg"), None)),
            ("", defaults(Some("s-1"), Some("s-1"))),
        ]
        .map(|(account, defaults)| (account.to_owned(), defaults))
        .into();
        let mail = settings.normalize().mail;
        assert_eq!(
            mail.signature_list,
            [signature("s-1", "<p>Alex</p>"), empty]
        );
        assert_eq!(
            mail.signature_defaults,
            BTreeMap::from([
                ("user-1".to_owned(), defaults(Some("s-1"), None)),
                ("user-2".to_owned(), defaults(None, Some("s-2"))),
            ])
        );
    }

    #[test]
    fn single_auto_reply_account_becomes_the_list() {
        let dir = temp_dir("auto-reply");
        let path = dir.join(SETTINGS_FILE);
        std::fs::write(&path, r#"{"mail": {"autoReplyAccount": "user-1"}}"#).unwrap();
        let settings = load(&path).settings;
        assert_eq!(settings.mail.auto_reply_accounts, ["user-1"]);

        save(&path, &settings).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("autoReplyAccount\""), "{text}");
        assert_eq!(load(&path).settings, settings);

        std::fs::write(&path, r#"{"mail": {"autoReplyAccount": null}}"#).unwrap();
        assert!(load(&path).settings.mail.auto_reply_accounts.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_file_is_set_aside() {
        let dir = temp_dir("broken");
        let path = dir.join(SETTINGS_FILE);
        std::fs::write(&path, r#"{"mail": {"threaded": "ja"}}"#).unwrap();
        let loaded = load(&path);
        assert!(!loaded.fresh);
        assert_eq!(loaded.settings, Settings::default());
        assert!(
            loaded
                .problem
                .unwrap()
                .to_string()
                .contains("settings.json.bak")
        );
        assert!(!path.exists());
        assert!(dir.join("settings.json.bak").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_problem_follows_the_language_that_only_the_file_decides() {
        let problem = Problem::Reset {
            reason: "x".into(),
            kept: Some("/a/settings.json.bak".into()),
        };
        assert_eq!(
            problem.to_string(),
            "Einstellungen waren fehlerhaft (x) und wurden zurückgesetzt; \
             die alte Datei liegt unter /a/settings.json.bak"
        );
        let _english = crate::texts::tests_support::in_english();
        assert_eq!(
            problem.to_string(),
            "The settings contained an error (x) and have been reset; \
             the old file is at /a/settings.json.bak"
        );
        assert_eq!(
            Problem::Unreadable("x".into()).to_string(),
            "Could not read the settings: x"
        );
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("sub").join(SETTINGS_FILE);
        let mut settings = Settings::default();
        settings.general.start_area = StartArea::Calendar;
        settings.general.last_area = Area::Contacts;
        settings.general.language = Some(LanguageChoice::System);
        settings.general.theme = Theme::Dark;
        settings.general.layout = Layout::Classic;
        settings.general.show_mascot = false;
        settings.general.intro_seen = true;
        settings.mail.signature_list = vec![signature("s-1", "<p>Viele Grüße<br>Alex</p>")];
        settings.mail.signature_defaults =
            [("user-1".to_owned(), defaults(Some("s-1"), None))].into();
        settings.mail.send_delay_secs = 0;
        settings.calendar.hidden_calendars = vec!["cal-2".into()];
        settings.calendar.default_reminder = None;
        settings
            .colors
            .dark
            .insert("accent-fg".into(), "#102030".into());
        settings.classic.side_hidden = true;
        settings.classic.list_width = 420;
        settings.notifications.new_mail = false;
        settings.background.sync_interval_secs = 300;
        settings.background.keep_running = true;
        save(&path, &settings).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(r#""startArea": "calendar""#), "{text}");
        assert!(text.contains(r#""language": "system""#), "{text}");
        assert!(text.contains(r#""layout": "classic""#), "{text}");
        assert!(text.contains(r#""showMascot": false"#), "{text}");
        assert!(text.contains(r#""introSeen": true"#), "{text}");
        assert!(text.contains(r#""sideHidden": true"#), "{text}");
        assert!(text.contains(r#""listWidth": 420"#), "{text}");
        assert!(text.contains(r#""syncIntervalSecs": 300"#), "{text}");
        assert!(text.contains(r#""keepRunning": true"#), "{text}");
        assert!(text.contains(r#""defaultReminder": null"#), "{text}");
        assert!(text.contains(r#""newMail": "s-1""#), "{text}");
        assert!(text.contains(r#""replies": null"#), "{text}");

        let loaded = load(&path);
        assert_eq!(loaded.settings, settings);
        assert!(!dir.join("sub").join("settings.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `language::rescue` schließt daraus, ob eine beschädigte Datei aus der Zeit
    /// vor der Sprachwahl stammt.
    #[test]
    fn language_is_always_written_right_after_the_areas() {
        let dir = temp_dir("order");
        let path = dir.join(SETTINGS_FILE);
        let settings = Settings::default();
        assert_eq!(settings.general.language, None);
        save(&path, &settings).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let keys: Vec<&str> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.split_once("\":"))
            .map(|(key, _)| key)
            .collect();
        let (before, rest) = keys.split_at(language::BEFORE_LANGUAGE.len());
        assert_eq!(before, language::BEFORE_LANGUAGE);
        assert_eq!(rest[..2], ["language", "theme"], "{text}");

        // Wo auch immer eine neue Datei abreißt: Sie gilt nie als alt, und steht die Wahl ganz da, bleibt sie.
        for choice in [LanguageChoice::En, LanguageChoice::System] {
            let mut settings = Settings::default();
            settings.general.language = Some(choice);
            let text = serde_json::to_string_pretty(&settings).unwrap();
            let named = text.find("\"theme\"").unwrap();
            for end in 0..text.len() {
                let rescued = language::rescue(&text[..end]);
                let part = &text[..end];
                assert!(rescued.is_some(), "{part}");
                assert!(end < named || rescued == Some(choice), "{part}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_follows_the_system_and_stays() {
        // Ein Ordner lässt sich so wenig lesen wie eine Datei ohne Leserechte, auch nicht als root.
        let dir = temp_dir("unreadable");
        let path = dir.join(SETTINGS_FILE);
        std::fs::create_dir(&path).unwrap();
        for _ in 0..2 {
            let loaded = load_at_start(&path);
            assert!(!loaded.fresh);
            assert!(matches!(loaded.problem, Some(Problem::Unreadable(_))));
            assert_eq!(loaded.settings.general.language, language::FALLBACK);
        }
        assert!(path.is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_characters_do_not_hide_the_language() {
        let dir = temp_dir("bytes");
        let path = dir.join(SETTINGS_FILE);
        for (text, expected) in [
            (&b"{\"general\": {\"theme\": \"\xff"[..], None),
            (
                b"{\"general\": {\"language\": \"en\", \"theme\": \"\xff\"}}",
                Some(LanguageChoice::En),
            ),
        ] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(load(&path).settings.general.language, expected);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalize_keeps_only_hex_colors() {
        let mut settings = Settings::default();
        settings.colors.light = [
            ("accent", "#0A7B5C"),
            ("bg", "red"),
            ("text", "#fff"),
            ("line", "#12345g"),
            ("muted", "#123456; --bg: url(x)"),
            ("--accent: x", "#123456"),
            ("", "#123456"),
        ]
        .map(|(role, color)| (role.to_owned(), color.to_owned()))
        .into();
        let colors = settings.normalize().colors;
        assert_eq!(
            colors.light,
            BTreeMap::from([("accent".to_owned(), "#0a7b5c".to_owned())])
        );
        assert!(colors.dark.is_empty());
    }

    #[test]
    fn normalize_clamps_values() {
        let mut settings = Settings::default();
        settings.calendar.first_day = 9;
        settings.calendar.day_start_minutes = 24 * 60;
        settings.calendar.default_reminder = Some(1_000_000);
        settings.calendar.hidden_calendars = vec!["b".into(), "".into(), "a".into(), "b".into()];
        settings.classic.side_width = 10;
        settings.classic.list_width = 9_000;
        settings.background.sync_interval_secs = 5;
        settings.mail.send_delay_secs = 600;
        let settings = settings.normalize();
        assert_eq!(settings.calendar.first_day, 1);
        assert_eq!(settings.calendar.day_start_minutes, 450);
        assert_eq!(
            settings.calendar.default_reminder,
            Some(MAX_REMINDER_MINUTES)
        );
        assert_eq!(settings.calendar.hidden_calendars, ["a", "b"]);
        assert_eq!(settings.classic.side_width, 180);
        assert_eq!(settings.classic.list_width, 560);
        assert_eq!(settings.background.sync_interval_secs, 60);
        assert_eq!(settings.mail.send_delay_secs, MAX_SEND_DELAY_SECS);

        let mut slow = Settings::default();
        slow.background.sync_interval_secs = 24 * 60 * 60;
        assert_eq!(slow.normalize().sync_interval(), Duration::from_secs(3600));
    }
}

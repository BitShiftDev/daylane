//! Schnittstelle zu den Anbietern.
//!
//! Abgleich und Kommandos kennen nur die Traits und Fehlerarten hier. Formate,
//! Codes und Abgleichstände eines Anbieters bleiben in seinem Modul, bei
//! Microsoft in [`crate::graph`], bei Google in [`crate::google`], bei IMAP in
//! [`crate::imap`].
//!
//! Jedes Konto bringt Mail mit ([`MailProvider`]). Kalender und Kontakte sind
//! eigene Traits, denn nicht jeder Anbieter hat sie; ob ein Konto sie hat, sagt
//! [`Provider`].

mod calendar;
mod contacts;
mod mail;
mod outgoing;
mod turns;

use std::future::Future;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use calendar::CalendarProvider;
pub use contacts::ContactsProvider;
pub use mail::{MailProvider, SearchHits};
pub use outgoing::{DeliveryError, OutgoingMail};
pub use turns::{Halt, Turns};

use crate::model::AutoReply;
use crate::texts;

/// Warum ein Aufruf scheiterte. Der Anbieter übersetzt seine Codes selbst; der
/// Text in den Arten ohne eigenen Wortlaut ist, was er dazu meldet.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// Der gespeicherte Abgleichstand gilt nicht mehr; der Bestand muss neu geladen werden.
    #[error("{}", texts::provider::sync_state_invalid())]
    Reset,
    /// Zu viele Anfragen; frühestens nach `retry_after` erneut versuchen.
    #[error("{}", texts::provider::throttled(*retry_after))]
    Throttled { retry_after: Duration },
    /// Vorerst nimmt der Anbieter keine weiteren Mails zum Senden an, frühestens nach
    /// `retry_after` wieder. Alles andere geht.
    #[error("{}", texts::provider::send_limit(*retry_after))]
    SendLimit { retry_after: Duration },
    /// Der Anbieter erkennt die Anmeldung auch mit frischen Zugangsdaten nicht an.
    #[error("{0}")]
    Unauthorized(String),
    /// Dafür fehlt dem Konto die Berechtigung.
    #[error("{0}")]
    Forbidden(String),
    /// Das gibt es beim Anbieter nicht (mehr).
    #[error("{0}")]
    NotFound(String),
    /// Verträgt sich nicht mit dem, was schon da ist, etwa ein vergebener Name.
    #[error("{0}")]
    Conflict(String),
    /// Aus einem anderen Grund abgelehnt; dasselbe noch einmal zu schicken hilft nicht.
    #[error("{0}")]
    Rejected(String),
    /// Abgelehnt, ohne zu sagen, ob auf Dauer. Einige Versuche später steht es fest.
    #[error("{0}")]
    Declined(String),
    /// Der Anbieter scheiterte an dieser einen Anfrage; andere können gelingen,
    /// und sie selbst vielleicht später.
    #[error("{0}")]
    Broken(String),
    /// Der Anbieter ist gerade für alles nicht zu erreichen.
    #[error("{0}")]
    Unavailable(String),
    /// Das bietet der Anbieter diesem Konto nicht an.
    #[error("{}", texts::provider::unsupported())]
    Unsupported,
    /// Das geteilte Postfach lässt sich nicht (mehr) öffnen, oder es gibt es nicht.
    #[error("{}", texts::mailboxes::no_access())]
    NoAccess,
    /// Unter dem Absender der Mail darf das Konto nicht senden.
    #[error("{}", texts::mailboxes::send_as_denied())]
    SendAsDenied,
    #[error("{}", texts::auth::invalid_response(.0))]
    InvalidResponse(String),
    /// Kein gültiges Token; meist ist eine neue Anmeldung nötig.
    #[error(transparent)]
    Auth(#[from] crate::auth::AuthError),
    #[error("{}", texts::auth::network(.0))]
    Network(String),
}

/// Die Anbieter, die Daylane kennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Microsoft,
    Google,
    /// Ein Mailserver mit IMAP, egal von wem.
    Imap,
}

impl ProviderKind {
    /// Name in der Datenbank (`account.provider`); die Oberfläche bekommt denselben.
    pub fn name(self) -> &'static str {
        match self {
            Self::Microsoft => "microsoft",
            Self::Google => "google",
            Self::Imap => "imap",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Microsoft, Self::Google, Self::Imap]
            .into_iter()
            .find(|k| k.name() == name)
    }
}

/// Was ein Konto außer Mail kann; die Oberfläche blendet danach ein und aus.
/// Ohne Angaben ist es nur Mail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub calendar: bool,
    pub contacts: bool,
    /// Mails lassen sich Kategorien geben.
    pub categories: bool,
    /// Über dieses Konto lassen sich geteilte Postfächer hinzufügen.
    pub shared_mailboxes: bool,
    /// Der Anbieter verschickt eine Abwesenheitsnotiz.
    pub auto_reply: bool,
    /// Mails lassen sich ändern (gelesen, markiert, Platz); sonst zeigt Daylane sie nur.
    pub changes_mail: bool,
    /// Ordner lassen sich anlegen, umbenennen und löschen.
    pub changes_folders: bool,
    /// Daylane kann Regeln anwenden und vorschlagen.
    pub rules: bool,
    /// Mails und Entwürfe gehen aus diesem Konto hinaus.
    pub sends: bool,
    /// Mails lassen sich endgültig löschen; sonst leert nur der Anbieter den Papierkorb.
    pub deletes_forever: bool,
    /// Mails tragen eigene Labels, die in keinem Ordner stehen.
    pub labels: bool,
}

impl Capabilities {
    /// Alles, was ein Postfach können kann, und sonst nichts.
    pub fn whole_mailbox() -> Self {
        Self {
            changes_mail: true,
            changes_folders: true,
            rules: true,
            sends: true,
            deletes_forever: true,
            ..Self::default()
        }
    }
}

/// Alles, was ein Konto beim Anbieter hat: immer Mail, dazu vielleicht Kalender
/// und Kontakte.
pub trait Provider: MailProvider {
    type Calendar: CalendarProvider;
    type Contacts: ContactsProvider;

    /// `None`, wenn das Konto keinen Kalender hat.
    fn calendar(&self) -> Option<&Self::Calendar>;

    /// `None`, wenn das Konto keine Kontakte hat.
    fn contacts(&self) -> Option<&Self::Contacts>;
}

/// Abwesenheitsnotiz, die der Anbieter selbst verschickt.
pub trait AutoReplyProvider: Sync {
    /// Die Notiz, wie sie gerade beim Anbieter steht.
    fn auto_reply(&self) -> impl Future<Output = Result<AutoReply, ProviderError>> + Send;

    /// Stellt die Notiz ein und gibt zurück, was danach gilt.
    fn set_auto_reply(
        &self,
        reply: &AutoReply,
    ) -> impl Future<Output = Result<AutoReply, ProviderError>> + Send;
}

/// Dateien unter dieser Größe gehen in einem Aufruf an den Anbieter, größere
/// in Teilen. Graph nennt 3 MB als Grenze.
pub const SMALL_ATTACHMENT_LIMIT: u64 = 3_000_000;

/// Größte Datei, die Graph als Anhang annimmt.
pub const MAX_ATTACHMENT_SIZE: u64 = 150 * 1024 * 1024;

/// Größe der Teile beim Upload; Graph verlangt ein Vielfaches von 320 KiB.
pub const UPLOAD_CHUNK_SIZE: u64 = 12 * 320 * 1024;

#[cfg(test)]
mod tests {
    use super::ProviderKind;

    #[test]
    fn database_and_interface_use_the_same_names() {
        for kind in [
            ProviderKind::Microsoft,
            ProviderKind::Google,
            ProviderKind::Imap,
        ] {
            assert_eq!(ProviderKind::from_name(kind.name()), Some(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.name());
        }
    }
}

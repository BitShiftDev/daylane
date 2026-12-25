//! Was ein geteiltes Postfach ausmacht. Es läuft über die Anmeldung eines
//! Geschäftskontos und hat nur Mail. Andere sehen jede Änderung darin, deshalb
//! ändert Daylane dort nichts, solange es niemand einschaltet.

use std::sync::RwLock as StdRwLock;
use std::time::Duration;

use super::AccountState;
use crate::db::MailboxOptions;

/// Mindestens so lange wartet der Abruf eines Postfachs, auf das der Zugriff
/// fehlt. Den vergibt jemand von Hand; öfter zu fragen bringt nichts.
pub(crate) const NO_ACCESS_WAIT: Duration = Duration::from_secs(15 * 60);

/// Was einen `AccountState` zum geteilten Postfach macht.
pub(crate) struct SharedMailbox {
    /// Konto, über das es läuft.
    pub(crate) owner_id: String,
    pub(crate) address: String,
    pub(crate) options: StdRwLock<MailboxOptions>,
}

impl SharedMailbox {
    pub(crate) fn new(owner_id: String, address: String, options: MailboxOptions) -> Self {
        Self {
            owner_id,
            address,
            options: StdRwLock::new(options),
        }
    }

    pub(crate) fn options(&self) -> MailboxOptions {
        *self.options.read().expect("Sperre nicht vergiftet")
    }
}

impl AccountState {
    /// Ob Daylane neue Mails meldet; im eigenen Postfach entscheiden darüber
    /// nur die Einstellungen.
    pub(crate) fn notifies(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().notify)
    }

    /// Ob Daylane Regeln anwendet und vorschlägt.
    pub(crate) fn applies_rules(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().rules)
    }

    /// Ob es unter „Alle Konten“ steht; ein Konto selbst immer.
    pub(crate) fn joins(&self) -> bool {
        self.mailbox.as_ref().is_none_or(|m| m.options().joint)
    }

    /// Geteilte Postfächer gibt es nur in Organisationen. Private
    /// Microsoft-Konten erkennt man an ihrer ID aus 16 Hexadezimalziffern.
    pub(crate) fn can_share(&self) -> bool {
        let id = self.id();
        let private = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
        self.mailbox.is_none() && !private
    }
}

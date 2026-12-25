//! Ein Microsoft-Konto: seine Anmeldung und der Zugang zu Graph damit.

use std::sync::{Arc, RwLock};

use super::http::GraphClient;
use crate::auth::{Extra, KeyringStore, Registration, Session, SessionTokens};
use crate::provider::{AutoReplyProvider, Capabilities};

/// Zugang zu Graph für ein angemeldetes Konto.
pub type MicrosoftClient = GraphClient<SessionTokens<KeyringStore>>;

/// Die Anmeldung eines Kontos. Kopien teilen sie sich: Meldet sich das Konto
/// neu an, gilt das auch für seine geteilten Postfächer.
#[derive(Clone)]
pub struct MicrosoftSession(Arc<RwLock<Arc<Session<KeyringStore>>>>);

impl MicrosoftSession {
    pub fn new(session: Session<KeyringStore>) -> Self {
        Self(Arc::new(RwLock::new(Arc::new(session))))
    }

    /// Die geltende Sitzung.
    pub fn current(&self) -> Arc<Session<KeyringStore>> {
        self.0.read().expect("Sperre nicht vergiftet").clone()
    }

    /// Übernimmt die Sitzung einer neuen Anmeldung desselben Kontos.
    pub fn renew(&self, session: Session<KeyringStore>) {
        *self.0.write().expect("Sperre nicht vergiftet") = Arc::new(session);
    }

    /// App-Registrierung, zu der das Token des Kontos gehört.
    pub fn registration(&self) -> Registration {
        self.current().config().registration()
    }

    /// Ob Adressvorschläge auch von `/me/people` kommen sollen.
    pub fn suggests_people(&self) -> bool {
        self.current().config().people
    }

    /// Was das Konto kann. Geteilte Postfächer gibt es nur in Organisationen.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities {
            calendar: true,
            contacts: true,
            categories: true,
            shared_mailboxes: !is_private(self.current().account_id()),
            auto_reply: true,
        }
    }

    /// Zugang zum eigenen Postfach, zu Kalender und Kontakten.
    pub fn client(&self) -> MicrosoftClient {
        self.client_with(None)
    }

    /// Zugang zum geteilten Postfach `address`; ohne Zustimmung scheitert
    /// jeder Aufruf.
    pub fn shared_mailbox(&self, address: &str) -> MicrosoftClient {
        self.client_with(Some(Extra::SharedMailboxes))
            .for_mailbox(address)
    }

    /// Zugang zur Abwesenheitsnotiz; ohne Zustimmung scheitert jeder Aufruf.
    pub fn auto_replies(&self) -> impl AutoReplyProvider + use<> {
        self.client_with(Some(Extra::MailboxSettings))
    }

    fn client_with(&self, extra: Option<Extra>) -> MicrosoftClient {
        let session = self.current();
        GraphClient::new(
            session.http().clone(),
            session.config().graph_base.clone(),
            SessionTokens { session, extra },
        )
    }
}

/// Private Microsoft-Konten erkennt man an ihrer ID aus 16 Hexadezimalziffern.
fn is_private(account_id: &str) -> bool {
    account_id.len() == 16 && account_id.bytes().all(|b| b.is_ascii_hexdigit())
}

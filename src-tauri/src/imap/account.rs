//! Die Anmeldung eines Kontos über IMAP.

use std::sync::{Arc, RwLock};

use super::{Access, ImapMailbox};
use crate::auth::{AuthError, blocking};
use crate::db::Db;
use crate::model::MailServer;

/// Kopien teilen sich die Anmeldung und die Verbindung.
#[derive(Clone)]
pub struct ImapSession(Arc<RwLock<ImapMailbox>>);

impl ImapSession {
    /// Verbunden wird erst beim ersten Abruf.
    pub fn new(db: Db, access: Access) -> Self {
        Self(Arc::new(RwLock::new(ImapMailbox::new(db, access))))
    }

    /// Zugang zum Postfach.
    pub fn client(&self) -> ImapMailbox {
        self.0.read().expect("Sperre nicht vergiftet").clone()
    }

    pub fn access(&self) -> Access {
        self.client().access().clone()
    }

    pub fn server(&self) -> MailServer {
        let access = self.access();
        MailServer {
            host: access.server.host().to_owned(),
            port: access.server.port(),
            user: access.user,
        }
    }

    /// Meldet sich ab jetzt neu an, mit `access` und dem Passwort, das nun im
    /// Schlüsselbund steht. Was noch läuft, endet auf der alten Verbindung.
    pub fn reconnect(&self, access: Access) {
        let mut mailbox = self.0.write().expect("Sperre nicht vergiftet");
        *mailbox = mailbox.with_access(access);
    }

    /// Entfernt das Passwort aus dem Schlüsselbund.
    pub async fn forget(&self) -> Result<(), AuthError> {
        let access = self.access();
        blocking(move || access.secrets.delete(&access.account_id)).await
    }
}

//! Fehler, wie sie die Oberfläche bekommt: eine Art, nach der sie sich
//! richtet, und ein Satz zum Anzeigen.

use serde::Serialize;

use crate::auth::AuthError;
use crate::provider::ProviderError;
use crate::sync::SyncError;
use crate::texts;

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    NotConfigured,
    SignedOut,
    ReauthRequired,
    /// Für diese Funktion fehlt noch eine Zustimmung bei Microsoft.
    ConsentRequired,
    /// Dieser Zugriff braucht einmal die Zustimmung der IT.
    AdminConsentRequired,
    /// Im Browser war ein anderes Konto angemeldet als das gemeinte.
    OtherAccount,
    Cancelled,
    Denied,
    Network,
    /// Der Anbieter ist zu erreichen, antwortet aber gerade nur mit einem Serverfehler.
    Unavailable,
    /// Auf das geteilte Postfach hat das Konto keinen Zugriff (mehr).
    NoAccess,
    /// Die Mail oder der Ordner existiert nicht mehr.
    NotFound,
    /// Die Eingabe ist unvollständig oder ungültig, etwa eine Mail ohne Empfänger.
    Invalid,
    Other,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub(crate) kind: ErrorKind,
    pub(crate) message: String,
}

impl CommandError {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl From<AuthError> for CommandError {
    fn from(e: AuthError) -> Self {
        let kind = match &e {
            AuthError::Config(_) => ErrorKind::NotConfigured,
            AuthError::ReauthRequired => ErrorKind::ReauthRequired,
            AuthError::ConsentRequired => ErrorKind::ConsentRequired,
            AuthError::AdminConsentRequired(_) => ErrorKind::AdminConsentRequired,
            AuthError::OtherAccount { .. } => ErrorKind::OtherAccount,
            AuthError::Denied { .. }
            | AuthError::GoogleDenied
            | AuthError::GoogleBlockedByAdmin
            | AuthError::GmailNotAllowed => ErrorKind::Denied,
            AuthError::Network(_) | AuthError::TimedOut(_) => ErrorKind::Network,
            _ => ErrorKind::Other,
        };
        Self::new(kind, e.to_string())
    }
}

impl From<ProviderError> for CommandError {
    fn from(e: ProviderError) -> Self {
        match e {
            ProviderError::Auth(auth) => auth.into(),
            ProviderError::Network(_) | ProviderError::Throttled { .. } => {
                Self::new(ErrorKind::Network, e.to_string())
            }
            ProviderError::Unavailable(_) => Self::new(ErrorKind::Unavailable, e.to_string()),
            ProviderError::NoAccess => Self::new(ErrorKind::NoAccess, e.to_string()),
            other => Self::new(ErrorKind::Other, other.to_string()),
        }
    }
}

impl From<SyncError> for CommandError {
    fn from(e: SyncError) -> Self {
        match e {
            SyncError::Provider(p) => p.into(),
            SyncError::Db(db) => db.into(),
        }
    }
}

impl From<sqlx::Error> for CommandError {
    fn from(e: sqlx::Error) -> Self {
        Self::new(ErrorKind::Other, texts::common::database(&e.to_string()))
    }
}

pub(crate) type CommandResult<T> = Result<T, CommandError>;

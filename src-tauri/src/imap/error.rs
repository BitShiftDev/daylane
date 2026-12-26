//! Warum ein Gespräch mit einem IMAP-Server scheiterte.

use crate::auth::AuthError;
use crate::provider::ProviderError;
use crate::texts;

#[derive(Debug, thiserror::Error)]
pub enum ImapError {
    /// Es kam keine Verbindung zustande.
    #[error("{}", texts::imap::unreachable(.0))]
    Unreachable(String),
    /// Das Zertifikat gilt nicht, etwa weil es abgelaufen oder für einen
    /// anderen Namen ausgestellt ist.
    #[error("{}", texts::imap::invalid_certificate(.0))]
    Certificate(String),
    /// Server und Daylane finden keine gemeinsame Verschlüsselung.
    #[error("{}", texts::imap::no_encryption(.0))]
    Encryption(String),
    /// Adresse oder Passwort stimmen nicht.
    #[error("{}", texts::imap::sign_in_refused(.0))]
    Credentials(String),
    /// Das Passwort fehlt im Schlüsselbund, oder der ist nicht erreichbar.
    #[error(transparent)]
    Secret(#[from] AuthError),
    /// Der Server bietet keine Anmeldung mit Passwort an.
    #[error("{}", texts::imap::no_password_sign_in())]
    NoPasswordSignIn,
    /// Der Server führt den Befehl nicht aus (`NO`). `code` ist der Grund nach
    /// RFC 5530 in Großbuchstaben, etwa `NONEXISTENT`, sonst leer.
    #[error("{}", texts::imap::refused(.text))]
    Refused { code: String, text: String },
    /// Der Server versteht den Befehl nicht (`BAD`).
    #[error("{}", texts::imap::not_understood(.0))]
    NotUnderstood(String),
    /// Die Verbindung ist weg und muss neu aufgebaut werden.
    #[error("{}", texts::imap::closed(.0))]
    Closed(String),
    /// Der Server hält sich nicht an das Protokoll.
    #[error("{}", texts::auth::invalid_response(.0))]
    Unexpected(String),
}

impl ImapError {
    /// Ob der Server an einer einzelnen Mail gescheitert sein kann und nicht gerade an allem.
    pub(super) fn is_about_a_mail(&self) -> bool {
        match self {
            Self::Refused { code, .. } => {
                !matches!(code.as_str(), "UNAVAILABLE" | "INUSE" | "LIMIT")
            }
            Self::NotUnderstood(_) => true,
            _ => false,
        }
    }
}

impl From<ImapError> for ProviderError {
    fn from(e: ImapError) -> Self {
        let text = e.to_string();
        match e {
            ImapError::Unreachable(_) | ImapError::Closed(_) => Self::Network(text),
            ImapError::Certificate(_) | ImapError::Encryption(_) => Self::Unavailable(text),
            // Wie ein abgelaufenes Token: Erst wenn jemand das Passwort erneuert, geht es
            // weiter; eigene Änderungen warten so lange.
            ImapError::Credentials(_) => Self::Auth(AuthError::ReauthRequired),
            ImapError::Secret(e) => Self::Auth(e),
            ImapError::NoPasswordSignIn => Self::Rejected(text),
            ImapError::Refused { code, .. } => match code.as_str() {
                "NONEXISTENT" | "TRYCREATE" => Self::NotFound(text),
                "ALREADYEXISTS" => Self::Conflict(text),
                "NOPERM" => Self::Forbidden(text),
                "AUTHENTICATIONFAILED" | "AUTHORIZATIONFAILED" | "EXPIRED" => {
                    Self::Auth(AuthError::ReauthRequired)
                }
                "UNAVAILABLE" | "INUSE" | "SERVERBUG" => Self::Unavailable(text),
                "CANNOT" | "OVERQUOTA" | "TOOBIG" | "BADCHARSET" | "CLIENTBUG" => {
                    Self::Rejected(text)
                }
                // Viele Server nennen keinen Grund, auch wenn sie nur gerade nicht können.
                _ => Self::Declined(text),
            },
            ImapError::NotUnderstood(_) => Self::Broken(text),
            ImapError::Unexpected(reason) => Self::InvalidResponse(reason),
        }
    }
}

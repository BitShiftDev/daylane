//! Warum ein Server eine Mail nicht annahm.

use crate::imap::ImapError;
use crate::provider::ProviderError;
use crate::texts;

#[derive(Debug, thiserror::Error)]
pub enum SmtpError {
    /// Es kam keine verschlüsselte Verbindung zustande.
    #[error(transparent)]
    Connection(#[from] ImapError),
    /// Der Server verschlüsselt nicht.
    #[error("{}", texts::smtp::no_starttls())]
    NoStartTls,
    /// Benutzername oder Passwort stimmen nicht.
    #[error("{}", texts::smtp::sign_in_refused(.0))]
    Credentials(String),
    /// Der Server bietet keine Anmeldung mit Passwort an.
    #[error("{}", texts::imap::no_password_sign_in())]
    NoPasswordSignIn,
    /// Der Server lehnt ab, mit `code` nach RFC 5321: ab 500 endgültig, darunter nur gerade.
    #[error("{}", texts::imap::refused(.text))]
    Refused { code: u16, text: String },
    /// Der Server lehnt einen Empfänger ab; `code` wie bei `Refused`.
    #[error("{}", texts::smtp::recipient_refused(.address, .text))]
    Recipient {
        address: String,
        code: u16,
        text: String,
    },
    /// Die Mail ist dem Server zu groß. `limit` in Bytes, wenn er seine Grenze nennt.
    #[error("{}", texts::smtp::too_large(*.size, *.limit))]
    TooLarge { size: u64, limit: Option<u64> },
    /// Die Verbindung ist weg.
    #[error("{}", texts::imap::closed(.0))]
    Closed(String),
    /// Der Server hält sich nicht an das Protokoll.
    #[error("{}", texts::auth::invalid_response(.0))]
    Unexpected(String),
}

impl SmtpError {
    /// Ob der Server ausdrücklich abgelehnt hat. Bei allem anderen kann er eine Mail, die
    /// schon ganz bei ihm war, angenommen haben.
    pub fn is_refusal(&self) -> bool {
        matches!(
            self,
            Self::Refused { .. } | Self::Recipient { .. } | Self::TooLarge { .. }
        )
    }
}

/// Server, die gleich zumachen, sagen das mit diesem Code.
const CLOSING: u16 = 421;

impl From<SmtpError> for ProviderError {
    fn from(e: SmtpError) -> Self {
        let text = e.to_string();
        match e {
            SmtpError::Connection(e) => e.into(),
            // Vielleicht steht gerade nur ein fremdes Netz dazwischen.
            SmtpError::NoStartTls => Self::Unavailable(text),
            // Kein `ReauthRequired`: Lesen kann das Konto vielleicht weiter, und dann fragte
            // niemand nach einem neuen Passwort. So steht der Grund an der Mail.
            SmtpError::Credentials(_) => Self::Unauthorized(text),
            SmtpError::NoPasswordSignIn | SmtpError::TooLarge { .. } => Self::Rejected(text),
            SmtpError::Refused { code: CLOSING, .. } => Self::Unavailable(text),
            SmtpError::Refused { code, .. } | SmtpError::Recipient { code, .. } => {
                if code >= 500 {
                    Self::Rejected(text)
                } else {
                    Self::Broken(text)
                }
            }
            SmtpError::Closed(_) => Self::Network(text),
            SmtpError::Unexpected(reason) => Self::InvalidResponse(reason),
        }
    }
}

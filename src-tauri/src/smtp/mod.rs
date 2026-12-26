//! Senden über den Mailserver eines IMAP-Kontos (SMTP, RFC 5321), nur verschlüsselt.
//!
//! - [`sign_in`] baut die Verbindung auf und meldet an. Verschlüsselt wird ab dem ersten
//!   Byte oder über STARTTLS. Bietet ein Server das nicht an, endet das Gespräch, bevor
//!   er das Passwort oder eine Adresse erfährt.
//! - [`Connection`] schickt eine Mail in drei Schritten. So weiß der Aufrufer genau, ab
//!   wann sie hinausgegangen sein kann: Vor [`Connection::finish`] darf der Server sie
//!   nicht annehmen, danach nur mit seiner Antwort.
//!
//! Eine fertige Bibliothek wie `lettre` verrät weder die Größengrenze des Servers noch, in
//! welchem Schritt eine Verbindung abbrach.

mod connection;
mod error;
#[cfg(test)]
pub(crate) mod test_server;
#[cfg(test)]
mod tests;

pub use connection::{Connection, sign_in};
pub use error::SmtpError;

use crate::imap::Server;
use crate::model::Encryption;

/// Wo und unter welchem Namen ein Konto sendet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub server: Server,
    pub encryption: Encryption,
    pub user: String,
}

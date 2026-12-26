//! Verbindung zu Mailservern über IMAP (RFC 3501), nur verschlüsselt.
//!
//! - [`Connector`] baut die Verbindung auf und meldet an: TLS ab dem ersten
//!   Byte, Zertifikate prüft das System. Ohne gültiges Zertifikat gibt es keine
//!   Verbindung, auch nicht auf Nachfrage.
//! - [`Connection`] schickt einen [`Command`] und wartet auf dessen Ende.
//! - `wire` zerlegt den Datenstrom in Antworten. Deren Inhalt liest
//!   `imap-proto`; was es nicht versteht, landet in [`Reply::unreadable`], und
//!   die Verbindung bleibt benutzbar.
//! - [`ImapMailbox`] macht daraus ein Postfach. Nur auf eigenen Wunsch ändert es etwas
//!   auf dem Server, und endgültig löscht es nur Mails, die es einzeln nennt.
//! - [`ImapMailbox::compose`] erzeugt eine eigene Mail, fertig zum Senden. Hinaus geht sie
//!   über [`crate::smtp`], ihre Kopie legt `sending` in „Gesendet“.

mod account;
mod changes;
#[cfg(test)]
mod changes_tests;
mod compose;
#[cfg(test)]
mod compose_tests;
mod connection;
#[cfg(test)]
mod connection_tests;
mod content;
mod drafts;
#[cfg(test)]
mod drafts_tests;
mod error;
mod fetch;
mod filing;
mod folder_changes;
mod folders;
mod header;
mod line;
mod mailbox;
#[cfg(test)]
mod mailbox_tests;
mod messages;
mod search;
mod sending;
#[cfg(test)]
mod sending_tests;
mod source;
#[cfg(test)]
mod speed_tests;
mod structure;
#[cfg(test)]
mod test_proxy;
#[cfg(test)]
pub(crate) mod test_server;
mod utf7;
mod wire;
#[cfg(test)]
mod wire_tests;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

pub use account::ImapSession;
pub use compose::ReadyMail;
pub(crate) use connection::connect;
pub use connection::{Capabilities, Connection, Connector, Server, SignIn};
pub use error::ImapError;
/// Was in den Antworten steht.
pub use imap_proto as proto;
pub use line::Access;
pub use mailbox::ImapMailbox;
pub use wire::{Command, Reply, Unreadable};

/// Eine neue ID für einen Ordner oder eine Mail; der Server vergibt keine, die bleibt.
fn new_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("Zufall vom System");
    URL_SAFE_NO_PAD.encode(bytes)
}

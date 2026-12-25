//! Verbindung zu Mailservern über IMAP (RFC 3501), nur verschlüsselt.
//!
//! - [`Connector`] baut die Verbindung auf und meldet an: TLS ab dem ersten
//!   Byte, Zertifikate prüft das System. Ohne gültiges Zertifikat gibt es keine
//!   Verbindung, auch nicht auf Nachfrage.
//! - [`Connection`] schickt einen [`Command`] und wartet auf dessen Ende.
//! - `wire` zerlegt den Datenstrom in Antworten. Deren Inhalt liest
//!   `imap-proto`; was es nicht versteht, landet in [`Reply::unreadable`], und
//!   die Verbindung bleibt benutzbar.
//!
//! Befehle, die etwas ändern, gibt es hier nicht: Welche Daylane schickt,
//! entscheidet der Aufrufer.

mod connection;
#[cfg(test)]
mod connection_tests;
mod error;
#[cfg(test)]
mod test_server;
mod wire;
#[cfg(test)]
mod wire_tests;

pub use connection::{Capabilities, Connection, Connector, Server, SignIn};
pub use error::ImapError;
/// Was in den Antworten steht.
pub use imap_proto as proto;
pub use wire::{Command, Reply, Unreadable};

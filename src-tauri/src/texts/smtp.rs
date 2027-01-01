//! Fehler beim Senden über einen Mailserver. Was für jeden Mailserver gilt, etwa dass er
//! nicht zu erreichen ist, steht in `imap.rs`.

use super::language;
use crate::language::Language::{De, En};

/// Ein Fehler, der beim Hinzufügen eines Kontos am Server zum Senden liegt.
pub fn outgoing_server(reason: &str) -> String {
    match language() {
        De => format!("Server zum Senden: {reason}"),
        En => format!("Outgoing server: {reason}"),
    }
}

/// Zum Konto ist kein Server zum Senden gespeichert.
pub fn no_server() -> &'static str {
    match language() {
        De => {
            "Für dieses Konto fehlt der Server zum Senden. Füge es unter Einstellungen → Konten \
             noch einmal hinzu, dann kommt er dazu; deine Mails bleiben."
        }
        En => {
            "This account has no outgoing server yet. Add it again under Settings → Accounts to \
             set one; your messages will stay."
        }
    }
}

pub fn no_starttls() -> &'static str {
    match language() {
        De => {
            "Der Mailserver bietet hier keine Verschlüsselung an, und ohne sie sendet Daylane \
             nicht"
        }
        En => "The mail server doesn’t offer encryption here, and Daylane doesn’t send without it",
    }
}

/// `reason` kommt vom Server.
pub fn sign_in_refused(reason: &str) -> String {
    match language() {
        De => format!("Der Mailserver lehnt Benutzername oder Passwort zum Senden ab: {reason}"),
        En => format!("The mail server rejects the user name or password for sending: {reason}"),
    }
}

/// `reason` kommt vom Server.
pub fn recipient_refused(address: &str, reason: &str) -> String {
    match language() {
        De => format!("Der Mailserver nimmt den Empfänger {address} nicht an: {reason}"),
        En => format!("The mail server doesn’t accept the recipient {address}: {reason}"),
    }
}

/// `size` und `limit` in Bytes; `limit` fehlt, wenn der Server seine Grenze nicht nennt.
pub fn too_large(size: u64, limit: Option<u64>) -> String {
    let size = quantity(size, u64::div_ceil);
    let limit = limit.map(|limit| quantity(limit, |bytes, unit| bytes / unit));
    match (language(), limit) {
        (De, Some(limit)) => format!(
            "Die Mail ist mit {size} zu groß, der Mailserver nimmt höchstens {limit} an. \
             Anhänge wachsen beim Senden um gut ein Drittel."
        ),
        (De, None) => format!(
            "Die Mail ist dem Mailserver mit {size} zu groß. Anhänge wachsen beim Senden um gut \
             ein Drittel."
        ),
        (En, Some(limit)) => format!(
            "At {size}, the message is too large. The mail server accepts {limit} at most. \
             Attachments grow by about a third when sent."
        ),
        (En, None) => format!(
            "At {size}, the message is too large for the mail server. Attachments grow by about \
             a third when sent."
        ),
    }
}

/// Ganze MB, bei kleinen Mengen KB. Die Mail rundet auf und die Grenze ab, damit nie zweimal
/// dieselbe Zahl dasteht.
pub(super) fn quantity(bytes: u64, divide: fn(u64, u64) -> u64) -> String {
    const MB: u64 = 1024 * 1024;
    match bytes {
        MB.. => format!("{} MB", divide(bytes, MB)),
        _ => format!("{} KB", divide(bytes, 1024)),
    }
}

pub fn not_smtp() -> &'static str {
    match language() {
        De => "Die Antwort folgt nicht dem Protokoll zum Senden (SMTP)",
        En => "the reply doesn’t follow the protocol for sending (SMTP)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mail_just_over_the_limit_does_not_look_like_it_fits() {
        let limit = 25 * 1024 * 1024;
        let text = too_large(limit + 1, Some(limit));
        assert!(text.contains("26 MB") && text.contains("25 MB"), "{text}");
        assert!(too_large(1025, None).contains("2 KB"));
    }
}

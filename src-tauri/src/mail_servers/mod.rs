//! Findet zu einer Mailadresse den Server, auf dem das Postfach liegt, und den zum Senden.
//!
//! Zuerst zählt die eingebaute Liste verbreiteter Anbieter (`known`), dann, was
//! der Anbieter unter seiner eigenen Domain veröffentlicht (`autoconfig`). Eine
//! zentrale Datenbank fragt Daylane nicht: Sie erführe die Domain jedes Kontos.
//! Findet sich nichts, trägt jemand den Server von Hand ein.

mod autoconfig;
mod known;

use serde::Serialize;

use crate::model::{MailServer, OutgoingServer};

/// Was bei einem Anbieter vor der ersten Anmeldung zu tun ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HintKind {
    /// Der Zugriff über IMAP ist ab Werk aus.
    EnableImap,
    /// Statt des normalen Passworts braucht es eines nur für Daylane.
    AppPassword,
    /// Für Mailprogramme gilt ein eigenes Passwort.
    MailPassword,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hint {
    pub kind: HintKind,
    /// Name des Anbieters.
    pub provider: &'static str,
    /// Seite des Anbieters, die erklärt, wie es geht.
    pub url: &'static str,
}

/// Was über den Server zu einer Adresse bekannt ist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Lookup {
    /// `None`: Der Server muss von Hand eingetragen werden.
    pub server: Option<MailServer>,
    /// Server zum Senden; wie bei `server`.
    pub outgoing: Option<OutgoingServer>,
    pub hint: Option<Hint>,
    /// Das Postfach liegt bei Microsoft und meldet sich dort im Browser an.
    pub microsoft: bool,
}

/// Teile einer Mailadresse, die in Benutzernamen vorkommen.
#[derive(Debug, Clone, Copy)]
struct Address<'a> {
    whole: &'a str,
    local: &'a str,
    domain: &'a str,
}

/// Sucht die Server zu `address`. Nur bei unbekannten Anbietern geht dafür etwas
/// ins Netz, und zwar nur an die Domain der Adresse.
pub async fn find(address: &str) -> Lookup {
    let Some((local, domain)) = address.rsplit_once('@') else {
        return Lookup::default();
    };
    // Umlaute umgeschrieben und alles klein, wie im DNS.
    let Ok(url::Host::Domain(domain)) = url::Host::parse(domain) else {
        return Lookup::default();
    };
    let address = Address {
        whole: address,
        local,
        domain: &domain,
    };
    if let Some(lookup) = known::find(address) {
        return lookup;
    }
    autoconfig::find(address).await.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_is_no_domain_is_never_asked() {
        for address in ["anna", "anna@192.0.2.1", "anna@[2001:db8::1]", "anna@a b"] {
            assert_eq!(find(address).await, Lookup::default(), "{address}");
        }
    }
}

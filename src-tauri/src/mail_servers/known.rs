//! Verbreitete Anbieter, damit bei ihnen niemand einen Server eintragen muss.
//!
//! Server und Namen stehen so in den Hilfeseiten der Anbieter und in der
//! Datenbank von Thunderbird (Stand Dezember 2026).

use super::{Address, Hint, HintKind, Lookup};
use crate::model::{Encryption, MailServer, OutgoingServer};

/// Womit sich jemand beim Server anmeldet.
#[derive(Clone, Copy)]
enum User {
    /// Mit der ganzen Adresse.
    Address,
    /// Mit dem Teil vor dem `@`.
    LocalPart,
}

struct Provider {
    name: &'static str,
    domains: &'static [&'static str],
    host: &'static str,
    /// Server zum Senden.
    smtp: &'static str,
    user: User,
    hint: Option<(HintKind, &'static str)>,
}

const PORT: u16 = 993;
const SMTP_PORT: u16 = 465;

/// Verschlüsselt beim Senden nur über STARTTLS und will dort die ganze Adresse, anders als
/// beim Lesen.
const ICLOUD_SMTP: &str = "smtp.mail.me.com";
const STARTTLS_PORT: u16 = 587;

// check:texts aus: Namen von Anbietern, in jeder Sprache dieselben
const PROVIDERS: &[Provider] = &[
    Provider {
        name: "GMX",
        domains: &[
            "gmx.net",
            "gmx.de",
            "gmx.at",
            "gmx.ch",
            "gmx.eu",
            "gmx.biz",
            "gmx.org",
            "gmx.info",
            "mein.gmx",
            "mail.gmx",
            "email.gmx",
        ],
        host: "imap.gmx.net",
        smtp: "mail.gmx.net",
        user: User::Address,
        hint: Some((
            HintKind::EnableImap,
            "https://hilfe.gmx.net/pop-imap/einschalten.html",
        )),
    },
    Provider {
        name: "GMX",
        domains: &[
            "gmx.com",
            "gmx.us",
            "gmx.co.uk",
            "gmx.fr",
            "gmx.es",
            "gmx.it",
        ],
        host: "imap.gmx.com",
        smtp: "mail.gmx.com",
        user: User::Address,
        hint: Some((
            HintKind::EnableImap,
            "https://support.gmx.com/pop-imap/toggle.html",
        )),
    },
    Provider {
        name: "WEB.DE",
        domains: &["web.de"],
        host: "imap.web.de",
        smtp: "smtp.web.de",
        user: User::LocalPart,
        hint: Some((
            HintKind::EnableImap,
            "https://hilfe.web.de/email/einstellungen/pop3-imap-einschalten.html",
        )),
    },
    Provider {
        name: "freenet",
        domains: &["freenet.de"],
        host: "mx.freenet.de",
        smtp: "mx.freenet.de",
        user: User::Address,
        hint: Some((
            HintKind::EnableImap,
            "https://kundenservice.freenet.de/faq/e-mail-client-mail/pop3-imap-und-smtp-aktivieren/",
        )),
    },
    Provider {
        name: "T-Online",
        domains: &["t-online.de", "magenta.de"],
        host: "secureimap.t-online.de",
        smtp: "securesmtp.t-online.de",
        user: User::Address,
        hint: Some((
            HintKind::MailPassword,
            "https://www.telekom.de/hilfe/apps-dienste/e-mail/programme/passwort-verwalten",
        )),
    },
    Provider {
        name: "Vodafone",
        domains: &["vodafonemail.de", "vodafone.de", "arcor.de", "kabelmail.de"],
        host: "imap.vodafonemail.de",
        smtp: "smtp.vodafonemail.de",
        user: User::Address,
        hint: None,
    },
    Provider {
        name: "Gmail",
        domains: &["gmail.com", "googlemail.com"],
        host: "imap.gmail.com",
        smtp: "smtp.gmail.com",
        user: User::Address,
        hint: Some((
            HintKind::AppPassword,
            "https://support.google.com/accounts/answer/185833",
        )),
    },
    Provider {
        name: "iCloud",
        domains: &["icloud.com", "me.com", "mac.com"],
        host: "imap.mail.me.com",
        smtp: ICLOUD_SMTP,
        user: User::LocalPart,
        hint: Some((HintKind::AppPassword, "https://support.apple.com/102654")),
    },
    Provider {
        name: "Yahoo",
        domains: &[
            "yahoo.com",
            "yahoo.de",
            "yahoo.fr",
            "yahoo.it",
            "yahoo.es",
            "yahoo.se",
            "yahoo.ca",
            "yahoo.co.uk",
            "yahoo.co.in",
            "yahoo.com.au",
            "yahoo.com.br",
            "yahoo.com.mx",
            "ymail.com",
            "rocketmail.com",
        ],
        host: "imap.mail.yahoo.com",
        smtp: "smtp.mail.yahoo.com",
        user: User::Address,
        hint: Some((
            HintKind::AppPassword,
            "https://help.yahoo.com/kb/SLN15241.html",
        )),
    },
    Provider {
        name: "AOL",
        domains: &[
            "aol.com",
            "aol.de",
            "aol.fr",
            "aol.it",
            "aol.co.uk",
            "aim.com",
        ],
        host: "imap.aol.com",
        smtp: "smtp.aol.com",
        user: User::Address,
        hint: Some((
            HintKind::AppPassword,
            "https://help.aol.com/articles/Create-and-manage-app-password",
        )),
    },
    Provider {
        name: "Fastmail",
        domains: &["fastmail.com", "fastmail.fm"],
        host: "imap.fastmail.com",
        smtp: "smtp.fastmail.com",
        user: User::Address,
        hint: Some((
            HintKind::AppPassword,
            "https://www.fastmail.com/help/articles/360058752854/",
        )),
    },
    Provider {
        name: "mailbox.org",
        domains: &["mailbox.org"],
        host: "imap.mailbox.org",
        smtp: "smtp.mailbox.org",
        user: User::Address,
        hint: None,
    },
    Provider {
        name: "Posteo",
        domains: &["posteo.de", "posteo.net", "posteo.org", "posteo.eu"],
        host: "posteo.de",
        smtp: "posteo.de",
        user: User::Address,
        hint: None,
    },
    Provider {
        name: "Bluewin",
        domains: &["bluewin.ch", "bluemail.ch"],
        host: "imaps.bluewin.ch",
        smtp: "smtpauths.bluewin.ch",
        user: User::Address,
        hint: None,
    },
];

/// Private Adressen bei Microsoft: `outlook.*` und `hotmail.*` in jedem Land, dazu
/// diese. Unter `live.*` gehören Microsoft nicht alle.
const MICROSOFT: &[&str] = &[
    "msn.com",
    "windowslive.com",
    "live.com",
    "live.at",
    "live.be",
    "live.ca",
    "live.cn",
    "live.de",
    "live.dk",
    "live.fi",
    "live.fr",
    "live.ie",
    "live.in",
    "live.it",
    "live.jp",
    "live.nl",
    "live.no",
    "live.se",
    "live.co.uk",
    "live.co.za",
    "live.com.au",
    "live.com.mx",
];

pub(super) fn find(address: Address<'_>) -> Option<Lookup> {
    if is_microsoft(address.domain) {
        return Some(Lookup {
            microsoft: true,
            ..Lookup::default()
        });
    }
    let provider = PROVIDERS
        .iter()
        .find(|p| p.domains.contains(&address.domain))?;
    let user = match provider.user {
        User::Address => address.whole,
        User::LocalPart => address.local,
    };
    let (port, encryption, smtp_user) = match provider.smtp {
        ICLOUD_SMTP => (STARTTLS_PORT, Encryption::StartTls, address.whole),
        _ => (SMTP_PORT, Encryption::Tls, user),
    };
    Some(Lookup {
        server: Some(MailServer {
            host: provider.host.to_owned(),
            port: PORT,
            user: user.to_owned(),
        }),
        outgoing: Some(OutgoingServer {
            host: provider.smtp.to_owned(),
            port,
            encryption,
            user: smtp_user.to_owned(),
        }),
        hint: provider.hint.map(|(kind, url)| Hint {
            kind,
            provider: provider.name,
            url,
        }),
        microsoft: false,
    })
}

fn is_microsoft(domain: &str) -> bool {
    if MICROSOFT.contains(&domain) {
        return true;
    }
    ["outlook.", "hotmail."]
        .iter()
        .filter_map(|name| domain.strip_prefix(name))
        .any(|country| match country.split_once('.') {
            None => country == "com" || country.len() == 2,
            Some((second, country)) => ["co", "com"].contains(&second) && country.len() == 2,
        })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::imap::Server;

    fn lookup(address: &str) -> Option<Lookup> {
        let (local, domain) = address.split_once('@').unwrap();
        find(Address {
            whole: address,
            local,
            domain,
        })
    }

    #[test]
    fn known_providers_need_no_server() {
        let gmx = lookup("Anna.Berger@gmx.de").unwrap();
        let server = gmx.server.unwrap();
        assert_eq!((server.host.as_str(), server.port), ("imap.gmx.net", 993));
        assert_eq!(server.user, "Anna.Berger@gmx.de");
        let outgoing = OutgoingServer {
            host: "mail.gmx.net".into(),
            port: 465,
            encryption: Encryption::Tls,
            user: "Anna.Berger@gmx.de".into(),
        };
        assert_eq!(gmx.outgoing, Some(outgoing));
        assert_eq!(gmx.hint.unwrap().kind, HintKind::EnableImap);
        // Apple nennt als Benutzernamen nur den Teil vor dem @, zum Senden aber alles.
        let icloud = lookup("anna@icloud.com").unwrap();
        assert_eq!(icloud.server.unwrap().user, "anna");
        let outgoing = icloud.outgoing.unwrap();
        assert_eq!(outgoing.user, "anna@icloud.com");
        assert_eq!(
            (outgoing.port, outgoing.encryption),
            (587, Encryption::StartTls)
        );
        assert_eq!(lookup("anna@example.org"), None);
    }

    #[test]
    fn microsoft_signs_in_at_microsoft() {
        for domain in ["outlook.com", "outlook.de", "hotmail.co.uk", "live.de"] {
            let found = lookup(&format!("anna@{domain}")).unwrap();
            assert!(found.microsoft && found.server.is_none(), "{domain}");
        }
        for domain in ["outlook.example", "hotmail.firma.de", "live.example"] {
            assert_eq!(lookup(&format!("anna@{domain}")), None, "{domain}");
        }
    }

    #[test]
    fn every_entry_is_usable() {
        let mut domains = HashSet::new();
        for provider in PROVIDERS {
            Server::new(provider.host, PORT).unwrap();
            Server::new(provider.smtp, SMTP_PORT).unwrap();
            for domain in provider.domains {
                assert!(domains.insert(domain), "doppelt: {domain}");
                assert_eq!(*domain, domain.to_lowercase());
                assert!(!is_microsoft(domain), "{domain}");
            }
            if let Some((_, url)) = provider.hint {
                assert!(url.starts_with("https://"), "{url}");
            }
        }
    }
}

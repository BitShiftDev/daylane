//! Serverangaben, die ein Anbieter unter seiner eigenen Domain veröffentlicht, im
//! Format von Thunderbird (`draft-ietf-mailmaint-autoconfig`).
//!
//! Gefragt wird nur verschlüsselt: Wer eine Antwort unterwegs austauscht, bekäme
//! sonst das Passwort. Aus demselben Grund zählen nur verschlüsselte Server; zum Lesen
//! muss es TLS ab dem ersten Byte sein, zum Senden genügt STARTTLS.

use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;
use reqwest::Client;
use reqwest::redirect::Policy;

use super::{Address, Lookup};
use crate::imap::Server;
use crate::model::{Encryption, MailServer, OutgoingServer};

/// Für alle Adressen zusammen; danach geht es von Hand weiter.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Solche Dateien haben wenige Kilobyte.
const MAX_SIZE: usize = 256 * 1024;

pub(super) async fn find(address: Address<'_>) -> Option<Lookup> {
    let client = Client::builder()
        .https_only(true)
        .redirect(Policy::limited(3))
        .timeout(TIMEOUT)
        .build()
        .ok()?;
    let Address { whole, domain, .. } = address;
    let with_address = url::Url::parse_with_params(
        &format!("https://autoconfig.{domain}/mail/config-v1.1.xml"),
        [("emailaddress", whole)],
    )
    .ok()?;
    let well_known =
        format!("https://{domain}/.well-known/autoconfig/mail/config-v1.1.xml").parse();
    first_of(&client, address, with_address, well_known.ok()?).await
}

/// Fragt beide Adressen zugleich; antworten beide, zählt die erste.
async fn first_of(
    client: &Client,
    address: Address<'_>,
    preferred: url::Url,
    other: url::Url,
) -> Option<Lookup> {
    let (preferred, other) = tokio::join!(
        fetch(client, address, preferred),
        fetch(client, address, other)
    );
    preferred.or(other)
}

async fn fetch(client: &Client, address: Address<'_>, url: url::Url) -> Option<Lookup> {
    let mut response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_SIZE {
            return None;
        }
    }
    read(std::str::from_utf8(&body).ok()?, address)
}

/// Ein `<incomingServer>` oder `<outgoingServer>`, wie er in der Datei steht.
#[derive(Default)]
struct Entry {
    host: String,
    port: String,
    socket: String,
    user: String,
    sign_ins: Vec<String>,
}

/// Je der erste Server zum Lesen und zum Senden, mit dem Daylane etwas anfangen kann; die
/// Datei nennt den besten zuerst. `None`, wenn keiner zum Lesen dabei ist.
fn read(xml: &str, address: Address<'_>) -> Option<Lookup> {
    let mut reader = Reader::from_str(xml);
    let mut found = Lookup::default();
    let mut entry: Option<Entry> = None;
    let mut text = String::new();
    // Bricht die Datei ab, zählt, was bis dahin darin stand.
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(tag) => {
                text.clear();
                let wanted = match tag.name().as_ref() {
                    "incomingServer" => "imap",
                    "outgoingServer" => "smtp",
                    _ => continue,
                };
                let kind = tag.try_get_attribute("type").ok().flatten();
                let is_wanted = kind.is_some_and(|kind| kind.value.as_ref() == wanted);
                entry = is_wanted.then(Entry::default);
            }
            Event::Text(part) => text.push_str(&part.xml10_content()),
            Event::End(tag) => {
                let value = std::mem::take(&mut text).trim().to_owned();
                match (tag.name().as_ref(), &mut entry) {
                    ("incomingServer", _) => {
                        let server = entry.take().and_then(|e| e.incoming(address));
                        found.server = found.server.or(server);
                    }
                    ("outgoingServer", _) => {
                        let server = entry.take().and_then(|e| e.outgoing(address));
                        found.outgoing = found.outgoing.or(server);
                    }
                    ("hostname", Some(entry)) => entry.host = value,
                    ("port", Some(entry)) => entry.port = value,
                    ("socketType", Some(entry)) => entry.socket = value,
                    ("username", Some(entry)) => entry.user = value,
                    ("authentication", Some(entry)) => entry.sign_ins.push(value),
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    found.server.is_some().then_some(found)
}

impl Entry {
    fn incoming(self, address: Address<'_>) -> Option<MailServer> {
        if self.socket != "SSL" {
            return None;
        }
        let (server, user) = self.usable(address)?;
        Some(MailServer {
            host: server.host().to_owned(),
            port: server.port(),
            user,
        })
    }

    fn outgoing(self, address: Address<'_>) -> Option<OutgoingServer> {
        let encryption = match self.socket.as_str() {
            "SSL" => Encryption::Tls,
            "STARTTLS" => Encryption::StartTls,
            _ => return None,
        };
        let (server, user) = self.usable(address)?;
        Some(OutgoingServer {
            host: server.host().to_owned(),
            port: server.port(),
            encryption,
            user,
        })
    }

    /// Adresse des Servers und Benutzername, wenn eine Anmeldung mit Passwort möglich ist.
    fn usable(self, address: Address<'_>) -> Option<(Server, String)> {
        let with_password = self.sign_ins.is_empty()
            || self
                .sign_ins
                .iter()
                // `plain` steht in älteren Dateien.
                .any(|s| s == "password-cleartext" || s == "plain");
        if !with_password {
            return None;
        }
        let fill = |value: &str| {
            value
                .replace("%EMAILADDRESS%", address.whole)
                .replace("%EMAILLOCALPART%", address.local)
                .replace("%EMAILDOMAIN%", address.domain)
        };
        let server = Server::new(&fill(&self.host), self.port.parse().ok()?).ok()?;
        let user = match fill(&self.user) {
            user if user.is_empty() => address.whole.to_owned(),
            user => user,
        };
        Some((server, user))
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::auth::tests_support::http_client;

    const ANNA: Address<'_> = Address {
        whole: "anna@example.org",
        local: "anna",
        domain: "example.org",
    };

    fn server(kind: &str, host: &str, socket: &str, sign_in: &str) -> String {
        format!(
            "<incomingServer type=\"{kind}\">
               <hostname>{host}</hostname><port>993</port>
               <socketType>{socket}</socketType>
               <username>%EMAILLOCALPART%</username>
               <authentication>{sign_in}</authentication>
             </incomingServer>"
        )
    }

    /// Wie `server`, zum Senden.
    fn outgoing(host: &str, socket: &str, sign_in: &str) -> String {
        server("smtp", host, socket, sign_in).replace("incomingServer", "outgoingServer")
    }

    fn config(servers: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
             <clientConfig version=\"1.1\"><emailProvider id=\"example.org\">
               <domain>example.org</domain><!-- Kommentar -->
               {}
             </emailProvider></clientConfig>",
            servers.concat()
        )
    }

    fn host(xml: &str) -> Option<String> {
        read(xml, ANNA)?.server.map(|s| s.host)
    }

    #[test]
    fn takes_the_first_server_with_tls_and_password() {
        let xml = config(&[
            server("pop3", "pop.example.org", "SSL", "password-cleartext"),
            server(
                "imap",
                "offen.example.org",
                "STARTTLS",
                "password-cleartext",
            ),
            server("imap", "oauth.example.org", "SSL", "OAuth2"),
            server("imap", "imap.%EMAILDOMAIN%", "SSL", "password-cleartext"),
            server("imap", "zweiter.example.org", "SSL", "password-cleartext"),
        ]);
        let expected = MailServer {
            host: "imap.example.org".into(),
            port: 993,
            user: "anna".into(),
        };
        let found = read(&xml, ANNA).unwrap();
        // Ohne Server zum Senden fragt das Fenster nur noch nach dem.
        assert_eq!((found.server, found.outgoing), (Some(expected), None));
    }

    #[test]
    fn takes_an_encrypted_server_for_sending() {
        let incoming = server("imap", "imap.example.org", "SSL", "password-cleartext");
        let xml = config(&[
            outgoing("offen.example.org", "plain", "password-cleartext"),
            outgoing("oauth.example.org", "SSL", "OAuth2"),
            outgoing("smtp.%EMAILDOMAIN%", "STARTTLS", "password-cleartext"),
            incoming.clone(),
            outgoing("zweiter.example.org", "SSL", "password-cleartext"),
        ]);
        let expected = OutgoingServer {
            host: "smtp.example.org".into(),
            port: 993,
            encryption: Encryption::StartTls,
            user: "anna".into(),
        };
        assert_eq!(read(&xml, ANNA).unwrap().outgoing, Some(expected));

        let tls = config(&[incoming, outgoing("s.example.org", "SSL", "plain")]);
        let found = read(&tls, ANNA).unwrap().outgoing.unwrap();
        assert_eq!(found.encryption, Encryption::Tls);
        // Senden allein genügt nicht für ein Postfach.
        let alone = config(&[outgoing("s.example.org", "SSL", "plain")]);
        assert_eq!(read(&alone, ANNA), None);
    }

    #[test]
    fn anything_else_leaves_it_to_the_user() {
        let bad_host = config(&[server("imap", "a b", "SSL", "password-cleartext")]);
        for xml in [
            "",
            "<html><body><p>Domain geparkt<br></body></html>",
            "<incomingServer type=\"imap\"><hostname>imap.example.org",
            bad_host.as_str(),
        ] {
            assert_eq!(host(xml), None, "{xml}");
        }
    }

    #[tokio::test]
    async fn asks_the_domain_in_two_places() {
        let web = MockServer::start().await;
        let answer = |host: &str| {
            let xml = config(&[server("imap", host, "SSL", "password-cleartext")]);
            ResponseTemplate::new(200).set_body_string(xml)
        };
        Mock::given(path("/a"))
            .and(query_param("emailaddress", "anna@example.org"))
            .respond_with(answer("a.example.org"))
            .mount(&web)
            .await;
        Mock::given(path("/b"))
            .respond_with(answer("b.example.org"))
            .mount(&web)
            .await;
        Mock::given(path("/gross"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b' '; MAX_SIZE + 1]))
            .mount(&web)
            .await;
        let url = |p: &str| url::Url::parse(&format!("{}{p}", web.uri())).unwrap();
        let client = http_client();
        let ask = |first: &str, second: &str| {
            let (first, second) = (url(first), url(second));
            let client = client.clone();
            async move {
                let found = first_of(&client, ANNA, first, second).await;
                found?.server.map(|s| s.host)
            }
        };
        let a = "/a?emailaddress=anna%40example.org";
        assert_eq!(ask(a, "/b").await.as_deref(), Some("a.example.org"));
        assert_eq!(ask("/fehlt", "/b").await.as_deref(), Some("b.example.org"));
        assert_eq!(ask("/gross", "/fehlt").await, None);
    }
}

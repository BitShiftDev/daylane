//! Serverangaben, die ein Anbieter unter seiner eigenen Domain veröffentlicht, im
//! Format von Thunderbird (`draft-ietf-mailmaint-autoconfig`).
//!
//! Gefragt wird nur verschlüsselt: Wer eine Antwort unterwegs austauscht, bekäme
//! sonst das Passwort. Zählen nur Server mit TLS ab dem ersten Byte und Passwort.

use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;
use reqwest::Client;
use reqwest::redirect::Policy;

use super::Address;
use crate::imap::Server;
use crate::model::MailServer;

/// Für alle Adressen zusammen; danach geht es von Hand weiter.
const TIMEOUT: Duration = Duration::from_secs(10);

/// Solche Dateien haben wenige Kilobyte.
const MAX_SIZE: usize = 256 * 1024;

pub(super) async fn find(address: Address<'_>) -> Option<MailServer> {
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
) -> Option<MailServer> {
    let (preferred, other) = tokio::join!(
        fetch(client, address, preferred),
        fetch(client, address, other)
    );
    preferred.or(other)
}

async fn fetch(client: &Client, address: Address<'_>, url: url::Url) -> Option<MailServer> {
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

/// Ein `<incomingServer>`, wie er in der Datei steht.
#[derive(Default)]
struct Incoming {
    host: String,
    port: String,
    socket: String,
    user: String,
    sign_ins: Vec<String>,
}

/// Der erste Server, mit dem Daylane etwas anfangen kann; die Datei nennt den besten zuerst.
fn read(xml: &str, address: Address<'_>) -> Option<MailServer> {
    let mut reader = Reader::from_str(xml);
    let mut server: Option<Incoming> = None;
    let mut text = String::new();
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) => {
                text.clear();
                if tag.name().as_ref() == "incomingServer" {
                    let kind = tag.try_get_attribute("type").ok()??;
                    server = (kind.value.as_ref() == "imap").then(Incoming::default);
                }
            }
            Event::Text(part) => text.push_str(&part.xml10_content()),
            Event::End(tag) => {
                let value = std::mem::take(&mut text).trim().to_owned();
                match (tag.name().as_ref(), &mut server) {
                    ("incomingServer", _) => {
                        if let Some(found) = server.take().and_then(|s| s.usable(address)) {
                            return Some(found);
                        }
                    }
                    ("hostname", Some(server)) => server.host = value,
                    ("port", Some(server)) => server.port = value,
                    ("socketType", Some(server)) => server.socket = value,
                    ("username", Some(server)) => server.user = value,
                    ("authentication", Some(server)) => server.sign_ins.push(value),
                    _ => {}
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

impl Incoming {
    fn usable(self, address: Address<'_>) -> Option<MailServer> {
        let with_password = self.sign_ins.is_empty()
            || self
                .sign_ins
                .iter()
                // `plain` steht in älteren Dateien.
                .any(|s| s == "password-cleartext" || s == "plain");
        let fill = |value: &str| {
            value
                .replace("%EMAILADDRESS%", address.whole)
                .replace("%EMAILLOCALPART%", address.local)
                .replace("%EMAILDOMAIN%", address.domain)
        };
        if self.socket != "SSL" || !with_password {
            return None;
        }
        let server = Server::new(&fill(&self.host), self.port.parse().ok()?).ok()?;
        let user = match fill(&self.user) {
            user if user.is_empty() => address.whole.to_owned(),
            user => user,
        };
        Some(MailServer {
            host: server.host().to_owned(),
            port: server.port(),
            user,
        })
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

    fn config(servers: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
             <clientConfig version=\"1.1\"><emailProvider id=\"example.org\">
               <domain>example.org</domain><!-- Kommentar -->
               {}
               <outgoingServer type=\"smtp\"><hostname>smtp.example.org</hostname></outgoingServer>
             </emailProvider></clientConfig>",
            servers.concat()
        )
    }

    fn host(xml: &str) -> Option<String> {
        read(xml, ANNA).map(|s| s.host)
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
        assert_eq!(read(&xml, ANNA), Some(expected));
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
                found.map(|s| s.host)
            }
        };
        let a = "/a?emailaddress=anna%40example.org";
        assert_eq!(ask(a, "/b").await.as_deref(), Some("a.example.org"));
        assert_eq!(ask("/fehlt", "/b").await.as_deref(), Some("b.example.org"));
        assert_eq!(ask("/gross", "/fehlt").await, None);
    }
}

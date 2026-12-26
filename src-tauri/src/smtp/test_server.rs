//! Ein nachgebauter Server zum Senden. Er nimmt alles an, was sich an das Protokoll hält,
//! und merkt es sich; Eigenheiten echter Server lassen sich einstellen. Für einen echten
//! Server dazwischen steht [`relay_through_dovecot`].

use std::path::Path;
use std::sync::{Arc, Mutex};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};

use super::Outgoing;
use crate::imap::Server;
use crate::imap::test_server::{TestServer, USER};
use crate::model::Encryption;

/// Statt einer Antwort: Der Server legt auf.
pub const HANG_UP: &str = "";
/// Was `Manners::answer` am Ende einer Mail bekommt.
pub const END: &str = ".";

/// Eigenheiten eines Servers.
#[derive(Clone, Copy)]
pub struct Manners {
    /// Ohne Verschlüsselung nur für Dovecot, das hierher weiterreicht.
    pub encryption: Option<Encryption>,
    /// Was der Server nach der Verschlüsselung anbietet.
    pub offers: &'static [&'static str],
    /// Beantwortet einen Befehl selbst.
    pub answer: fn(&str) -> Option<&'static str>,
}

impl Default for Manners {
    fn default() -> Self {
        Self {
            encryption: Some(Encryption::Tls),
            offers: &["SIZE 1000000", "AUTH LOGIN PLAIN"],
            answer: |_| None,
        }
    }
}

/// Eine angenommene Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accepted {
    pub sender: String,
    pub recipients: Vec<String>,
    pub content: Vec<u8>,
}

#[derive(Default)]
struct Seen {
    commands: Vec<String>,
    mails: Vec<Accepted>,
}

pub struct FakeSmtp {
    pub port: u16,
    encryption: Encryption,
    manners: Arc<Mutex<Manners>>,
    seen: Arc<Mutex<Seen>>,
}

impl FakeSmtp {
    /// Mit Zertifikat, Benutzer und Passwort von `server`.
    pub async fn start(server: &TestServer, manners: Manners) -> Self {
        let (certificate, key) = server.certificate();
        let tls = acceptor(&certificate, &key);
        let secret = STANDARD.encode(format!("\0{USER}\0{}", server.password()));
        Self::listen(Some(tls), secret, manners).await
    }

    /// Nimmt entgegen, was Dovecot weiterreicht.
    pub async fn behind_dovecot() -> Self {
        let manners = Manners {
            encryption: None,
            offers: &[],
            ..Manners::default()
        };
        Self::listen(None, String::new(), manners).await
    }

    async fn listen(tls: Option<TlsAcceptor>, secret: String, manners: Manners) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = Arc::new(Mutex::new(manners));
        let (into, current) = (seen.clone(), shared.clone());
        tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let manners = *current.lock().unwrap();
                let (tls, seen, secret) = (tls.clone(), into.clone(), secret.clone());
                tokio::spawn(async move {
                    let talk = Talk {
                        manners,
                        seen: &seen,
                        secret: &secret,
                    };
                    match (manners.encryption, tls) {
                        (Some(Encryption::Tls), Some(tls)) => {
                            talk.run(tls.accept(client).await?, true, false).await?;
                        }
                        (Some(Encryption::StartTls), Some(tls)) => {
                            if talk.run(&mut client, true, true).await? {
                                talk.run(tls.accept(client).await?, false, false).await?;
                            }
                        }
                        _ => {
                            talk.run(client, true, false).await?;
                        }
                    }
                    std::io::Result::Ok(())
                });
            }
        });
        Self {
            port,
            encryption: manners.encryption.unwrap_or(Encryption::Tls),
            manners: shared,
            seen,
        }
    }

    /// Gilt ab der nächsten Verbindung.
    pub fn answer(&self, answer: fn(&str) -> Option<&'static str>) {
        self.manners.lock().unwrap().answer = answer;
    }

    pub fn outgoing(&self) -> Outgoing {
        outgoing(self.port, self.encryption)
    }

    /// Alle Befehle bisher, ohne Texte und Passwörter.
    pub fn commands(&self) -> Vec<String> {
        self.seen.lock().unwrap().commands.clone()
    }

    pub fn mails(&self) -> Vec<Accepted> {
        self.seen.lock().unwrap().mails.clone()
    }
}

/// Auf dem Weg von „localhost“, damit das Zertifikat passt.
pub fn outgoing(port: u16, encryption: Encryption) -> Outgoing {
    Outgoing {
        server: Server::new("localhost", port).unwrap(),
        encryption,
        user: USER.to_owned(),
    }
}

fn acceptor(certificate: &Path, key: &Path) -> TlsAcceptor {
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_file(certificate).unwrap()],
            PrivateKeyDer::from_pem_file(key).unwrap(),
        )
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

struct Talk<'a> {
    manners: Manners,
    seen: &'a Mutex<Seen>,
    secret: &'a str,
}

impl Talk<'_> {
    /// Führt ein Gespräch; `true`, wenn es verschlüsselt weitergehen soll.
    async fn run(
        &self,
        stream: impl AsyncRead + AsyncWrite + Unpin,
        greets: bool,
        is_open: bool,
    ) -> std::io::Result<bool> {
        let mut stream = BufReader::new(stream);
        if greets {
            say(&mut stream, "220 Testserver").await?;
        }
        let mut mail = Accepted {
            sender: String::new(),
            recipients: Vec::new(),
            content: Vec::new(),
        };
        let mut login: Vec<String> = Vec::new();
        let mut in_login = false;
        loop {
            let mut line = Vec::new();
            if stream.read_until(b'\n', &mut line).await? == 0 {
                return Ok(false);
            }
            let line = String::from_utf8(line).unwrap();
            assert!(line.ends_with("\r\n"), "Zeilenende fehlt: {line:?}");
            let line = line.trim_end();
            if in_login {
                login.push(line.to_owned());
                in_login = login.len() < 2;
                let decode = |s: &String| String::from_utf8(STANDARD.decode(s).unwrap()).unwrap();
                let given: Vec<_> = login.iter().map(decode).collect();
                let secret = STANDARD.encode(format!("\0{}", given.join("\0")));
                let reply = match in_login {
                    true => "334 UGFzc3dvcmQ6",
                    false => self.verdict(&secret),
                };
                say(&mut stream, reply).await?;
                continue;
            }
            let shown = match line.strip_prefix("AUTH PLAIN") {
                Some(_) => "AUTH PLAIN",
                None => line,
            };
            self.seen.lock().unwrap().commands.push(shown.to_owned());
            if let Some(reply) = (self.manners.answer)(line) {
                if reply == HANG_UP {
                    return Ok(false);
                }
                say(&mut stream, reply).await?;
                continue;
            }
            let reply = if line.starts_with("EHLO ") {
                let offers = if is_open {
                    &["STARTTLS"][..]
                } else {
                    self.manners.offers
                };
                for offer in ["Testserver"].iter().chain(offers) {
                    say(&mut stream, &format!("250-{offer}")).await?;
                }
                "250 PIPELINING"
            } else if line == "STARTTLS" && is_open {
                say(&mut stream, "220 Los").await?;
                return Ok(true);
            } else if is_open {
                "530 Erst verschlüsseln"
            } else if let Some(secret) = line.strip_prefix("AUTH PLAIN ") {
                self.verdict(secret)
            } else if line == "AUTH LOGIN" {
                in_login = true;
                login.clear();
                "334 VXNlcm5hbWU6"
            } else if let Some(address) = line.strip_prefix("MAIL FROM:<") {
                mail.sender = address.split('>').next().unwrap().to_owned();
                "250 2.1.0 Ok"
            } else if let Some(address) = line.strip_prefix("RCPT TO:<") {
                mail.recipients
                    .push(address.split('>').next().unwrap().to_owned());
                "250 2.1.5 Ok"
            } else if line == "DATA" {
                say(&mut stream, "354 Bitte").await?;
                mail.content = read_mail(&mut stream).await?;
                self.seen.lock().unwrap().commands.push(END.to_owned());
                match (self.manners.answer)(END) {
                    Some(HANG_UP) => return Ok(false),
                    Some(reply) => reply,
                    None => {
                        self.seen.lock().unwrap().mails.push(mail.clone());
                        "250 2.0.0 Angenommen"
                    }
                }
            } else if line == "QUIT" {
                say(&mut stream, "221 Tschüss").await?;
                return Ok(false);
            } else {
                "500 5.5.2 Unbekannt"
            };
            say(&mut stream, reply).await?;
        }
    }

    fn verdict(&self, secret: &str) -> &'static str {
        if secret == self.secret {
            "235 2.7.0 Angemeldet"
        } else {
            "535 5.7.8 Falsches Passwort"
        }
    }
}

/// Alles bis zur Zeile mit dem Punkt, ohne die verdoppelten Punkte.
async fn read_mail(stream: &mut (impl AsyncBufReadExt + Unpin)) -> std::io::Result<Vec<u8>> {
    let mut content = Vec::new();
    loop {
        let mut line = Vec::new();
        if stream.read_until(b'\n', &mut line).await? == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        match line.strip_prefix(b".") {
            Some(b"\r\n") => return Ok(content),
            Some(rest) => content.extend_from_slice(rest),
            None => content.extend_from_slice(&line),
        }
    }
}

async fn say(stream: &mut (impl AsyncWrite + Unpin), reply: &str) -> std::io::Result<()> {
    stream.write_all(format!("{reply}\r\n").as_bytes()).await?;
    stream.flush().await
}

/// Ein echter Server zum Senden: Dovecot nimmt Mails an und reicht sie an `relay` weiter.
/// Dazu die Ports für TLS und STARTTLS. `None`, wenn es ihn hier nicht gibt.
pub fn relay_through_dovecot(relay: &FakeSmtp) -> Option<(TestServer, u16, u16)> {
    if !Path::new("/usr/lib/dovecot/submission-login").is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "In der CI fehlt das Paket dovecot-submissiond"
        );
        eprintln!("Übersprungen: Das Paket dovecot-submissiond fehlt");
        return None;
    }
    let [tls, starttls] = [(); 2].map(|()| {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    });
    let settings = format!(
        "protocols = imap submission\n\
         submission_relay_host = 127.0.0.1\n\
         submission_relay_port = {}\n\
         submission_relay_trusted = yes\n\
         submission_max_mail_size = 200k\n\
         hostname = localhost\n\
         service submission-login {{\n  chroot =\n\
         \x20 inet_listener submission {{\n    port = {starttls}\n  }}\n\
         \x20 inet_listener submissions {{\n    port = {tls}\n    ssl = yes\n  }}\n}}\n",
        relay.port
    );
    Some((TestServer::start_with(&settings)?, tls, starttls))
}

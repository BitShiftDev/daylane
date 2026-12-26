//! Verbinden, anmelden, eine Mail übergeben.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;

use super::{Outgoing, SmtpError};
use crate::imap::{self, Connector};
use crate::model::Encryption;
use crate::texts;

/// So lange darf der Server schweigen, während Daylane auf ihn wartet.
const SILENCE: Duration = Duration::from_secs(2 * 60);
/// Nach dem Ende der Mail prüfen manche Server lange. Wer hier zu früh aufgibt, weiß nicht,
/// ob sie hinausging; RFC 5321 verlangt deshalb zehn Minuten.
const VERDICT: Duration = Duration::from_secs(10 * 60);
/// Auf den Grund für einen Abbruch wartet Daylane nur kurz.
const LAST_WORDS: Duration = Duration::from_secs(5);

/// So groß darf eine Antwort höchstens sein.
const MAX_REPLY: usize = 64 * 1024;
/// So viele Zeichen einer Antwort kommen in einen Fehler.
const MAX_TEXT: usize = 300;
/// So viel von einer Mail geht auf einmal hinaus; die Frist gilt für jeden Teil.
const CHUNK: usize = 64 * 1024;

/// Der Name des Rechners geht den Server nichts an.
const HELLO: &str = "EHLO [127.0.0.1]";

/// Verbindet und meldet mit Passwort an.
pub async fn sign_in(
    connector: &Connector,
    outgoing: &Outgoing,
    password: &str,
) -> Result<Connection, SmtpError> {
    let Outgoing {
        server,
        encryption,
        user,
    } = outgoing;
    let tcp = imap::connect(server).await?;
    let mut wire = match encryption {
        Encryption::Tls => {
            let mut wire = Wire::new(connector.encrypt(server, tcp).await?);
            wire.greeting().await?;
            wire
        }
        Encryption::StartTls => {
            let mut open = Wire::new(tcp);
            open.greeting().await?;
            if !open.hello().await?.has("STARTTLS") {
                return Err(SmtpError::NoStartTls);
            }
            let reply = open.ask("STARTTLS").await?;
            if reply.code != 220 {
                return Err(SmtpError::NoStartTls);
            }
            Wire::new(connector.encrypt(server, open.into_stream()?).await?)
        }
    };
    // Was der Server vor der Verschlüsselung anbot, kann jemand unterwegs geändert haben.
    let offered = wire.hello().await?;
    authenticate(&mut wire, &offered, user, password).await?;
    Ok(Connection { wire, offered })
}

async fn authenticate<S: AsyncRead + AsyncWrite + Unpin>(
    wire: &mut Wire<S>,
    offered: &Offered,
    user: &str,
    password: &str,
) -> Result<(), SmtpError> {
    let offers = |method| offered.auth().any(|m| m.eq_ignore_ascii_case(method));
    if offers("PLAIN") {
        let secret = STANDARD.encode(format!("\0{user}\0{password}"));
        let mut reply = wire.ask(&format!("AUTH PLAIN {secret}")).await?;
        if reply.code == 334 {
            reply = wire.ask(&secret).await?;
        }
        // Angeboten, aber nicht verstanden: Dann hat er das Passwort nicht geprüft.
        let not_understood = (500..=504).contains(&reply.code);
        if !(not_understood && offers("LOGIN")) {
            return signed_in(reply);
        }
    } else if !offers("LOGIN") {
        return Err(SmtpError::NoPasswordSignIn);
    }
    let mut reply = wire.ask("AUTH LOGIN").await?;
    for secret in [user, password] {
        if reply.code != 334 {
            break;
        }
        reply = wire.ask(&STANDARD.encode(secret)).await?;
    }
    signed_in(reply)
}

fn signed_in(reply: Reply) -> Result<(), SmtpError> {
    match reply.code {
        235 => Ok(()),
        // Unter 500 ist es nur gerade nicht möglich, 500 bis 504 betreffen den Befehl.
        505..=599 => Err(SmtpError::Credentials(reply.text())),
        _ => Err(reply.refusal()),
    }
}

/// Eine angemeldete Verbindung für eine Mail.
pub struct Connection {
    wire: Wire<TlsStream<TcpStream>>,
    offered: Offered,
}

impl Connection {
    /// Nennt Absender und Empfänger. Nimmt der Server auch nur einen nicht an, geht die Mail
    /// an niemanden: Sonst bekäme sie beim nächsten Versuch der Rest doppelt.
    pub async fn begin(
        &mut self,
        sender: &str,
        recipients: &[String],
        content: &[u8],
    ) -> Result<(), SmtpError> {
        let size = content.len() as u64;
        let mut from = format!("MAIL FROM:<{sender}>");
        if let Some(limit) = self.offered.size() {
            if limit > 0 && size > limit {
                return Err(SmtpError::TooLarge {
                    size,
                    limit: Some(limit),
                });
            }
            from += &format!(" SIZE={size}");
        }
        let reply = self.wire.ask(&from).await?;
        if !reply.is_positive() {
            return Err(reply.refusal_of(size));
        }
        for address in recipients {
            let reply = self.wire.ask(&format!("RCPT TO:<{address}>")).await?;
            if !reply.is_positive() {
                return Err(match reply.refusal_of(size) {
                    SmtpError::Refused { code, text } => SmtpError::Recipient {
                        address: address.clone(),
                        code,
                        text,
                    },
                    other => other,
                });
            }
        }
        let reply = self.wire.ask("DATA").await?;
        match reply.code {
            354 => Ok(()),
            _ => Err(reply.refusal_of(size)),
        }
    }

    /// Überträgt die Mail bis auf das Zeichen, dass sie zu Ende ist. Bricht es hier ab,
    /// muss der Server sie wegwerfen.
    pub async fn transfer(&mut self, content: &[u8]) -> Result<(), SmtpError> {
        let mut chunk = Vec::with_capacity(CHUNK + 1024);
        for line in content.split_inclusive(|byte| *byte == b'\n') {
            // Ein Punkt allein beendet die Mail; einer am Anfang der Zeile wird verdoppelt.
            if line.starts_with(b".") {
                chunk.push(b'.');
            }
            chunk.extend_from_slice(line);
            if chunk.len() >= CHUNK {
                self.pass(&chunk, content).await?;
                chunk.clear();
            }
        }
        if !content.is_empty() && !content.ends_with(b"\n") {
            chunk.extend_from_slice(b"\r\n");
        }
        self.pass(&chunk, content).await
    }

    async fn pass(&mut self, chunk: &[u8], content: &[u8]) -> Result<(), SmtpError> {
        match self.wire.send(chunk).await {
            // Mancher Server nennt den Grund, etwa die Größe, und legt mitten in der Mail auf.
            Err(SmtpError::Closed(reason)) => match self.wire.reply(LAST_WORDS).await {
                Ok(reply) if !reply.is_positive() => Err(reply.refusal_of(content.len() as u64)),
                _ => Err(SmtpError::Closed(reason)),
            },
            sent => sent,
        }
    }

    /// Beendet die Mail und wartet, ob der Server sie annimmt. `Ok` heißt, dass er sie
    /// zustellt; bei einem Fehler sagt [`SmtpError::is_refusal`], ob das ausgeschlossen ist.
    pub async fn finish(mut self, content: &[u8]) -> Result<(), SmtpError> {
        self.wire.send(b".\r\n").await?;
        let reply = self.wire.reply(VERDICT).await?;
        if !reply.is_positive() {
            return Err(reply.refusal_of(content.len() as u64));
        }
        self.sign_out();
        Ok(())
    }

    /// Verabschiedet sich; darauf muss niemand warten.
    pub fn sign_out(mut self) {
        tokio::spawn(async move { timeout(LAST_WORDS, self.wire.ask("QUIT")).await });
    }
}

/// Erweiterungen, die der Server nennt, eine je Zeile.
struct Offered(Vec<String>);

impl Offered {
    /// Die Angaben hinter `name`; `None`, wenn der Server die Erweiterung nicht kennt.
    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find_map(|line| {
            // Ältere Server schreiben `AUTH=PLAIN`.
            let (word, rest) = line.split_once([' ', '=']).unwrap_or((line, ""));
            word.eq_ignore_ascii_case(name).then_some(rest)
        })
    }

    fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    fn auth(&self) -> impl Iterator<Item = &str> {
        self.get("AUTH").unwrap_or_default().split_whitespace()
    }

    /// Größte Mail in Bytes; 0 heißt, dass es keine feste Grenze gibt.
    fn size(&self) -> Option<u64> {
        Some(self.get("SIZE")?.trim().parse().unwrap_or(0))
    }
}

struct Reply {
    code: u16,
    /// Ohne den Code davor.
    lines: Vec<String>,
}

impl Reply {
    fn is_positive(&self) -> bool {
        (200..300).contains(&self.code)
    }

    /// Alles in einer Zeile, ohne Steuerzeichen und nicht zu lang.
    fn text(&self) -> String {
        let text = self.lines.join(" ");
        let mut chars = text.chars().filter(|c| !c.is_control());
        let mut text: String = chars.by_ref().take(MAX_TEXT).collect();
        if chars.next().is_some() {
            text.push('…');
        }
        text
    }

    /// Als Fehler, wenn die Antwort eine Ablehnung ist oder gar nicht hierher passt.
    fn refusal(&self) -> SmtpError {
        match self.code {
            400..600 => SmtpError::Refused {
                code: self.code,
                text: self.text(),
            },
            code => SmtpError::Unexpected(format!("{code} {}", self.text())),
        }
    }

    /// Wie [`Self::refusal`] für eine Mail mit `size` Bytes.
    fn refusal_of(&self, size: u64) -> SmtpError {
        // `5.3.4` und `5.2.3` heißen „zu groß“ (RFC 3463); 552 allein meint es meist auch,
        // kann aber mit `5.2.2` für ein volles Postfach stehen.
        let reason = self.lines.first().and_then(|line| line.split(' ').next());
        let reason = reason.unwrap_or_default();
        let has_reason = reason.starts_with("5.");
        if self.code >= 500 && ["5.3.4", "5.2.3"].contains(&reason)
            || self.code == 552 && !has_reason
        {
            return SmtpError::TooLarge { size, limit: None };
        }
        self.refusal()
    }
}

/// Befehle hinaus, Antworten herein.
struct Wire<S>(BufReader<S>);

impl<S: AsyncRead + AsyncWrite + Unpin> Wire<S> {
    fn new(stream: S) -> Self {
        Self(BufReader::new(stream))
    }

    /// Die Verbindung darunter, um sie zu verschlüsseln. Hat der Server ungefragt schon mehr
    /// geschickt, gälte das danach als verschlüsselt empfangen; es kann von jedem stammen.
    fn into_stream(self) -> Result<S, SmtpError> {
        if self.0.buffer().is_empty() {
            Ok(self.0.into_inner())
        } else {
            Err(SmtpError::NoStartTls)
        }
    }

    async fn greeting(&mut self) -> Result<(), SmtpError> {
        let reply = self.reply(SILENCE).await?;
        match reply.code {
            220 => Ok(()),
            _ => Err(reply.refusal()),
        }
    }

    async fn hello(&mut self) -> Result<Offered, SmtpError> {
        let mut reply = self.ask(HELLO).await?;
        if !reply.is_positive() {
            return Err(reply.refusal());
        }
        // In der ersten Zeile stellt sich der Server nur vor.
        Ok(Offered(reply.lines.split_off(1)))
    }

    /// Schickt eine Zeile und wartet auf die Antwort.
    async fn ask(&mut self, line: &str) -> Result<Reply, SmtpError> {
        self.send(format!("{line}\r\n").as_bytes()).await?;
        self.reply(SILENCE).await
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<(), SmtpError> {
        let sent = async {
            self.0.write_all(bytes).await?;
            self.0.flush().await
        };
        match timeout(SILENCE, sent).await {
            Ok(sent) => sent.map_err(|e| SmtpError::Closed(e.to_string())),
            Err(_) => Err(timed_out()),
        }
    }

    /// Eine Antwort aus einer oder mehreren Zeilen: `250-…` geht weiter, `250 …` ist die letzte.
    async fn reply(&mut self, patience: Duration) -> Result<Reply, SmtpError> {
        timeout(patience, self.read_reply())
            .await
            .unwrap_or_else(|_| Err(timed_out()))
    }

    async fn read_reply(&mut self) -> Result<Reply, SmtpError> {
        let mut limited = (&mut self.0).take(MAX_REPLY as u64);
        let mut lines = Vec::new();
        loop {
            let mut line = Vec::new();
            let read = limited.read_until(b'\n', &mut line).await;
            read.map_err(|e| SmtpError::Closed(e.to_string()))?;
            if !line.ends_with(b"\n") {
                return Err(match limited.limit() {
                    0 => SmtpError::Unexpected(texts::imap::response_too_large().to_owned()),
                    _ => SmtpError::Closed(String::new()),
                });
            }
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end();
            let code = line
                .get(..3)
                .filter(|c| c.bytes().all(|b| b.is_ascii_digit()));
            let rest = line.get(3..).unwrap_or_default();
            let (Some(code), true) = (code, rest.is_empty() || rest.starts_with([' ', '-'])) else {
                return Err(SmtpError::Unexpected(texts::smtp::not_smtp().to_owned()));
            };
            lines.push(rest.get(1..).unwrap_or_default().to_owned());
            if !rest.starts_with('-') {
                let code = code.parse().expect("drei Ziffern");
                return Ok(Reply { code, lines });
            }
        }
    }
}

fn timed_out() -> SmtpError {
    SmtpError::Closed(texts::imap::timed_out().to_owned())
}

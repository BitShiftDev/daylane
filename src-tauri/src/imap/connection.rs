//! Verbinden, verschlüsseln, anmelden.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use imap_proto::{Capability, Response, ResponseCode};
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{self, ClientConfig, RootCertStore};

use super::wire::Wire;
use super::{Command, ImapError, Reply};
use crate::texts;

/// Frist für jede Adresse des Servers und für den Aufbau der Verschlüsselung.
const CONNECT: Duration = Duration::from_secs(15);

/// Wo ein Mailserver zu finden ist. Zum Lesen wird ab dem ersten Byte verschlüsselt; den
/// Umweg über eine offene Verbindung (STARTTLS, Port 143) geht Daylane dafür nicht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    host: String,
    port: u16,
}

impl Server {
    pub const DEFAULT_PORT: u16 = 993;

    /// Umlaute in `host` werden umgeschrieben (`bücher.example` →
    /// `xn--bcher-kva.example`).
    pub fn new(host: &str, port: u16) -> Result<Self, ImapError> {
        let invalid = || ImapError::Unreachable(texts::imap::invalid_host(host));
        let host = match url::Host::parse(host.trim()).map_err(|_| invalid())? {
            // In Adressen mit Klammern, wie `Host` sie schreibt, sucht niemand.
            url::Host::Ipv6(address) => address.to_string(),
            host => host.to_string(),
        };
        Ok(Self { host, port })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// Baut Verbindungen auf. Einmal anlegen und behalten: Die Zertifikate des
/// Systems zu lesen kostet Zeit.
#[derive(Clone)]
pub struct Connector {
    tls: TlsConnector,
}

impl Connector {
    /// Vertraut den Zertifizierungsstellen des Systems.
    pub fn system() -> Result<Self, ImapError> {
        let config = client_config()?
            .with_platform_verifier()
            .map_err(|e| ImapError::Encryption(e.to_string()))?
            .with_no_client_auth();
        Ok(Self::with_config(config))
    }

    /// Vertraut nur den Stellen in `roots`, etwa der eines Testservers.
    pub fn trusting(roots: RootCertStore) -> Result<Self, ImapError> {
        let config = client_config()?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self::with_config(config))
    }

    fn with_config(config: ClientConfig) -> Self {
        Self {
            tls: TlsConnector::from(Arc::new(config)),
        }
    }

    /// Verbindet und meldet mit Passwort an.
    pub async fn sign_in(
        &self,
        server: &Server,
        user: &str,
        password: &str,
    ) -> Result<Connection, ImapError> {
        let tcp = connect(server).await?;
        let stream = self.encrypt(server, tcp).await?;
        let mut wire = Wire::new(stream);
        let greeting = wire.greeting().await?;
        let offered = capabilities(&mut wire, greeting).await?;
        let (method, code) = sign_in(&mut wire, &offered, user, password).await?;
        // Angemeldet bieten viele Server mehr an als davor.
        let capabilities = capabilities(&mut wire, code).await?;
        Ok(Connection {
            wire,
            capabilities,
            method,
        })
    }

    /// Verschlüsselt eine offene Verbindung, wenn das Zertifikat zu `server` passt.
    pub(crate) async fn encrypt(
        &self,
        server: &Server,
        tcp: TcpStream,
    ) -> Result<TlsStream<TcpStream>, ImapError> {
        let name = ServerName::try_from(server.host.clone())
            .map_err(|_| ImapError::Unreachable(texts::imap::invalid_host(&server.host)))?;
        match timeout(CONNECT, self.tls.connect(name, tcp)).await {
            Ok(connected) => connected.map_err(tls_error),
            Err(_) => Err(ImapError::Unreachable(texts::imap::timed_out().to_owned())),
        }
    }
}

fn client_config() -> Result<rustls::ConfigBuilder<ClientConfig, rustls::WantsVerifier>, ImapError>
{
    ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| ImapError::Encryption(e.to_string()))
}

/// Eine Verbindung, über die noch nichts Vertrauliches gehen darf; siehe [`Connector::encrypt`].
pub(crate) async fn connect(server: &Server) -> Result<TcpStream, ImapError> {
    let unknown = || ImapError::Unreachable(texts::imap::unknown_host().to_owned());
    let addresses: Vec<SocketAddr> = match timeout(
        CONNECT,
        tokio::net::lookup_host((server.host(), server.port)),
    )
    .await
    {
        Ok(Ok(addresses)) => addresses.collect(),
        Ok(Err(_)) => return Err(unknown()),
        Err(_) => return Err(ImapError::Unreachable(texts::imap::timed_out().to_owned())),
    };
    // Jede Adresse hat ihre eigene Frist, sonst verdeckt ein totes IPv6 das IPv4 daneben.
    let mut last = unknown();
    for address in addresses {
        last = match timeout(CONNECT, TcpStream::connect(address)).await {
            Ok(Ok(stream)) => {
                // Befehle sind kurz und warten auf Antwort; Sammeln verzögert sie nur.
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Ok(Err(e)) => ImapError::Unreachable(e.to_string()),
            Err(_) => ImapError::Unreachable(texts::imap::timed_out().to_owned()),
        };
    }
    Err(last)
}

fn tls_error(e: std::io::Error) -> ImapError {
    match e.get_ref().and_then(|e| e.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::InvalidCertificate(reason)) => {
            ImapError::Certificate(reason.to_string())
        }
        Some(other) => ImapError::Encryption(other.to_string()),
        None => ImapError::Unreachable(e.to_string()),
    }
}

/// Was der Server kann: aus `code`, wenn er es schon ungefragt sagte, sonst auf Nachfrage.
pub(super) async fn capabilities<S: AsyncRead + AsyncWrite + Unpin>(
    wire: &mut Wire<S>,
    code: Option<ResponseCode<'static>>,
) -> Result<Capabilities, ImapError> {
    if let Some(ResponseCode::Capabilities(names)) = code {
        return Ok(Capabilities::from(names));
    }
    let reply = wire.command(Command::new("CAPABILITY")).await?;
    let names = reply.responses.into_iter().find_map(|r| match r {
        Response::Capabilities(names) => Some(names),
        _ => None,
    });
    Ok(names.map(Capabilities::from).unwrap_or_default())
}

pub(super) async fn sign_in<S: AsyncRead + AsyncWrite + Unpin>(
    wire: &mut Wire<S>,
    offered: &Capabilities,
    user: &str,
    password: &str,
) -> Result<(SignIn, Option<ResponseCode<'static>>), ImapError> {
    // PLAIN zuerst: Es legt UTF-8 fest, bei LOGIN rät der Server bei Umlauten.
    if offered.has("AUTH=PLAIN") {
        match wire.command(plain(offered, user, password)).await {
            Ok(reply) => return Ok((SignIn::Plain, reply.code)),
            // Angeboten, aber nicht verstanden: Dann hat er das Passwort nicht geprüft.
            Err(ImapError::NotUnderstood(_)) if !offered.has("LOGINDISABLED") => {}
            Err(e) => return Err(credentials(e)),
        }
    }
    if offered.has("LOGINDISABLED") {
        return Err(ImapError::NoPasswordSignIn);
    }
    let login = Command::new("LOGIN").string(user).string(password);
    let reply = wire.command(login).await.map_err(credentials)?;
    Ok((SignIn::Login, reply.code))
}

/// `AUTHENTICATE PLAIN` nach RFC 4616; mit `SASL-IR` in einem Schritt.
fn plain(offered: &Capabilities, user: &str, password: &str) -> Command {
    let secret = STANDARD.encode(format!("\0{user}\0{password}"));
    let command = Command::new("AUTHENTICATE PLAIN");
    if offered.has("SASL-IR") {
        command.raw(&secret)
    } else {
        command.answer(&secret)
    }
}

/// Ein `NO` auf die Anmeldung heißt fast immer: Adresse oder Passwort stimmen
/// nicht. Bei allem anderen gilt der Server als gerade nicht erreichbar.
fn credentials(e: ImapError) -> ImapError {
    match e {
        ImapError::Refused { code, text } if is_temporary(&code, &text) => ImapError::Refused {
            code: "UNAVAILABLE".to_owned(),
            text,
        },
        ImapError::Refused { text, .. } => ImapError::Credentials(text),
        other => other,
    }
}

/// Ob der Server gerade niemanden anmeldet, etwa weil zu viele Programme verbunden sind.
/// Den Grund nennt er in der Klammer davor (`code`) oder wie Gmail nur im Text, und der ist
/// dort immer englisch.
fn is_temporary(code: &str, text: &str) -> bool {
    match code {
        "UNAVAILABLE" | "INUSE" | "SERVERBUG" | "LIMIT" | "OVERQUOTA" | "THROTTLED" => true,
        "AUTHENTICATIONFAILED" | "AUTHORIZATIONFAILED" | "EXPIRED" => false,
        _ => {
            let text = text.to_ascii_lowercase();
            [
                "simultaneous connections",
                "too many connections",
                "number of connections",
                "bandwidth limits",
                "try again later",
                "temporary",
                "temporarily",
            ]
            .iter()
            .any(|reason| text.contains(reason))
        }
    }
}

/// Wie sich Daylane angemeldet hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// `AUTHENTICATE PLAIN`
    Plain,
    /// `LOGIN`
    Login,
}

/// Erweiterungen, die der Server nach der Anmeldung nennt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities(BTreeSet<String>);

impl Capabilities {
    /// `name` in Großbuchstaben, etwa `MOVE` oder `AUTH=PLAIN`.
    pub fn has(&self, name: &str) -> bool {
        self.0.contains(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

impl From<Vec<Capability<'_>>> for Capabilities {
    fn from(names: Vec<Capability<'_>>) -> Self {
        let name = |capability: Capability<'_>| match capability {
            Capability::Imap4rev1 => "IMAP4REV1".to_owned(),
            Capability::Auth(name) => format!("AUTH={}", name.to_ascii_uppercase()),
            Capability::Atom(name) => name.to_ascii_uppercase(),
        };
        Self(names.into_iter().map(name).collect())
    }
}

/// Eine angemeldete Verbindung. Befehle laufen nacheinander.
///
/// Bricht jemand auf einen Befehl das Warten ab, ist die Verbindung verbraucht:
/// Jeder weitere endet mit [`ImapError::Closed`].
pub struct Connection {
    wire: Wire<TlsStream<TcpStream>>,
    capabilities: Capabilities,
    method: SignIn,
}

impl Connection {
    /// Schickt einen Befehl und wartet, bis der Server ihn beendet. Lehnt er ab,
    /// ist das immer ein Fehler, nie eine leere Antwort.
    pub async fn command(&mut self, command: Command) -> Result<Reply, ImapError> {
        self.wire.command(command).await
    }

    /// So viele Bytes kamen seit dem vorigen Aufruf vom Server.
    pub(super) fn take_received(&mut self) -> u64 {
        self.wire.take_received()
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    pub fn method(&self) -> SignIn {
        self.method
    }

    /// Ausgehandelte Verschlüsselung, etwa `TLSv1_3`.
    pub fn encryption(&self) -> Option<&'static str> {
        self.wire.stream().get_ref().1.protocol_version()?.as_str()
    }

    pub async fn sign_out(mut self) {
        // Danach ist die Verbindung so oder so zu Ende.
        let _ = self.command(Command::new("LOGOUT")).await;
    }
}

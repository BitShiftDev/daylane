//! Steht für Tests zwischen Daylane und dem [`TestServer`]: zählt Befehle, verzögert sie
//! wie eine echte Leitung und spielt Server nach, die sich anders verhalten.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject};
use tokio_rustls::rustls::{ClientConfig, ServerConfig};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use super::test_server::TestServer;

/// Eigenheiten eines Servers. Zeilen kommen ohne Zeilenende.
#[derive(Clone, Copy)]
pub struct Quirks {
    /// So lange ist jeder Befehl unterwegs, hin und zurück.
    pub delay: Duration,
    /// Beantwortet einen Befehl selbst, etwa mit `NO …`; das Kennzeichen davor kommt dazu.
    pub answer: fn(&str) -> Option<&'static str>,
    /// Ändert eine Zeile vom Server; `None` lässt sie weg.
    pub change: fn(String) -> Option<String>,
}

impl Default for Quirks {
    fn default() -> Self {
        Self {
            delay: Duration::ZERO,
            answer: |_| None,
            change: Some,
        }
    }
}

pub struct Proxy {
    pub port: u16,
    commands: Arc<Mutex<Vec<String>>>,
}

impl Proxy {
    pub async fn start(server: &TestServer, quirks: Quirks) -> Self {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let (certificate, key) = server.certificate();
        let accept = ServerConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from_pem_file(certificate).unwrap()],
                PrivateKeyDer::from_pem_file(key).unwrap(),
            )
            .unwrap();
        let connect = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(server.roots())
            .with_no_client_auth();
        let accept = TlsAcceptor::from(Arc::new(accept));
        let connect = TlsConnector::from(Arc::new(connect));

        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let target = server.port;
        let commands = Arc::new(Mutex::new(Vec::new()));
        let seen = commands.clone();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let (accept, connect, seen) = (accept.clone(), connect.clone(), seen.clone());
                tokio::spawn(async move {
                    let client = accept.accept(client).await?;
                    let server = TcpStream::connect(("127.0.0.1", target)).await?;
                    let name = ServerName::try_from("localhost").expect("gültiger Name");
                    let server = connect.connect(name, server).await?;
                    relay(client, server, quirks, &seen).await
                });
            }
        });
        Self { port, commands }
    }

    /// Alle Befehle seit dem letzten Aufruf, ohne Kennzeichen.
    pub fn commands(&self) -> Vec<String> {
        std::mem::take(&mut self.commands.lock().unwrap())
    }
}

async fn relay(
    client: impl AsyncRead + AsyncWrite,
    server: impl AsyncRead + AsyncWrite,
    quirks: Quirks,
    seen: &Mutex<Vec<String>>,
) -> std::io::Result<()> {
    let (from_client, to_client) = tokio::io::split(client);
    let (from_server, mut to_server) = tokio::io::split(server);
    let to_client = &tokio::sync::Mutex::new(to_client);
    let commands = async {
        let mut lines = BufReader::new(from_client);
        while let Some(line) = read_line(&mut lines).await? {
            let (tag, command) = line.split_once(' ').unwrap_or((&line, ""));
            seen.lock().unwrap().push(command.to_owned());
            tokio::time::sleep(quirks.delay).await;
            if let Some(answer) = (quirks.answer)(command) {
                let answer = format!("{tag} {answer}\r\n");
                let mut to_client = to_client.lock().await;
                to_client.write_all(answer.as_bytes()).await?;
                to_client.flush().await?;
            } else {
                to_server
                    .write_all(format!("{line}\r\n").as_bytes())
                    .await?;
                to_server.flush().await?;
            }
        }
        Ok(())
    };
    let answers = async {
        let mut lines = BufReader::new(from_server);
        while let Some(line) = read_line(&mut lines).await? {
            if let Some(line) = (quirks.change)(line) {
                let mut to_client = to_client.lock().await;
                to_client
                    .write_all(format!("{line}\r\n").as_bytes())
                    .await?;
                // Erst schicken, wenn gerade nichts mehr kommt.
                if lines.buffer().is_empty() {
                    to_client.flush().await?;
                }
            }
        }
        Ok(())
    };
    tokio::select! {
        done = commands => done,
        done = answers => done,
    }
}

async fn read_line(lines: &mut (impl AsyncBufReadExt + Unpin)) -> std::io::Result<Option<String>> {
    let mut line = Vec::new();
    lines.read_until(b'\n', &mut line).await?;
    if line.is_empty() {
        return Ok(None);
    }
    let line = String::from_utf8(line).expect("Testmails sind in UTF-8");
    Ok(Some(line.trim_end_matches(['\r', '\n']).to_owned()))
}

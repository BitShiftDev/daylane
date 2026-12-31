//! Die Verbindung eines Postfachs. Sie bleibt zwischen den Abrufen bestehen und
//! wird neu aufgebaut, wenn der Server sie beendet hat.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::sync::{Mutex, MutexGuard};

use crate::auth::{AuthError, SecretStore, blocking};
use crate::smtp::Outgoing;

use super::{Capabilities, Command, Connection, Connector, ImapError, Reply, Server};

/// Länger unbenutzt gilt eine Verbindung als verloren. Nach dem Ruhezustand des
/// Rechners merkte Daylane sonst erst nach der ganzen Frist, dass niemand antwortet.
const IDLE: Duration = Duration::from_secs(3 * 60);

/// So lange versucht Daylane eine abgelehnte Anmeldung nicht noch einmal. Bei jedem
/// Abruf mit einem falschen Passwort zu kommen sperrt bei manchem Anbieter das Konto.
const REFUSED: Duration = Duration::from_secs(15 * 60);

/// Womit sich Daylane bei einem Postfach anmeldet. Das Passwort bleibt in `secrets`
/// und kommt von dort erst zu jeder Anmeldung.
#[derive(Clone)]
pub struct Access {
    pub connector: Connector,
    pub server: Server,
    pub user: String,
    /// Worüber das Konto sendet; `None`, wenn das nicht bekannt ist.
    pub outgoing: Option<Outgoing>,
    /// Unter dieser ID steht das Passwort in `secrets`.
    pub account_id: String,
    pub secrets: Arc<dyn SecretStore>,
}

impl Access {
    pub(super) async fn password(&self) -> Result<String, AuthError> {
        let (secrets, id) = (self.secrets.clone(), self.account_id.clone());
        blocking(move || secrets.load(&id))
            .await?
            .ok_or(AuthError::ReauthRequired)
    }

    async fn sign_in(&self) -> Result<Connection, ImapError> {
        let password = self.password().await?;
        self.connector
            .sign_in(&self.server, &self.user, &password)
            .await
    }
}

/// Kopien teilen sich die Verbindung; wer sie gerade nicht hat, wartet.
#[derive(Clone)]
pub(super) struct Line(Arc<Shared>);

struct Shared {
    access: Access,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    connection: Option<Connection>,
    /// Nach der Uhr und nicht nach `Instant`, das im Ruhezustand stehen bleibt.
    used: Option<SystemTime>,
    refused: Option<(SystemTime, String)>,
    received: Received,
}

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Was in einem Zeitraum von 24 Stunden vom Server kam. Danach beginnt der nächste.
#[derive(Default)]
struct Received {
    since: Option<SystemTime>,
    bytes: u64,
}

impl Received {
    fn add(&mut self, bytes: u64) {
        if !self.since.is_some_and(|since| within(since, DAY)) {
            self.since = Some(SystemTime::now());
            self.bytes = 0;
        }
        self.bytes += bytes;
    }

    fn today(&self) -> u64 {
        let is_current = self.since.is_some_and(|since| within(since, DAY));
        if is_current { self.bytes } else { 0 }
    }
}

/// Ob seit `at` höchstens `span` vergangen ist. Eine zurückgestellte Uhr zählt nicht.
fn within(at: SystemTime, span: Duration) -> bool {
    at.elapsed().is_ok_and(|passed| passed <= span)
}

impl Line {
    pub fn new(access: Access) -> Self {
        Self(Arc::new(Shared {
            access,
            state: Mutex::default(),
        }))
    }

    pub fn access(&self) -> &Access {
        &self.0.access
    }

    /// Belegt die Verbindung für zusammengehörende Befehle.
    pub async fn talk(&self) -> Talk<'_> {
        Talk {
            access: &self.0.access,
            state: self.0.state.lock().await,
        }
    }
}

pub(super) struct Talk<'a> {
    access: &'a Access,
    state: MutexGuard<'a, State>,
}

impl Talk<'_> {
    /// Der erste Befehl, passend zu dem, was der Server anbietet. Hat der die Verbindung
    /// inzwischen beendet, meldet sich Daylane neu an und schickt ihn noch einmal; er darf
    /// deshalb nichts ändern und nichts voraussetzen, etwa einen geöffneten Ordner.
    pub async fn start(
        &mut self,
        command: impl Fn(&Capabilities) -> Command,
    ) -> Result<Reply, ImapError> {
        if !self.state.used.is_some_and(|at| within(at, IDLE)) {
            self.state.connection = None;
        }
        if let Some(connection) = &self.state.connection {
            match self.ask(command(connection.capabilities())).await {
                Err(ImapError::Closed(_)) => {}
                result => return result,
            }
        }
        let command = command(self.sign_in().await?);
        self.ask(command).await
    }

    /// Ein weiterer Befehl auf derselben Verbindung.
    pub async fn ask(&mut self, command: Command) -> Result<Reply, ImapError> {
        // Bricht jemand das Warten ab, bleibt die Verbindung draußen: Die Antwort auf
        // diesen Befehl käme sonst als Antwort auf den nächsten an.
        let Some(mut connection) = self.state.connection.take() else {
            return Err(ImapError::Closed(String::new()));
        };
        let result = connection.command(command).await;
        self.state.received.add(connection.take_received());
        if !matches!(result, Err(ImapError::Closed(_) | ImapError::Unexpected(_))) {
            self.state.connection = Some(connection);
            self.state.used = Some(SystemTime::now());
        }
        result
    }

    /// Wie viele Bytes in den laufenden 24 Stunden vom Server kamen. Nach einem Neustart
    /// beginnt die Zählung von vorn.
    pub fn received_today(&self) -> u64 {
        self.state.received.today()
    }

    #[cfg(test)]
    pub fn count_as_received(&mut self, bytes: u64) {
        self.state.received.add(bytes);
    }

    /// Was der Server anbietet; vor dem ersten Befehl noch `None`.
    pub fn offered(&self) -> Option<&Capabilities> {
        Some(self.state.connection.as_ref()?.capabilities())
    }

    /// Ob der Server eine Erweiterung anbietet; vor dem ersten Befehl noch nicht bekannt.
    pub fn offers(&self, name: &str) -> bool {
        self.offered().is_some_and(|offered| offered.has(name))
    }

    async fn sign_in(&mut self) -> Result<&Capabilities, ImapError> {
        if let Some((at, text)) = &self.state.refused
            && within(*at, REFUSED)
        {
            return Err(ImapError::Credentials(text.clone()));
        }
        match self.access.sign_in().await {
            Ok(connection) => {
                self.state.refused = None;
                Ok(self.state.connection.insert(connection).capabilities())
            }
            Err(e) => {
                if let ImapError::Credentials(text) = &e {
                    self.state.refused = Some((SystemTime::now(), text.clone()));
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_received_counts_for_a_day() {
        let mut received = Received::default();
        assert_eq!(received.today(), 0);
        received.add(2);
        received.add(3);
        assert_eq!(received.today(), 5);
        received.since = Some(SystemTime::now() - DAY - Duration::from_secs(1));
        assert_eq!(received.today(), 0);
        received.add(4);
        assert_eq!(received.today(), 4);
    }
}

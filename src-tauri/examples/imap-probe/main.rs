//! Prüft, was ein Mailserver über IMAP kann, und liest dabei nur.
//!
//! ```text
//! cargo run --example imap-probe -- imap.example.org anna@example.org
//! ```
//!
//! Das Passwort fragt es ab und behält es nur, solange es läuft. Der Bericht geht
//! nach stdout, alles andere nach stderr; was darin steht, erklärt `probe.rs`.

mod probe;
#[cfg(test)]
#[path = "../../src/imap/test_server.rs"]
mod test_server;

use std::io::{IsTerminal, stdin};
use std::process::ExitCode;

use daylane_lib::imap::{Connector, ImapError, Server};
use probe::Account;

const USAGE: &str = "Aufruf: imap-probe <Server> <Benutzername> [Port]\n\
    Beispiel: imap-probe imap.example.org anna@example.org\n\
    Der Port ist ohne Angabe 993. Das Passwort wird danach abgefragt.";

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (host, user, port) = match &args[..] {
        [host, user] => (host, user, Some(Server::DEFAULT_PORT)),
        [host, user, port] => (host, user, port.parse().ok()),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let Some(port) = port else {
        eprintln!("Der Port muss eine Zahl sein.\n{USAGE}");
        return ExitCode::from(2);
    };
    match run(host, port, user).await {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn run(host: &str, port: u16, user: &str) -> Result<String, String> {
    let server = Server::new(host, port).map_err(|e| e.to_string())?;
    let connector = Connector::system().map_err(|e| e.to_string())?;
    let password = read_password().map_err(|e| format!("Passwort nicht lesbar: {e}"))?;
    eprintln!("Prüfe {host} … Das kann bei großen Postfächern eine Minute dauern.");
    let account = Account {
        connector,
        server,
        user: user.to_owned(),
        password,
    };
    probe::run(account).await.map_err(|e| match e {
        ImapError::Credentials(_) => format!(
            "{e}\n\nHäufige Gründe: IMAP ist beim Anbieter noch ausgeschaltet (GMX, WEB.DE), \
             oder er verlangt ein eigenes Passwort für Mailprogramme (Gmail, iCloud, sonst bei \
             Zwei-Faktor-Anmeldung)."
        ),
        e => e.to_string(),
    })
}

fn read_password() -> std::io::Result<String> {
    if stdin().is_terminal() {
        return rpassword::prompt_password("Passwort (bleibt unsichtbar): ");
    }
    let mut line = String::new();
    stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

//! Ein echter Mailserver für Tests: Dovecot auf einem freien Port, mit eigenem
//! Zertifikat und Postfach in einem Ordner, den es nur für diesen Test gibt.
//!
//! Ohne Dovecot 2.3 überspringen sich die Tests, in der CI (`CI` gesetzt)
//! scheitern sie dann. Das Prüfprogramm bindet diese Datei für seine Tests
//! ebenfalls ein; sie benutzt deshalb nichts aus `crate`.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use tokio_rustls::rustls::RootCertStore;
use tokio_rustls::rustls::pki_types::CertificateDer;
use tokio_rustls::rustls::pki_types::pem::PemObject;

pub const USER: &str = "anna@example.org";

pub struct TestServer {
    dir: PathBuf,
    process: Child,
    password: String,
    pub port: u16,
}

impl TestServer {
    /// `None`, wenn es hier keinen passenden Dovecot gibt.
    pub fn start() -> Option<Self> {
        Self::start_with("")
    }

    /// `settings` kommt ans Ende der Konfiguration, etwa um Erweiterungen abzuschalten.
    pub fn start_with(settings: &str) -> Option<Self> {
        let Some(dovecot) = find_dovecot() else {
            assert!(
                std::env::var_os("CI").is_none(),
                "In der CI fehlt Dovecot 2.3 (Paket dovecot-imapd)"
            );
            eprintln!("Übersprungen: Dovecot 2.3 fehlt (Paket dovecot-imapd)");
            return None;
        };
        let dir = new_dir();
        create_certificate(&dir);
        let port = TcpListener::bind(("127.0.0.1", 0))
            .and_then(|listener| listener.local_addr())
            .expect("freier Port")
            .port();
        let config = dir.join("dovecot.conf");
        let user = account();
        fs::write(&config, configuration(&dir, port, &user) + settings).unwrap();
        let password = random_password();
        fs::write(
            dir.join("users"),
            format!("{USER}:{{PLAIN}}{password}:::::\n"),
        )
        .unwrap();
        fs::create_dir_all(dir.join("mail")).unwrap();
        if user != current_user() {
            run(Command::new("chown").arg("-R").arg(&user).arg(&dir));
        }
        let process = Command::new(dovecot)
            .arg("-F")
            .arg("-c")
            .arg(&config)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Dovecot starten");
        let mut server = Self {
            dir,
            process,
            password,
            port,
        };
        server.wait_until_ready();
        Some(server)
    }

    /// Das Passwort zu [`USER`], für jeden Server ein anderes.
    pub fn password(&self) -> &str {
        &self.password
    }

    /// Ein Passwort, das der Server ablehnt. Fest im Code hielte es CodeQL für ein echtes.
    #[allow(dead_code, reason = "das Prüfprogramm braucht es nicht")]
    pub fn wrong_password(&self) -> &str {
        &self.password()[1..]
    }

    /// Die Stelle, die das Zertifikat des Servers ausgestellt hat: er selbst.
    pub fn roots(&self) -> RootCertStore {
        let mut roots = RootCertStore::empty();
        let certificate = CertificateDer::from_pem_file(self.dir.join("cert.pem")).unwrap();
        roots.add(certificate).unwrap();
        roots
    }

    /// Dateien mit Zertifikat und Schlüssel, für einen Stellvertreter vor diesem Server.
    #[allow(dead_code, reason = "das Prüfprogramm braucht es nicht")]
    pub fn certificate(&self) -> (PathBuf, PathBuf) {
        (self.dir.join("cert.pem"), self.dir.join("key.pem"))
    }

    /// Legt eine Mail in den Ordner (`""` ist der Posteingang), ungelesen und noch
    /// von keinem Programm gesehen.
    pub fn deliver(&self, folder: &str, mail: &str) {
        self.store(folder, "new", "", SystemTime::now(), [mail.to_owned()]);
    }

    /// Wie [`Self::deliver`], aber schon vor einer Stunde angekommen. Die Eingangszeit hat nur
    /// Sekunden; so steht die Mail sicher vor einer, die der Test gleich danach anlegt.
    #[allow(dead_code, reason = "das Prüfprogramm braucht es nicht")]
    pub fn deliver_an_hour_ago(&self, folder: &str, mail: &str) {
        let received = SystemTime::now() - Duration::from_secs(3600);
        self.store(folder, "new", "", received, [mail.to_owned()]);
    }

    /// Legt Mails in den Ordner, die schon ein anderes Programm gelesen hat.
    #[allow(dead_code, reason = "das Prüfprogramm braucht es nicht")]
    pub fn fill(&self, folder: &str, mails: impl IntoIterator<Item = String>) {
        self.store(folder, "cur", ":2,S", SystemTime::now(), mails);
    }

    fn store(
        &self,
        folder: &str,
        part: &str,
        flags: &str,
        received: SystemTime,
        mails: impl IntoIterator<Item = String>,
    ) {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let maildir = self.maildir(folder);
        for part in ["new", "cur", "tmp"] {
            fs::create_dir_all(maildir.join(part)).unwrap();
        }
        for mail in mails {
            let n = COUNT.fetch_add(1, Ordering::Relaxed);
            // Gut verstreut, sonst sucht Dovecot bei vielen Mails in langen Ketten.
            let unique = u64::from(n).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let name = format!("{}.{unique:016x}.test{flags}", 1_700_000_000 + n);
            let path = maildir.join(part).join(name);
            fs::write(&path, mail.replace('\n', "\r\n")).unwrap();
            // Dovecot nimmt die Änderungszeit der Datei als Eingangszeit.
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(received).unwrap();
        }
        let user = account();
        if user != current_user() {
            run(Command::new("chown")
                .arg("-R")
                .arg(&user)
                .arg(self.dir.join("mail")));
        }
    }

    /// Mails, die noch kein Programm gesehen hat. Ein Zugriff, der etwas ändern darf,
    /// holt sie dort weg.
    pub fn untouched(&self, folder: &str) -> usize {
        fs::read_dir(self.maildir(folder).join("new"))
            .unwrap()
            .count()
    }

    /// Beendet alle Verbindungen, wie es Server nach einer Weile von sich aus tun.
    #[allow(dead_code, reason = "das Prüfprogramm braucht es nicht")]
    pub fn hang_up(&self) {
        let master = self.process.id().to_string();
        run(Command::new("pkill").args(["-P", &master, "-x", "imap"]));
    }

    pub fn stop(&mut self) {
        // Mit SIGTERM nimmt Dovecot seine Hilfsprozesse mit, mit `kill()` blieben sie übrig.
        let _ = Command::new("kill")
            .arg(self.process.id().to_string())
            .status();
        let _ = self.process.wait();
    }

    fn maildir(&self, folder: &str) -> PathBuf {
        let root = self.dir.join("mail").join(USER);
        if folder.is_empty() {
            root
        } else {
            root.join(format!(".{folder}"))
        }
    }

    fn wait_until_ready(&mut self) {
        let start = Instant::now();
        while std::net::TcpStream::connect(("127.0.0.1", self.port)).is_err() {
            let ended = self.process.try_wait().unwrap();
            if ended.is_some() || start.elapsed() > Duration::from_secs(20) {
                let log = fs::read_to_string(self.dir.join("log")).unwrap_or_default();
                panic!("Dovecot startet nicht ({ended:?}):\n{log}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if matches!(self.process.try_wait(), Ok(None)) {
            self.stop();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn configuration(dir: &Path, port: u16, user: &str) -> String {
    let dir = dir.display();
    format!(
        r#"
base_dir = {dir}/run
log_path = {dir}/log
protocols = imap
listen = 127.0.0.1
ssl = required
ssl_cert = <{dir}/cert.pem
ssl_key = <{dir}/key.pem
default_internal_user = {user}
default_internal_group = {group}
default_login_user = {user}
first_valid_uid = 1
mail_location = maildir:{dir}/mail/%u
auth_mechanisms = plain login
auth_failure_delay = 0
service anvil {{
  chroot =
}}
service imap-login {{
  chroot =
  inet_listener imap {{
    port = 0
  }}
  inet_listener imaps {{
    port = {port}
    ssl = yes
  }}
}}
passdb {{
  driver = passwd-file
  args = {dir}/users
}}
userdb {{
  driver = static
  args = uid={user} gid={group} home={dir}/mail/%u
}}
namespace inbox {{
  inbox = yes
  mailbox Drafts {{
    special_use = \Drafts
    auto = create
  }}
  mailbox Sent {{
    special_use = \Sent
    auto = create
  }}
  mailbox Trash {{
    special_use = \Trash
    auto = create
  }}
  mailbox Entw&APw-rfe {{
    auto = create
  }}
}}
"#,
        group = output(Command::new("id").arg("-gn").arg(user)),
    )
}

/// Mit allem, woran eine Anmeldung scheitern kann: Umlaut, `"`, `\` und Leerzeichen.
fn random_password() -> String {
    let number = getrandom::u64().expect("Zufall vom System");
    format!(r#"ge"h \ ü{number:016x}"#)
}

/// Dovecot bedient keine Postfächer von root; dafür bringt das Paket einen Benutzer mit.
fn account() -> String {
    let user = current_user();
    if user == "root" {
        "dovecot".to_owned()
    } else {
        user
    }
}

fn current_user() -> String {
    output(Command::new("id").arg("-un"))
}

fn find_dovecot() -> Option<PathBuf> {
    // `/usr/sbin` steht nicht bei jedem im Suchpfad.
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let program = std::env::split_paths(&paths)
        .chain([PathBuf::from("/usr/sbin")])
        .map(|dir| dir.join("dovecot"))
        .find(|program| program.is_file())?;
    // 2.4 schreibt die Konfiguration anders.
    output(Command::new(&program).arg("--version"))
        .starts_with("2.3.")
        .then_some(program)
}

fn new_dir() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    // Kurz halten: Dovecot legt hier Sockets an, und deren Pfad ist begrenzt.
    let dir = std::env::temp_dir().join(format!("dl-imap-{}-{n}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Dovecot hängt selbst von OpenSSL ab, das Programm ist also da.
fn create_certificate(dir: &Path) {
    run(Command::new("openssl")
        .args(["req", "-x509", "-newkey", "ec", "-pkeyopt"])
        .args(["ec_paramgen_curve:prime256v1", "-nodes", "-days", "2"])
        .args(["-subj", "/CN=localhost"])
        .args(["-addext", "subjectAltName=DNS:localhost"])
        // Ein Zertifikat, das ausstellen darf, gilt sonst nicht als das eines Servers.
        .args(["-addext", "basicConstraints=critical,CA:FALSE"])
        .arg("-keyout")
        .arg(dir.join("key.pem"))
        .arg("-out")
        .arg(dir.join("cert.pem")));
}

fn run(command: &mut Command) {
    let result = command.output().expect("Programm starten");
    assert!(
        result.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn output(command: &mut Command) -> String {
    let result = command.output().expect("Programm starten");
    String::from_utf8_lossy(&result.stdout).trim().to_owned()
}

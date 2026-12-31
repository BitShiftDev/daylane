//! Ein Konto über IMAP neben zwei bei Microsoft: anlegen, neu starten, Passwort
//! erneuern, abmelden. Der Mailserver ist ein echter Dovecot (`imap::test_server`), der
//! zum Senden ein nachgebauter (`smtp::test_server`).

use std::sync::OnceLock;

use wiremock::ResponseTemplate;

use super::accounts_tests::{Pair, app_state, keyring, snapshot};
use super::*;
use crate::auth::SecretStore;
use crate::imap::Connector;
use crate::imap::test_server::{TestServer, USER};
use crate::model::{Encryption, MailAction, OutgoingServer};
use crate::provider::{MailProvider, Provider};
use crate::smtp::test_server::{FakeSmtp, Manners};
use crate::sync::mail_ops;

pub(super) struct Setup {
    pub(super) pair: Pair,
    server: TestServer,
    smtp: FakeSmtp,
    /// Je Test eine andere, denn der Schlüsselbund gilt für alle zugleich.
    address: String,
}

impl Setup {
    /// `None` ohne Dovecot.
    pub(super) async fn new(test: &str) -> Option<Self> {
        Self::with(test, "").await
    }

    /// `settings` für den Mailserver, siehe `TestServer::start_with`.
    async fn with(test: &str, settings: &str) -> Option<Self> {
        let server = TestServer::start_with(settings)?;
        let mut pair = Pair::new(test, |_, _| ResponseTemplate::new(500)).await;
        pair.state.connector = connector(&server);
        let smtp = FakeSmtp::start(&server, Manners::default()).await;
        Some(Self {
            pair,
            smtp,
            server,
            address: format!("{test}@example.org"),
        })
    }

    pub(super) fn state(&self) -> &AppState {
        &self.pair.state
    }

    /// Auf dem Weg von „localhost“, damit das Zertifikat passt.
    fn mail_server(&self) -> MailServer {
        MailServer {
            host: "localhost".into(),
            port: self.server.port,
            user: USER.into(),
        }
    }

    /// Ohne eigenen Benutzernamen: Dann gilt der zum Lesen.
    fn outgoing_server(&self) -> OutgoingServer {
        OutgoingServer {
            host: "localhost".into(),
            port: self.smtp.port,
            encryption: Encryption::Tls,
            user: " ".into(),
        }
    }

    async fn try_add(&self, password: &str) -> CommandResult<String> {
        self.try_add_sending(password, &self.outgoing_server())
            .await
    }

    async fn try_add_sending(
        &self,
        password: &str,
        outgoing: &OutgoingServer,
    ) -> CommandResult<String> {
        let server = self.mail_server();
        let state = self.state();
        let added = state.add_imap_account(&self.address, "", password.into(), &server, outgoing);
        let added = added.await;
        added.map(|(id, _)| id)
    }

    async fn stored_outgoing(&self, id: &str) -> Option<OutgoingServer> {
        let accounts = db::list_accounts(&self.state().db).await.unwrap();
        let account = accounts.into_iter().find(|a| a.account.id == id).unwrap();
        account.outgoing_server
    }

    pub(super) async fn add(&self) -> String {
        self.try_add(self.server.password()).await.unwrap()
    }

    /// Dieselbe Datenbank und derselbe Schlüsselbund, sonst alles neu.
    pub(super) async fn restart(&mut self) {
        let mut state = app_state(&self.pair.server, self.pair.state.db.clone()).await;
        // Hat das Konto schon einen Zugang, dann mit den Zertifikaten des Systems.
        state.connector = connector(&self.server);
        state.accounts = crate::accounts::Accounts::default();
        state.restore_accounts().await.unwrap();
        self.pair.state = state;
    }
}

fn connector(server: &TestServer) -> OnceLock<Connector> {
    OnceLock::from(Connector::trusting(server.roots()).unwrap())
}

fn mail(n: u32) -> String {
    format!(
        "From: Bernd <bernd@example.org>\nTo: {USER}\nSubject: Mail {n}\n\
         Message-ID: <{n}@example.org>\nDate: Fri, 25 Dec 2026 10:00:00 +0100\n\nText {n}\n"
    )
}

async fn inbox(state: &AppState, id: &str) -> Vec<Message> {
    let inbox = db::well_known_folder(&state.db, id, "inbox").await.unwrap();
    db::list_messages(&state.db, id, &inbox.unwrap(), 100)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_mail_account_joins_and_survives_a_restart() {
    let Some(mut setup) = Setup::new("imap-dazu").await else {
        return;
    };
    for n in 1..=3 {
        setup.server.deliver("", &mail(n));
    }
    let (a, b) = (setup.pair.a.clone(), setup.pair.b.clone());
    let before = snapshot(&setup.state().db, &a).await;

    let server = setup.mail_server();
    let outgoing = setup.outgoing_server();
    let password = setup.server.password().to_owned();
    let typed = format!(" {} ", setup.address.to_uppercase());
    let (id, added) = setup
        .state()
        .add_imap_account(
            &typed,
            " Anna\nBerger ",
            password.clone(),
            &server,
            &outgoing,
        )
        .await
        .unwrap();
    let account = added.expect("neu dazugekommen");
    assert!(id.starts_with("imap-") && !id.contains("dazu"), "{id}");
    let profile = setup.state().profile(&id).await.unwrap();
    assert_eq!(profile.email, setup.address);
    assert_eq!(profile.display_name.as_deref(), Some("Anna Berger"));
    assert_eq!(account.mail_server(), Some(server.clone()));
    let stored = setup.stored_outgoing(&id).await.unwrap();
    assert_eq!((stored.port, &*stored.user), (setup.smtp.port, USER));

    // Weder Kalender noch Kontakte, und nichts, was bei Microsoft liegt.
    let only_mail = Capabilities {
        changes_mail: true,
        ..Capabilities::default()
    };
    assert_eq!(account.capabilities(), only_mail);
    let client = account.client().unwrap();
    assert!(client.calendar().is_none() && client.contacts().is_none());
    assert!(account.microsoft_session().is_err() && account.registration().is_none());
    let with_microsoft = setup.pair.account(&a);
    assert!(with_microsoft.imap_session().is_err() && with_microsoft.mail_server().is_none());

    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 3);
    assert_eq!(inbox(setup.state(), &id).await.len(), 3);

    // Das Passwort steht nur im Schlüsselbund.
    assert_eq!(keyring().load(&id).unwrap().as_deref(), Some(&*password));
    let stored = snapshot(&setup.state().db, &id).await;
    assert!(!format!("{stored:?}").contains(&password));

    // Dasselbe Postfach noch einmal ist dasselbe Konto, jetzt unter anderem Namen.
    let again = setup
        .state()
        .add_imap_account(&setup.address, "Anna Sommer", password, &server, &outgoing)
        .await;
    let (same, added) = again.unwrap();
    assert!(same == id && added.is_none());
    let renamed = setup.state().profile(&id).await.unwrap();
    assert_eq!(renamed.display_name.as_deref(), Some("Anna Sommer"));

    setup.restart().await;
    let accounts = setup.state().accounts.all();
    let ids: Vec<_> = accounts.iter().map(|a| a.id()).collect();
    assert_eq!(ids, [&a, &b, &id]);
    let account = setup.pair.account(&id);
    assert_eq!(account.mail_server(), Some(server));
    let sync = account.sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 0);
    let restarted = snapshot(&setup.state().db, &id).await;
    for table in ["message", "imap_message", "mail_folder", "imap_folder"] {
        assert_eq!(restarted[table], stored[table], "{table}");
    }
    assert_eq!(snapshot(&setup.state().db, &a).await, before);
    setup.pair.close().await;
}

#[tokio::test]
async fn what_the_server_refuses_leaves_nothing_behind() {
    let Some(setup) = Setup::new("imap-abgelehnt").await else {
        return;
    };
    let state = setup.state();
    let password = setup.server.password();
    let error = setup
        .try_add(setup.server.wrong_password())
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Denied, "{error:?}");

    // Hier hört niemand: Das liegt nicht am Passwort.
    let nobody = MailServer {
        port: 1,
        ..setup.mail_server()
    };
    let unreachable = state
        .add_imap_account(USER, "", password.into(), &nobody, &setup.outgoing_server())
        .await;
    assert_eq!(unreachable.err().unwrap().kind, ErrorKind::Other);

    let no_user = MailServer {
        user: " ".into(),
        ..setup.mail_server()
    };
    let no_host = MailServer {
        host: "kein server".into(),
        ..setup.mail_server()
    };
    for (address, password, server) in [
        ("anna", password.to_owned(), setup.mail_server()),
        (USER, String::new(), setup.mail_server()),
        (USER, password.to_owned(), no_user),
        (USER, password.to_owned(), no_host),
    ] {
        let outgoing = setup.outgoing_server();
        let added = state.add_imap_account(address, "", password, &server, &outgoing);
        assert_eq!(added.await.err().unwrap().kind, ErrorKind::Invalid);
    }
    assert_eq!(db::list_accounts(&state.db).await.unwrap().len(), 2);
    assert_eq!(state.accounts.all().len(), 2);
    setup.pair.close().await;
}

#[tokio::test]
async fn both_servers_must_accept_the_account() {
    let Some(setup) = Setup::new("imap-senden").await else {
        return;
    };
    let password = setup.server.password();
    let refuses = |line: &str| line.starts_with("AUTH").then_some("535 5.7.8 Nein");
    setup.smtp.answer(refuses);
    let error = setup.try_add(password).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Denied, "{error:?}");
    assert!(error.message.contains("zum Senden"), "{error:?}");

    setup.smtp.answer(|_| None);
    let nobody = OutgoingServer {
        port: 1,
        ..setup.outgoing_server()
    };
    let error = setup.try_add_sending(password, &nobody).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Other, "{error:?}");
    assert!(
        error.message.starts_with("Server zum Senden: "),
        "{error:?}"
    );
    let no_host = OutgoingServer {
        host: String::new(),
        ..nobody
    };
    let error = setup.try_add_sending(password, &no_host).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Invalid, "{error:?}");
    let accounts = db::list_accounts(&setup.state().db).await.unwrap();
    assert_eq!(accounts.len(), 2);

    // Ein Konto von früher kennt noch keinen; noch einmal hinzugefügt, bekommt es ihn.
    let id = setup.add().await;
    sqlx::query("UPDATE imap_account SET smtp_host = NULL, smtp_port = NULL")
        .execute(&setup.state().db)
        .await
        .unwrap();
    assert_eq!(setup.stored_outgoing(&id).await, None);
    assert_eq!(setup.add().await, id);
    assert!(setup.stored_outgoing(&id).await.is_some());
    setup.pair.close().await;
}

#[tokio::test]
async fn a_new_password_replaces_the_old_one() {
    let Some(mut setup) = Setup::new("imap-passwort").await else {
        return;
    };
    setup.server.deliver("", &mail(1));
    let id = setup.add().await;
    // Auf dem Server gilt inzwischen ein anderes.
    keyring().save(&id, "veraltet").unwrap();
    setup.restart().await;
    let account = setup.pair.account(&id);
    let error = account.sync_mail_now().await.err().unwrap();
    assert_eq!(error.kind, ErrorKind::ReauthRequired, "{error:?}");

    let state = setup.state();
    let refused = state.renew_imap_password(&id, "falsch".into()).await;
    assert_eq!(refused.unwrap_err().kind, ErrorKind::Denied);
    assert_eq!(keyring().load(&id).unwrap().as_deref(), Some("veraltet"));

    let password = setup.server.password().to_owned();
    state.renew_imap_password(&id, password).await.unwrap();
    account.sync_mail_now().await.unwrap();
    assert_eq!(inbox(state, &id).await.len(), 1);

    let microsoft = state.renew_imap_password(&setup.pair.a, "x".into()).await;
    assert!(microsoft.is_err());
    setup.pair.close().await;
}

#[tokio::test]
async fn signing_out_forgets_password_and_mails() {
    let Some(setup) = Setup::new("imap-abmelden").await else {
        return;
    };
    let state = setup.state();
    setup.server.deliver("", &mail(1));
    let id = setup.add().await;
    let account = setup.pair.account(&id);
    account.sync_mail_now().await.unwrap();
    let others = snapshot(&state.db, &setup.pair.a).await;

    state.dismiss(&id).await.unwrap();
    assert_eq!(keyring().load(&id).unwrap(), None);
    let left = snapshot(&state.db, &id).await;
    assert!(left.values().all(Vec::is_empty), "{left:?}");
    assert_eq!(snapshot(&state.db, &setup.pair.a).await, others);
    assert_eq!(
        account.sync_mail_now().await.err().unwrap().kind,
        ErrorKind::SignedOut
    );

    // Kommt es wieder dazu, beginnt es von vorn, unter derselben ID.
    assert_eq!(setup.add().await, id);
    let sync = setup.pair.account(&id).sync_mail_now().await.unwrap();
    assert_eq!(sync.summary.messages_changed, 1);
    setup.pair.close().await;
}

#[tokio::test]
async fn a_missing_trash_is_created_before_deleting() {
    let none = "namespace inbox {\n  mailbox Trash {\n    auto = no\n    special_use =\n  }\n}\n";
    let Some(setup) = Setup::with("imap-papierkorb", none).await else {
        return;
    };
    let state = setup.state();
    setup.server.deliver("", &mail(1));
    let id = setup.add().await;
    let account = setup.pair.account(&id);
    account.sync_mail_now().await.unwrap();
    let trash = || db::well_known_folder(&state.db, &id, "deleteditems");
    assert_eq!(trash().await.unwrap(), None);

    assert!(account.ensure_trash().await.unwrap());
    let trash_id = trash().await.unwrap().expect("angelegt");
    // Beim zweiten Mal ist er da.
    assert!(!account.ensure_trash().await.unwrap());
    let on_server = account.client().unwrap();
    let on_server = on_server.well_known_folder_id("deleteditems").await;
    assert_eq!(on_server.unwrap(), Some(trash_id.clone()));

    let mails = inbox(state, &id).await;
    mail_ops::queue_action(&state.db, &id, &mails, &MailAction::Delete, || "op".into())
        .await
        .unwrap();
    assert_eq!(inbox(state, &id).await.len(), 0);

    // Bei Microsoft gibt es ihn immer; dort fragt niemand nach.
    let microsoft = setup.pair.account(&setup.pair.a);
    assert!(!microsoft.ensure_trash().await.unwrap());
    setup.pair.close().await;
}

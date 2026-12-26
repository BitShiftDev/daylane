use super::proto::{AttributeValue, MailboxDatum, Response};
use super::test_server::{TestServer, USER};
use super::{Command, Connection, Connector, ImapError, Server, SignIn};
use crate::auth::AuthError;
use crate::provider::ProviderError;

const MAIL: &str = "From: Bernd <bernd@example.org>\nTo: anna@example.org\n\
    Subject: =?utf-8?q?Gr=C3=BC=C3=9Fe?=\nMessage-ID: <1@example.org>\n\
    Date: Fri, 25 Dec 2026 10:00:00 +0100\n\nHallo Anna\n";

fn address(server: &TestServer) -> Server {
    Server::new("localhost", server.port).unwrap()
}

async fn sign_in(server: &TestServer) -> Connection {
    Connector::trusting(server.roots())
        .unwrap()
        .sign_in(&address(server), USER, server.password())
        .await
        .unwrap()
}

async fn refused_sign_in(server: &TestServer, connector: Connector, password: &str) -> ImapError {
    connector
        .sign_in(&address(server), USER, password)
        .await
        .err()
        .expect("Anmeldung muss scheitern")
}

#[tokio::test]
async fn signs_in_with_any_password_and_reads_capabilities() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let connection = sign_in(&server).await;
    assert_eq!(connection.method(), SignIn::Plain);
    assert_eq!(connection.encryption(), Some("TLSv1_3"));
    // `MOVE` nennt Dovecot erst nach der Anmeldung.
    assert!(connection.capabilities().has("MOVE"));
    connection.sign_out().await;
}

#[tokio::test]
async fn wrong_password_is_not_a_network_problem() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let connector = Connector::trusting(server.roots()).unwrap();
    let error = refused_sign_in(&server, connector, "falsch").await;
    assert!(matches!(error, ImapError::Credentials(_)), "{error:?}");
    assert!(matches!(
        error.into(),
        ProviderError::Auth(AuthError::ReauthRequired)
    ));
}

#[tokio::test]
async fn refuses_a_certificate_the_system_does_not_know() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let connector = Connector::system().unwrap();
    let error = refused_sign_in(&server, connector, server.password()).await;
    assert!(matches!(error, ImapError::Certificate(_)), "{error:?}");
}

#[tokio::test]
async fn refuses_a_certificate_for_another_name() {
    let Some(server) = TestServer::start() else {
        return;
    };
    // Ausgestellt ist es für `localhost`, nicht für die Adresse.
    let address = Server::new("127.0.0.1", server.port).unwrap();
    let error = Connector::trusting(server.roots())
        .unwrap()
        .sign_in(&address, USER, server.password())
        .await
        .err()
        .unwrap();
    assert!(matches!(error, ImapError::Certificate(_)), "{error:?}");
}

#[tokio::test]
async fn nobody_listening_is_unreachable() {
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .unwrap()
        .port();
    let error = Connector::system()
        .unwrap()
        .sign_in(&Server::new("127.0.0.1", port).unwrap(), USER, "")
        .await
        .err()
        .unwrap();
    assert!(matches!(error, ImapError::Unreachable(_)), "{error:?}");
}

#[tokio::test]
async fn reads_a_mail_without_touching_it() {
    let Some(server) = TestServer::start() else {
        return;
    };
    server.deliver("", MAIL);
    let mut connection = sign_in(&server).await;
    let opened = connection
        .command(Command::new("EXAMINE").string("INBOX"))
        .await
        .unwrap();
    let exists = Response::MailboxData(MailboxDatum::Exists(1));
    assert!(opened.responses.contains(&exists));
    let command = Command::new("FETCH 1 (UID FLAGS BODYSTRUCTURE BODY.PEEK[1])");
    let reply = connection.command(command).await.unwrap();
    assert!(reply.unreadable.is_empty());
    let values = reply.fetched().next().unwrap();
    let text = values.iter().find_map(|v| match v {
        AttributeValue::BodySection { data, .. } => data.as_deref(),
        _ => None,
    });
    assert_eq!(text, Some(&b"Hallo Anna\r\n"[..]));
    assert_eq!(server.untouched(""), 1);
}

#[tokio::test]
async fn refusals_are_errors_and_leave_the_connection_usable() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let mut connection = sign_in(&server).await;
    let missing = Command::new("EXAMINE").string("Gibt es nicht");
    let error = connection.command(missing).await.unwrap_err();
    // Dovecot 2.3 nennt hier keinen Grund in Klammern.
    assert!(matches!(error, ImapError::Refused { .. }), "{error:?}");
    let nonsense = connection.command(Command::new("UNSINN")).await;
    assert!(matches!(nonsense, Err(ImapError::NotUnderstood(_))));
    connection.command(Command::new("NOOP")).await.unwrap();
}

#[tokio::test]
async fn searches_with_umlauts() {
    let Some(server) = TestServer::start() else {
        return;
    };
    server.deliver("", MAIL);
    let mut connection = sign_in(&server).await;
    let inbox = Command::new("EXAMINE").string("INBOX");
    connection.command(inbox).await.unwrap();
    let search = Command::new("UID SEARCH CHARSET UTF-8 SUBJECT").string("Grüße");
    let reply = connection.command(search).await.unwrap();
    let found = Response::MailboxData(MailboxDatum::Search(vec![1]));
    assert!(reply.responses.contains(&found), "{:?}", reply.responses);
}

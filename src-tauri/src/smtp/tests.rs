//! Das Gespräch zum Senden, gegen einen echten Server und gegen einen nachgebauten.

use super::test_server::{
    Accepted, END, FakeSmtp, HANG_UP, Manners, outgoing, relay_through_dovecot,
};
use super::{Connection, Outgoing, SmtpError, sign_in};
use crate::imap::test_server::{TestServer, USER};
use crate::imap::{Connector, ImapError};
use crate::model::Encryption;
use crate::provider::ProviderError;

/// Punkte am Anfang einer Zeile, auch einer allein, sind im Protokoll besonders.
const MAIL: &[u8] = b"Subject: Punkte\r\n\r\n.\r\n..zwei\r\n.eins\r\nEnde.\r\n";
const BERND: &str = "bernd@example.org";

fn connector(server: &TestServer) -> Connector {
    Connector::trusting(server.roots()).unwrap()
}

async fn connect(server: &TestServer, to: &Outgoing) -> Result<Connection, SmtpError> {
    sign_in(&connector(server), to, server.password()).await
}

async fn send(server: &TestServer, to: &Outgoing, mail: &[u8]) -> Result<(), SmtpError> {
    let mut connection = connect(server, to).await?;
    let recipients = [BERND.to_owned(), "cara@example.org".to_owned()];
    connection.begin(USER, &recipients, mail).await?;
    connection.transfer(mail).await?;
    connection.finish(mail).await
}

type Answer = fn(&str) -> Option<&'static str>;

/// Was der Server anbietet und wie er davon abweicht; wie Daylane sich zuletzt anmeldet.
type SignInCase = (&'static [&'static str], Answer, &'static str);

/// Verschickt eine Mail über einen nachgebauten Server.
async fn sent(server: &TestServer, manners: Manners) -> (FakeSmtp, Result<(), SmtpError>) {
    let fake = FakeSmtp::start(server, manners).await;
    let result = send(server, &fake.outgoing(), MAIL).await;
    (fake, result)
}

fn accepted() -> Accepted {
    Accepted {
        sender: USER.into(),
        recipients: vec![BERND.into(), "cara@example.org".into()],
        content: MAIL.into(),
    }
}

#[tokio::test]
async fn a_real_server_takes_the_mail_unchanged() {
    let relay = FakeSmtp::behind_dovecot().await;
    let Some((server, tls, starttls)) = relay_through_dovecot(&relay) else {
        return;
    };
    for to in [
        outgoing(tls, Encryption::Tls),
        outgoing(starttls, Encryption::StartTls),
    ] {
        send(&server, &to, MAIL).await.unwrap();
        let mail = relay.mails().pop().unwrap();
        // Davor setzt Dovecot nur seine eigene Zeile `Received`.
        assert!(mail.content.starts_with(b"Received: ") && mail.content.ends_with(MAIL));
        assert_eq!(
            (mail.sender, mail.recipients),
            (USER.into(), accepted().recipients)
        );

        let large = send(&server, &to, &b"x\r\n".repeat(100_000))
            .await
            .unwrap_err();
        assert!(
            matches!(
                large,
                SmtpError::TooLarge {
                    size: 300_000,
                    limit: Some(204_800)
                }
            ),
            "{large:?}"
        );
    }
    assert_eq!(relay.mails().len(), 2);
}

#[tokio::test]
async fn a_real_server_checks_the_password() {
    let relay = FakeSmtp::behind_dovecot().await;
    let Some((server, tls, _)) = relay_through_dovecot(&relay) else {
        return;
    };
    let to = outgoing(tls, Encryption::Tls);
    let error = sign_in(&connector(&server), &to, server.wrong_password())
        .await
        .err()
        .unwrap();
    assert!(matches!(error, SmtpError::Credentials(_)), "{error:?}");
}

#[tokio::test]
async fn a_large_mail_arrives_in_one_piece() {
    let relay = FakeSmtp::behind_dovecot().await;
    let Some((server, tls, _)) = relay_through_dovecot(&relay) else {
        return;
    };
    let lines: Vec<_> = (0..11_000).map(|n| format!(".{n} Zeile\r\n")).collect();
    let mail = lines.concat().into_bytes();
    assert!(mail.len() > 2 * 64 * 1024);
    send(&server, &outgoing(tls, Encryption::Tls), &mail)
        .await
        .unwrap();
    assert!(relay.mails()[0].content.ends_with(&mail));
}

#[tokio::test]
async fn an_open_connection_learns_nothing() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let (fake, result) = sent(
        &server,
        Manners {
            encryption: Some(Encryption::StartTls),
            ..Manners::default()
        },
    )
    .await;
    result.unwrap();
    assert_eq!(fake.mails(), [accepted()]);
    let commands = fake.commands();
    // Auch der Name des Rechners steht nicht darin.
    assert_eq!(commands[..2], ["EHLO [127.0.0.1]", "STARTTLS"]);

    for refuses in [
        // Bietet es nicht an, etwa weil jemand unterwegs die Zeile entfernt.
        (|c| c.starts_with("EHLO").then_some("250 Testserver")) as fn(&str) -> _,
        |c| (c == "STARTTLS").then_some("454 4.7.0 Gerade nicht"),
        // Schiebt eine Antwort nach, die danach als verschlüsselt gälte.
        |c| (c == "STARTTLS").then_some("220 Los\r\n250 Untergeschoben"),
    ] {
        let (fake, result) = sent(
            &server,
            Manners {
                encryption: Some(Encryption::StartTls),
                answer: refuses,
                ..Manners::default()
            },
        )
        .await;
        let error = result.unwrap_err();
        assert!(matches!(error, SmtpError::NoStartTls), "{error:?}");
        assert!(matches!(error.into(), ProviderError::Unavailable(_)));
        let commands = fake.commands();
        assert!(
            commands
                .iter()
                .all(|c| c.starts_with("EHLO") || c == "STARTTLS")
        );
    }
}

#[tokio::test]
async fn refuses_a_certificate_the_system_does_not_know() {
    let Some(server) = TestServer::start() else {
        return;
    };
    for encryption in [Encryption::Tls, Encryption::StartTls] {
        let manners = Manners {
            encryption: Some(encryption),
            ..Manners::default()
        };
        let fake = FakeSmtp::start(&server, manners).await;
        let system = Connector::system().unwrap();
        let error = sign_in(&system, &fake.outgoing(), server.password()).await;
        let error = error.err().unwrap();
        assert!(
            matches!(error, SmtpError::Connection(ImapError::Certificate(_))),
            "{error:?}"
        );
        assert!(!fake.commands().iter().any(|c| c.starts_with("AUTH")));
    }
}

#[tokio::test]
async fn signs_in_the_way_the_server_offers() {
    let Some(server) = TestServer::start() else {
        return;
    };
    // Nur LOGIN, PLAIN angeboten und nicht verstanden, und die alte Schreibweise.
    let cases: [SignInCase; 3] = [
        (&["AUTH LOGIN"], |_| None, "AUTH LOGIN"),
        (
            &["AUTH PLAIN LOGIN"],
            |c| {
                c.starts_with("AUTH PLAIN")
                    .then_some("504 5.5.4 Kenne ich nicht")
            },
            "AUTH LOGIN",
        ),
        (&["AUTH=PLAIN"], |_| None, "AUTH PLAIN"),
    ];
    for (offers, answer, last) in cases {
        let manners = Manners {
            offers,
            answer,
            ..Manners::default()
        };
        let (fake, result) = sent(&server, manners).await;
        result.unwrap();
        let commands = fake.commands();
        let mut sign_ins = commands.iter().filter(|c| c.starts_with("AUTH"));
        assert_eq!(sign_ins.next_back().unwrap(), last);
        // Ohne die Angabe `SIZE` darf Daylane die Größe nicht nennen.
        assert!(commands.contains(&format!("MAIL FROM:<{USER}>")));
    }
    let manners = Manners {
        offers: &["AUTH XOAUTH2"],
        ..Manners::default()
    };
    let (_, result) = sent(&server, manners).await;
    assert!(
        matches!(result, Err(SmtpError::NoPasswordSignIn)),
        "{result:?}"
    );
}

/// Wie die Outbox mit einer Antwort umgeht: `later` versucht es wieder, `never` nicht.
fn kind(error: SmtpError) -> &'static str {
    match error.into() {
        ProviderError::Rejected(_) | ProviderError::Unauthorized(_) => "never",
        ProviderError::Broken(_) | ProviderError::Unavailable(_) | ProviderError::Network(_) => {
            "later"
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn says_whether_trying_again_helps() {
    let Some(server) = TestServer::start() else {
        return;
    };
    // Antwort, Text im Fehler, ob ein neuer Versuch hilft, ob die Mail abgelehnt ist.
    let cases: [(Answer, &str, &str, bool); 9] = [
        (
            |c| c.starts_with("AUTH").then_some("535 5.7.8 Falsch"),
            "Passwort",
            "never",
            false,
        ),
        (
            |c| c.starts_with("AUTH").then_some("454 4.7.0 Später"),
            "Später",
            "later",
            true,
        ),
        (
            |c| c.starts_with("MAIL").then_some("550 5.7.1 Nicht deine"),
            "Nicht deine",
            "never",
            true,
        ),
        (
            |c| c.contains("cara").then_some("550 5.1.1 Unbekannt"),
            "cara@example.org",
            "never",
            true,
        ),
        (
            |c| c.contains("cara").then_some("450 4.2.0 Später"),
            "cara@example.org",
            "later",
            true,
        ),
        (
            |c| c.starts_with("MAIL").then_some("552 Zu viel"),
            "zu groß",
            "never",
            true,
        ),
        (
            |c| (c == END).then_some("552-5.3.4 Zu\r\n552 5.3.4 viel"),
            "zu groß",
            "never",
            true,
        ),
        (
            |c| (c == END).then_some("552 5.2.2 Voll"),
            "Voll",
            "never",
            true,
        ),
        (
            |c| (c == END).then_some("421 4.3.2 Bis gleich"),
            "Bis gleich",
            "later",
            true,
        ),
    ];
    for (answer, text, expected, is_refusal) in cases {
        let manners = Manners {
            answer,
            ..Manners::default()
        };
        let (fake, result) = sent(&server, manners).await;
        let error = result.unwrap_err();
        assert!(error.to_string().contains(text), "{error}");
        assert_eq!(error.is_refusal(), is_refusal, "{error}");
        assert_eq!(kind(error), expected, "{text}");
        assert!(fake.mails().is_empty());
    }
}

#[tokio::test]
async fn without_a_verdict_nothing_is_certain() {
    let Some(server) = TestServer::start() else {
        return;
    };
    let fake = FakeSmtp::start(&server, Manners::default()).await;
    let answers: [Answer; 3] = [
        |c| (c == END).then_some(HANG_UP),
        |c| (c == END).then_some("Hallo?"),
        |c| (c == END).then_some("354 Weiter"),
    ];
    for answer in answers {
        fake.answer(answer);
        let error = send(&server, &fake.outgoing(), MAIL).await.unwrap_err();
        assert!(!error.is_refusal(), "{error:?}");
    }
}

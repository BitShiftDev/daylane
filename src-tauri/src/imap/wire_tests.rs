//! Gegen vorgeschriebene Antworten: alles, was ein echter Server im Test nicht hergibt.

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use super::connection::{Capabilities, SignIn, capabilities, sign_in};
use super::proto::{AttributeValue, BodyStructure, MailboxDatum, Response, ResponseCode};
use super::wire::Wire;
use super::{Command, ImapError, Reply};
use crate::provider::ProviderError;
use crate::texts::tests_support::in_english;

/// Ein Server, der `answers` schickt und danach auflegt. Was er empfing, liefert `sent`.
fn scripted(answers: &[u8]) -> (Wire<DuplexStream>, DuplexStream) {
    let (client, mut server) = tokio::io::duplex(4 * 1024 * 1024);
    let written = futures_lite::future::block_on(server.write_all(answers));
    written.unwrap();
    (Wire::new(client), server)
}

async fn sent(wire: Wire<DuplexStream>, mut server: DuplexStream) -> String {
    drop(wire);
    let mut received = String::new();
    server.read_to_string(&mut received).await.unwrap();
    received
}

/// Die Antwort auf einen Befehl, zu dem der Server `untagged` schickt.
async fn reply_to(untagged: &[u8]) -> Reply {
    let answers = [untagged, b"D1 OK Fertig\r\n"].concat();
    let (mut wire, _server) = scripted(&answers);
    wire.command(Command::new("NOOP")).await.unwrap()
}

async fn error_for(answer: &str) -> ImapError {
    let (mut wire, _server) = scripted(answer.as_bytes());
    wire.command(Command::new("NOOP")).await.unwrap_err()
}

#[tokio::test]
async fn one_unreadable_answer_costs_neither_the_others_nor_the_connection() {
    let answers = b"* 1 FETCH (UID 7 FLAGS ())\r\n\
        * 2 FETCH (UID 8 BODYSTRUCTURE (\"mixed\" (\"name\" \"Geheim\") NIL NIL))\r\n\
        * 3 FETCH (UID 9 FLAGS (\\Seen))\r\n\
        D1 OK Fertig\r\n\
        D2 OK Fertig\r\n";
    let (mut wire, _server) = scripted(answers);
    let reply = wire.command(Command::new("NOOP")).await.unwrap();
    assert_eq!(reply.fetched().count(), 2);
    let [unreadable] = &reply.unreadable[..] else {
        panic!("{:?}", reply.unreadable);
    };
    assert_eq!(unreadable.uid(), Some(8));
    assert_eq!(
        unreadable.outline(),
        r#"* 2 FETCH (UID 8 BODYSTRUCTURE ("…" ("…" "…") NIL NIL))"#
    );
    wire.command(Command::new("NOOP")).await.unwrap();
}

#[tokio::test]
async fn outline_leaves_out_names_of_folders() {
    let reply = reply_to(b"* LIST () \"/\" Geheim (\"CHILDINFO\" (\"SUBSCRIBED\"))\r\n").await;
    assert_eq!(reply.unreadable[0].outline(), "* LIST …");
    assert_eq!(reply.unreadable[0].uid(), None);
}

#[tokio::test]
async fn literals_may_contain_anything() {
    let reply = reply_to(
        b"* 1 FETCH (BODY[1]<0> {20}\r\nD1 OK \"({5}\r\n\xfc\xff\r\n)\r\n UID 7)\r\n\
          * 2 FETCH (UID 8 BODY[1] {0}\r\n)\r\n",
    )
    .await;
    assert!(reply.unreadable.is_empty(), "{:?}", reply.unreadable);
    let first = reply.fetched().next().unwrap();
    assert!(matches!(
        &first[0],
        AttributeValue::BodySection { data: Some(data), .. }
            if data.as_ref() == b"D1 OK \"({5}\r\n\xfc\xff\r\n)\r\n"
    ));
    assert_eq!(first[1], AttributeValue::Uid(7));
}

#[tokio::test]
async fn a_text_ending_like_a_length_is_still_a_text() {
    let reply = reply_to(b"* OK Noch {5}\r\n* 3 EXISTS\r\n").await;
    let exists = Response::MailboxData(MailboxDatum::Exists(3));
    assert_eq!(reply.responses.last(), Some(&exists));
}

#[tokio::test]
async fn escapes_in_texts_are_resolved() {
    let reply = reply_to(
        b"* 1 FETCH (UID 7 ENVELOPE (NIL \"\\\"a\\\\b\\\" {5}\" NIL NIL NIL NIL NIL NIL NIL \"<1>\"))\r\n\
          * 2 FETCH (BODYSTRUCTURE (\"text\" \"plain\" (\"name\" \"a\\\"b\") NIL NIL \"7bit\" 1 1))\r\n\
          * LIST () \"\\\\\" \"a\\\"b\"\r\n",
    )
    .await;
    assert!(reply.unreadable.is_empty(), "{:?}", reply.unreadable);
    let mut mails = reply.fetched();
    let Some([_, AttributeValue::Envelope(envelope)]) = mails.next() else {
        panic!()
    };
    assert_eq!(envelope.subject.as_deref(), Some(&br#""a\b" {5}"#[..]));
    assert_eq!(envelope.message_id.as_deref(), Some(&b"<1>"[..]));
    let Some([AttributeValue::BodyStructure(BodyStructure::Text { common, .. })]) = mails.next()
    else {
        panic!()
    };
    assert_eq!(common.ty.params.as_ref().unwrap()[0].1, r#"a"b"#);
    let Some(Response::MailboxData(MailboxDatum::List(folder))) = reply.responses.last() else {
        panic!()
    };
    assert_eq!(folder.name, r#"a"b"#);
}

/// Daran stürzt `imap-proto` 0.17 ab.
#[tokio::test]
async fn answers_that_would_crash_the_parser_are_unreadable() {
    let nested = |depth: usize| {
        let part = "(\"text\" \"plain\" NIL NIL NIL \"7bit\" 1 1)";
        let open = "(".repeat(depth);
        let close = " \"mixed\")".repeat(depth);
        format!("* 1 FETCH (UID 7 BODYSTRUCTURE {open}{part}{close})\r\n")
    };
    for answer in [
        "* 1 FETCH (UID 7 INTERNALDATE NIL)\r\n",
        "* 1 FETCH (INTERNALDATE nil UID 7)\r\n",
        &nested(50_000),
    ] {
        let reply = reply_to(answer.as_bytes()).await;
        assert_eq!(reply.unreadable.len(), 1);
        assert_eq!(reply.unreadable[0].uid(), Some(7));
    }
    let reply = reply_to("* OK [ALERT]über\r\n".as_bytes()).await;
    assert_eq!(reply.unreadable.len(), 1);

    let reply = reply_to(nested(25).as_bytes()).await;
    assert!(reply.unreadable.is_empty());
}

#[tokio::test]
async fn long_lists_are_read_quickly() {
    let numbers: String = (1..=200_000).map(|n| format!(" {n}")).collect();
    let start = std::time::Instant::now();
    let reply = reply_to(format!("* SEARCH{numbers}\r\n").as_bytes()).await;
    assert!(matches!(
        &reply.responses[..],
        [Response::MailboxData(MailboxDatum::Search(found))] if found.len() == 200_000
    ));
    // Quadratisch dauerte es Minuten.
    assert!(start.elapsed().as_secs() < 10);
}

#[tokio::test]
async fn refusals_name_their_reason() {
    let error = error_for("D1 NO [NONEXISTENT] Unknown Mailbox\r\n").await;
    assert!(matches!(&error, ImapError::Refused { code, .. } if code == "NONEXISTENT"));
    assert!(matches!(error.into(), ProviderError::NotFound(_)));
    let error = error_for("D1 NO [INUSE] Later\r\n").await;
    assert!(matches!(error.into(), ProviderError::Unavailable(_)));
    let error = error_for("D1 NO [OVERQUOTA] Voll\r\n").await;
    assert!(matches!(error.into(), ProviderError::Rejected(_)));
    let error = error_for("D1 NO Nein\r\n").await;
    assert!(matches!(error.into(), ProviderError::Declined(_)));
    let error = error_for("D1 BAD Was?\r\n").await;
    assert!(matches!(error.into(), ProviderError::Broken(_)));
}

#[tokio::test]
async fn closed_connections_say_why_and_stay_closed() {
    let _english = in_english();
    let (mut wire, server) = scripted(b"* BYE Too many connections\r\n");
    drop(server);
    let error = wire.command(Command::new("NOOP")).await.unwrap_err();
    // Ob schon das Schreiben scheitert oder erst das Lesen, ist Zufall der Leitung.
    assert!(matches!(error, ImapError::Closed(_)), "{error:?}");
    let again = wire.command(Command::new("NOOP")).await.unwrap_err();
    assert!(matches!(again, ImapError::Closed(_)));
    assert!(matches!(again.into(), ProviderError::Network(_)));
}

#[tokio::test]
async fn an_abandoned_command_uses_up_the_connection() {
    let (mut wire, mut server) = scripted(b"* 3 EXISTS\r\n");
    let waiting = wire.command(Command::new("NOOP"));
    let gone = tokio::time::timeout(std::time::Duration::from_millis(20), waiting).await;
    assert!(gone.is_err());
    // Diese Antwort gehört zum ersten Befehl, nicht zum nächsten.
    server.write_all(b"D1 OK Fertig\r\n").await.unwrap();
    let next = wire.command(Command::new("NOOP")).await;
    assert!(matches!(next, Err(ImapError::Closed(_))));
}

#[tokio::test(start_paused = true)]
async fn a_silent_server_is_given_up() {
    let (mut wire, _server) = scripted(b"");
    let error = wire.command(Command::new("NOOP")).await.unwrap_err();
    assert!(matches!(error, ImapError::Closed(_)), "{error:?}");
}

#[tokio::test]
async fn announced_sizes_are_limited() {
    let error = error_for("* 1 FETCH (BODY[] {99999999999999999999999}\r\n").await;
    assert!(matches!(error, ImapError::Unexpected(_)), "{error:?}");
}

#[tokio::test]
async fn texts_travel_as_quotes_or_with_their_length() {
    let (mut wire, server) = scripted(b"+ Los\r\n+ Los\r\n+ Los\r\nD1 OK Fertig\r\n");
    let command = Command::new("X")
        .string(r#"a"b\c"#)
        .string("ü")
        .string("a\r\nb")
        .raw("(UID)")
        .literal(b"Mail\r\n".to_vec());
    wire.command(command).await.unwrap();
    assert_eq!(
        sent(wire, server).await,
        "D1 X \"a\\\"b\\\\c\" {2}\r\nü {4}\r\na\r\nb (UID) {6}\r\nMail\r\n\r\n"
    );
}

#[tokio::test]
async fn a_refused_length_ends_the_command() {
    let (mut wire, server) = scripted(b"D1 NO [TRYCREATE] Fehlt\r\nD2 OK Fertig\r\n");
    let error = wire.command(Command::new("X").string("ü")).await;
    assert!(matches!(error, Err(ImapError::Refused { .. })));
    wire.command(Command::new("NOOP")).await.unwrap();
    assert_eq!(sent(wire, server).await, "D1 X {2}\r\nD2 NOOP\r\n");
}

#[tokio::test]
async fn nobody_smuggles_a_second_command() {
    for command in [
        Command::new("NOOP\r\nD2 DELETE x"),
        Command::new("X").raw("1\r\nD2 DELETE x"),
        Command::new("X").string("a\0"),
        Command::new("X").literal(b"a\0".to_vec()),
    ] {
        let (mut wire, server) = scripted(b"");
        assert!(wire.command(command).await.is_err());
        assert_eq!(sent(wire, server).await, "");
    }
}

#[tokio::test]
async fn greeting_may_name_capabilities_or_refuse() {
    let (mut wire, _server) = scripted(b"* OK [CAPABILITY IMAP4rev1 auth=plain] Hallo\r\n");
    let code = wire.greeting().await.unwrap();
    let offered = capabilities(&mut wire, code).await.unwrap();
    assert!(offered.has("AUTH=PLAIN"));

    let (mut wire, _server) = scripted(b"* BYE Voll\r\n");
    let refused = wire.greeting().await;
    assert!(matches!(refused, Err(ImapError::Closed(text)) if text == "Voll"));

    let (mut wire, _server) = scripted(b"220 smtp.example.org ESMTP\r\n");
    let other = wire.greeting().await;
    assert!(matches!(other, Err(ImapError::Unexpected(_))));
}

#[tokio::test]
async fn capabilities_are_asked_for_when_missing() {
    // So begrüßt etwa Gmail.
    let (mut wire, server) = scripted(
        b"* OK Gimap ready\r\n* CAPABILITY IMAP4rev1 SASL-IR AUTH=PLAIN\r\nD1 OK Fertig\r\n",
    );
    let code = wire.greeting().await.unwrap();
    let offered = capabilities(&mut wire, code).await.unwrap();
    assert!(offered.has("SASL-IR"));
    assert_eq!(sent(wire, server).await, "D1 CAPABILITY\r\n");
}

/// Meldet `a` mit `b"c` an und gibt zurück, was hinausging.
async fn signed_in(
    offered: &str,
    answers: &str,
) -> (
    Result<(SignIn, Option<ResponseCode<'static>>), ImapError>,
    String,
) {
    let offered = format!("IMAP4rev1 {offered}");
    let offered = offered.trim_end();
    let greeting = format!("* OK [CAPABILITY {offered}] Hallo\r\n{answers}");
    let (mut wire, server) = scripted(greeting.as_bytes());
    let code = wire.greeting().await.unwrap();
    let offered: Capabilities = capabilities(&mut wire, code).await.unwrap();
    let result = sign_in(&mut wire, &offered, "a", "b\"c").await;
    (result, sent(wire, server).await)
}

#[tokio::test]
async fn chooses_the_sign_in_the_server_offers() {
    // `AGEAYiJj` ist Base64 für `\0a\0b"c`.
    let (result, sent) = signed_in("AUTH=PLAIN SASL-IR", "D1 OK Da\r\n").await;
    assert_eq!(result.unwrap().0, SignIn::Plain);
    assert_eq!(sent, "D1 AUTHENTICATE PLAIN AGEAYiJj\r\n");

    let (result, sent) = signed_in("AUTH=PLAIN", "+ \r\nD1 OK Da\r\n").await;
    assert_eq!(result.unwrap().0, SignIn::Plain);
    assert_eq!(sent, "D1 AUTHENTICATE PLAIN\r\nAGEAYiJj\r\n");

    let (result, sent) = signed_in("", "D1 OK Da\r\n").await;
    assert_eq!(result.unwrap().0, SignIn::Login);
    assert_eq!(sent, "D1 LOGIN \"a\" \"b\\\"c\"\r\n");

    let (result, _) = signed_in("AUTH=PLAIN SASL-IR", "D1 BAD Was?\r\nD2 OK Da\r\n").await;
    assert_eq!(result.unwrap().0, SignIn::Login);

    let (result, sent) = signed_in("LOGINDISABLED AUTH=XOAUTH2", "").await;
    assert!(matches!(result, Err(ImapError::NoPasswordSignIn)));
    assert_eq!(sent, "");
}

#[tokio::test]
async fn a_wrong_password_is_tried_only_once() {
    let refusal = "D1 NO [AUTHENTICATIONFAILED] Falsch\r\n";
    let (result, sent) = signed_in("AUTH=PLAIN SASL-IR", refusal).await;
    assert!(matches!(result, Err(ImapError::Credentials(_))));
    assert_eq!(sent.lines().count(), 1);

    // Überlastet ist nicht falsch: Sonst fragte Daylane nach einem neuen Passwort.
    let (result, _) = signed_in("", "D1 NO [UNAVAILABLE] Später\r\n").await;
    assert!(matches!(result, Err(ImapError::Refused { .. })));
}

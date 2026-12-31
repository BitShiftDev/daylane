//! Der Datenstrom: Befehle hinaus, Antworten herein.
//!
//! Wo eine Antwort endet, bestimmt dieses Modul selbst, erst danach liest
//! `imap-proto` den Inhalt. So kostet eine Antwort, die es nicht versteht, nur
//! diese eine Mail und nicht die Verbindung. Vorher fängt [`parse`] ab, woran
//! `imap-proto` 0.17 abstürzt; in Paketen beendet jeder Absturz die App.

use std::time::Duration;

use imap_proto::{AttributeValue, Response, ResponseCode};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::timeout;

use super::ImapError;
use crate::texts;

/// So lange darf der Server schweigen, während Daylane auf ihn wartet.
const SILENCE: Duration = Duration::from_secs(60);
/// Größte einzelne Antwort. Reicht für einen Anhang von 150 MB in Base64.
const MAX_RESPONSE: usize = 256 * 1024 * 1024;
/// So tief dürfen Klammern ineinander stehen. `BODYSTRUCTURE` folgt dem Aufbau
/// der Mail, den ihr Absender bestimmt, und `imap-proto` steigt ohne Grenze hinab,
/// bis der Stapel voll ist (im Debug-Build ab etwa 50, im Paket ab etwa 300).
const MAX_DEPTH: usize = 30;
/// So viele Zeichen einer Meldung des Servers kommen in einen Fehler.
const MAX_TEXT: usize = 300;

// ---------- Befehle ----------

/// Ein Befehl an den Server. Absichtlich ohne `Debug`: Darin kann das Passwort stehen.
pub struct Command {
    /// Was zusammen hinausgeht; vor jedem weiteren Stück wartet der Server erst mit „+“.
    pieces: Vec<Vec<u8>>,
    sendable: bool,
}

impl Command {
    /// `text` und die Stücke aus [`Self::raw`] gehen unverändert hinaus. Sie sind
    /// für feste Wörter und Zahlen da, alles andere gehört in [`Self::string`].
    pub fn new(text: &str) -> Self {
        Self {
            pieces: vec![text.as_bytes().to_vec()],
            sendable: is_plain(text),
        }
    }

    pub fn raw(mut self, text: &str) -> Self {
        self.sendable &= is_plain(text);
        self.push(b" ");
        self.push(text.as_bytes());
        self
    }

    /// Ein beliebiger Text: in Anführungszeichen, wenn das geht, sonst mit
    /// Längenangabe vorweg.
    pub fn string(mut self, text: &str) -> Self {
        self.push(b" ");
        if is_plain(text) {
            let quoted = text.replace('\\', "\\\\").replace('"', "\\\"");
            self.push(format!("\"{quoted}\"").as_bytes());
        } else {
            self.sendable &= !text.contains('\0');
            self.push(format!("{{{}}}\r\n", text.len()).as_bytes());
            self.pieces.push(text.as_bytes().to_vec());
        }
        self
    }

    /// Beliebige Daten mit Längenangabe vorweg, etwa eine ganze Mail.
    pub fn literal(mut self, content: Vec<u8>) -> Self {
        // In einem gewöhnlichen Literal erlaubt IMAP keine Nullzeichen.
        self.sendable &= !content.contains(&0);
        self.push(format!(" {{{}}}\r\n", content.len()).as_bytes());
        self.pieces.push(content);
        self
    }

    /// Eine Zeile, die der Server erst nach dem Befehl selbst erwartet.
    pub(super) fn answer(mut self, line: &str) -> Self {
        self.sendable &= is_plain(line);
        self.push(b"\r\n");
        self.pieces.push(line.as_bytes().to_vec());
        self
    }

    fn push(&mut self, bytes: &[u8]) {
        let last = self.pieces.last_mut().expect("beginnt mit einem Stück");
        last.extend_from_slice(bytes);
    }
}

/// Druckbares ASCII; nur das darf ohne Längenangabe in einem Befehl stehen.
fn is_plain(text: &str) -> bool {
    text.bytes().all(|b| (b' '..=b'~').contains(&b))
}

// ---------- Antworten ----------

/// Was der Server auf einen Befehl hin schickte, der gelang.
#[derive(Debug, Default)]
pub struct Reply {
    /// Alle Antworten in ihrer Reihenfolge, auch solche, die mit dem Befehl
    /// nichts zu tun haben, etwa zu gerade eingetroffenen Mails.
    pub responses: Vec<Response<'static>>,
    /// Antworten, die sich nicht lesen ließen. Wer etwas abgleicht, darf sie nicht
    /// übergehen: Die Mail gibt es, nur diese Angaben zu ihr fehlen.
    pub unreadable: Vec<Unreadable>,
    /// Die Angabe in eckigen Klammern am Ende, etwa `COPYUID`.
    pub code: Option<ResponseCode<'static>>,
}

impl Reply {
    /// Die Angaben je Mail aus den `FETCH`-Antworten.
    pub fn fetched(&self) -> impl Iterator<Item = &[AttributeValue<'static>]> {
        self.responses.iter().filter_map(|r| match r {
            Response::Fetch(_, values) => Some(values.as_slice()),
            _ => None,
        })
    }
}

/// Eine Antwort, die sich nicht lesen ließ.
pub struct Unreadable(Vec<u8>);

/// Ohne den Inhalt: Er kann aus einer Mail stammen.
impl std::fmt::Debug for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Unreadable").field(&self.outline()).finish()
    }
}

impl Unreadable {
    /// Die UID der Mail, um die es geht, falls die Antwort sie nennt.
    pub fn uid(&self) -> Option<u32> {
        let tokens = tokens(&self.0);
        let at = tokens.iter().position(|token| token.is_word(b"UID"))?;
        std::str::from_utf8(tokens.get(at + 1)?.word()?)
            .ok()?
            .parse()
            .ok()
    }

    /// Der Aufbau ohne Inhalt, um Abweichungen eines Servers weitergeben zu
    /// können: Aus jedem Text wird `"…"`, Namen von Ordnern fehlen ganz.
    pub fn outline(&self) -> String {
        let tokens = tokens(&self.0);
        let is_fetch = tokens.iter().take(3).any(|token| token.is_word(b"FETCH"));
        // Nur bei FETCH sind die Wörter außerhalb der Texte sicher Teil des Protokolls.
        let shown = if is_fetch { tokens.len() } else { 2 };
        let mut outline = String::new();
        for token in tokens.iter().take(shown) {
            match token {
                Token::Atom(atom) => outline.push_str(&String::from_utf8_lossy(atom)),
                Token::Text(_) => outline.push_str("\"…\""),
            }
        }
        if tokens.len() > shown {
            outline.push('…');
        }
        clip(outline.trim(), MAX_TEXT)
    }
}

/// Teile einer Antwort: Texte (in Anführungszeichen oder mit Längenangabe) und
/// was dazwischen steht, Wort für Wort samt dem Leerzeichen danach.
#[derive(Debug, PartialEq)]
enum Token<'a> {
    Atom(&'a [u8]),
    Text(Text<'a>),
}

#[derive(Debug, PartialEq)]
enum Text<'a> {
    /// Ohne die Anführungszeichen, aber noch mit `\` vor besonderen Zeichen.
    Quoted(&'a [u8]),
    Literal(&'a [u8]),
}

impl<'a> Token<'a> {
    /// Das Wort ohne Leerzeichen und ohne die Klammern darum.
    fn word(&self) -> Option<&'a [u8]> {
        let Token::Atom(atom) = self else { return None };
        let word = atom.trim_ascii();
        let word = word.strip_prefix(b"(").unwrap_or(word);
        let end = word.iter().position(|&b| b == b')').unwrap_or(word.len());
        Some(&word[..end])
    }

    fn is_word(&self, name: &[u8]) -> bool {
        self.word().is_some_and(|w| w.eq_ignore_ascii_case(name))
    }
}

fn tokens(frame: &[u8]) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = frame;
    while let Some(&first) = rest.first() {
        if first == b'"' {
            let mut end = 1;
            while end < rest.len() && rest[end] != b'"' {
                end += if rest[end] == b'\\' { 2 } else { 1 };
            }
            let end = end.min(rest.len());
            tokens.push(Token::Text(Text::Quoted(&rest[1..end])));
            rest = rest.get(end + 1..).unwrap_or_default();
            continue;
        }
        if first == b'{'
            && let Some(line_end) = rest.iter().position(|&b| b == b'\n')
            && let Some((0, length)) = literal_length(&rest[..=line_end])
        {
            let start = line_end + 1;
            let end = start.saturating_add(length).min(rest.len());
            tokens.push(Token::Text(Text::Literal(&rest[start..end])));
            rest = &rest[end..];
            continue;
        }
        // Das erste Zeichen gehört immer dazu, damit es weitergeht. Weiter als bis zum
        // Ende des Wortes darf die Suche nicht laufen: `SEARCH` nennt oft Zehntausende.
        let end = match rest
            .iter()
            .position(|&b| b == b' ' || b == b'"' || b == b'{')
        {
            Some(0) => 1,
            Some(at) if rest[at] == b' ' => at + 1,
            Some(at) => at,
            None => rest.len(),
        };
        tokens.push(Token::Atom(&rest[..end]));
        rest = &rest[end..];
    }
    tokens
}

/// Endet die Zeile mit `{123}`, folgen so viele Bytes, die zur Antwort gehören.
/// Nennt, wo die Angabe beginnt, und die Länge.
fn literal_length(line: &[u8]) -> Option<(usize, usize)> {
    let line = line.trim_ascii_end().strip_suffix(b"}")?;
    let open = line.iter().rposition(|&b| b == b'{')?;
    let digits = std::str::from_utf8(&line[open + 1..]).ok()?;
    let digits = digits.strip_suffix('+').unwrap_or(digits);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Eine Zahl, die nicht passt, ist auf jeden Fall zu groß.
    Some((open, digits.parse().unwrap_or(usize::MAX)))
}

/// Ob die Zeile mit freiem Text endet (`* OK …`, `A1 NO …`, `+ …`). Ein `{5}` am
/// Ende ist dann keine Längenangabe.
fn is_status(line: &[u8]) -> bool {
    let mut words = line.split(|&b| b == b' ');
    if words.next() == Some(b"+") {
        return true;
    }
    let word = words.next().unwrap_or_default().trim_ascii_end();
    [&b"OK"[..], b"NO", b"BAD", b"BYE", b"PREAUTH"]
        .iter()
        .any(|status| word.eq_ignore_ascii_case(status))
}

/// Liest eine vollständige Antwort. `None`, wenn `imap-proto` sie nicht versteht
/// oder daran abstürzen würde.
fn parse(frame: &[u8]) -> Option<Response<'static>> {
    if is_status(frame) {
        // Ohne Leerzeichen nach der Klammer schneidet imap-proto ein Byte vom Text ab,
        // auch mitten in einem Umlaut.
        let after_code = frame.iter().position(|&b| b == b']').map(|at| at + 1);
        if after_code.is_some_and(|at| frame.get(at).is_some_and(|b| !b.is_ascii())) {
            return None;
        }
        return parse_whole(frame);
    }
    let tokens = tokens(frame);
    let mut depth = 0_usize;
    for token in &tokens {
        let Token::Atom(atom) = token else { continue };
        for byte in *atom {
            match byte {
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth > MAX_DEPTH {
                return None;
            }
        }
    }
    let no_date = tokens
        .windows(2)
        .any(|pair| pair[0].is_word(b"INTERNALDATE") && pair[1].is_word(b"NIL"));
    if no_date {
        return None;
    }
    match without_escapes(&tokens) {
        Some(frame) => parse_whole(&frame),
        None => parse_whole(frame),
    }
}

fn parse_whole(frame: &[u8]) -> Option<Response<'static>> {
    match Response::parse(frame) {
        Ok(([], response)) => Some(response.into_owned()),
        _ => None,
    }
}

/// `imap-proto` lässt `\"` und `\\` in Texten stehen, und danach ist nicht mehr
/// zu erkennen, ob der Server sie so meinte. Solche Texte bekommen hier eine
/// Längenangabe, denn die kommt ohne `\` aus. `None`, wenn es keine gibt.
fn without_escapes(tokens: &[Token<'_>]) -> Option<Vec<u8>> {
    let is_escaped = |token: &Token<'_>| match token {
        // Ein einzelnes `\` ist das Trennzeichen mancher Server zwischen Ordnern; dort
        // erwartet imap-proto Anführungszeichen.
        Token::Text(Text::Quoted(text)) => text.contains(&b'\\') && *text != b"\\\\",
        _ => false,
    };
    if !tokens.iter().any(is_escaped) {
        return None;
    }
    let mut frame = Vec::new();
    for token in tokens {
        match token {
            Token::Atom(atom) => frame.extend_from_slice(atom),
            Token::Text(Text::Quoted(text)) if is_escaped(token) => {
                let mut plain = Vec::with_capacity(text.len());
                let mut bytes = text.iter();
                while let Some(&byte) = bytes.next() {
                    plain.extend(if byte == b'\\' {
                        bytes.next().copied()
                    } else {
                        Some(byte)
                    });
                }
                push_literal(&mut frame, &plain);
            }
            Token::Text(Text::Quoted(text)) => {
                frame.push(b'"');
                frame.extend_from_slice(text);
                frame.push(b'"');
            }
            Token::Text(Text::Literal(text)) => push_literal(&mut frame, text),
        }
    }
    Some(frame)
}

fn push_literal(frame: &mut Vec<u8>, text: &[u8]) {
    frame.extend_from_slice(format!("{{{}}}\r\n", text.len()).as_bytes());
    frame.extend_from_slice(text);
}

/// Freier Text des Servers für eine Meldung: ohne Steuerzeichen und nicht zu lang.
fn clip(text: &str, length: usize) -> String {
    let mut clipped: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(length)
        .collect();
    if text.chars().count() > length {
        clipped.push('…');
    }
    clipped
}

// ---------- Datenstrom ----------

/// Schickt Befehle nacheinander und ordnet ihnen die Antworten zu.
pub(super) struct Wire<S> {
    stream: BufReader<S>,
    sent: u32,
    /// So viele Bytes kamen an, seit zuletzt jemand fragte.
    received: u64,
    /// Weshalb der Server die Verbindung beendet (`BYE`).
    farewell: String,
    /// Ein Befehl ist noch nicht zu Ende. Bleibt das nach einem Fehler oder einem
    /// abgebrochenen Aufruf so, passen spätere Antworten zu keinem Befehl mehr.
    busy: bool,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Wire<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream: BufReader::with_capacity(16 * 1024, stream),
            sent: 0,
            received: 0,
            farewell: String::new(),
            busy: false,
        }
    }

    pub fn stream(&self) -> &S {
        self.stream.get_ref()
    }

    /// So viele Bytes kamen seit dem vorigen Aufruf an.
    pub fn take_received(&mut self) -> u64 {
        std::mem::take(&mut self.received)
    }

    /// Womit der Server die Verbindung eröffnet.
    pub async fn greeting(&mut self) -> Result<Option<ResponseCode<'static>>, ImapError> {
        self.busy = true;
        let frame = self.frame().await?;
        let (status, text) = status_text(frame.strip_prefix(b"* ").unwrap_or_default());
        match status.as_str() {
            "OK" => {
                self.busy = false;
                Ok(match parse(&frame) {
                    Some(Response::Data { outcome, .. }) => outcome.code,
                    _ => None,
                })
            }
            "BYE" => Err(ImapError::Closed(text)),
            _ => Err(ImapError::Unexpected(texts::imap::no_greeting().to_owned())),
        }
    }

    pub async fn command(&mut self, command: Command) -> Result<Reply, ImapError> {
        if !command.sendable {
            let reason = texts::imap::unsendable_command();
            return Err(ImapError::Unexpected(reason.to_owned()));
        }
        if self.busy {
            return Err(ImapError::Closed(self.farewell.clone()));
        }
        self.busy = true;
        self.sent += 1;
        let tag = format!("D{}", self.sent);
        self.send(format!("{tag} ").as_bytes()).await?;
        let mut pieces = command.pieces.into_iter().peekable();
        let mut reply = Reply::default();
        while let Some(mut piece) = pieces.next() {
            if pieces.peek().is_none() {
                piece.extend_from_slice(b"\r\n");
            }
            self.send(&piece).await?;
            self.flush().await?;
            if pieces.peek().is_none() {
                break;
            }
            // Statt „+“ kann auch schon die Ablehnung kommen.
            if let Some(end) = self.collect(&tag, &mut reply).await? {
                return self.finish(&end, reply);
            }
        }
        match self.collect(&tag, &mut reply).await? {
            Some(end) => self.finish(&end, reply),
            None => {
                let reason = texts::imap::unexpected_continuation();
                Err(ImapError::Unexpected(reason.to_owned()))
            }
        }
    }

    /// Sammelt Antworten bis zum Ende des Befehls und gibt die letzte zurück. `None`,
    /// wenn der Server vorher mit „+“ auf mehr wartet.
    async fn collect(
        &mut self,
        tag: &str,
        reply: &mut Reply,
    ) -> Result<Option<Vec<u8>>, ImapError> {
        loop {
            let frame = self.frame().await?;
            if frame.starts_with(b"+") {
                return Ok(None);
            }
            let rest = frame.strip_prefix(tag.as_bytes());
            if rest.is_some_and(|rest| rest.starts_with(b" ")) {
                return Ok(Some(frame));
            }
            if let Some((status, text)) = frame.strip_prefix(b"* ").map(status_text)
                && status == "BYE"
            {
                self.farewell = text;
            }
            match parse(&frame) {
                Some(response) => reply.responses.push(response),
                None => reply.unreadable.push(Unreadable(frame)),
            }
        }
    }

    fn finish(&mut self, end: &[u8], mut reply: Reply) -> Result<Reply, ImapError> {
        self.busy = false;
        let space = end.iter().position(|&b| b == b' ').unwrap_or_default();
        let (status, text) = status_text(&end[space + 1..]);
        match status.as_str() {
            "OK" => {
                if let Some(Response::Done { outcome, .. }) = parse(end) {
                    reply.code = outcome.code;
                }
                Ok(reply)
            }
            "NO" => Err(ImapError::Refused {
                code: code_name(&text),
                text,
            }),
            _ => Err(ImapError::NotUnderstood(text)),
        }
    }

    async fn send(&mut self, bytes: &[u8]) -> Result<(), ImapError> {
        // In Teilen, damit die Frist für jeden Teil gilt und nicht für eine große Mail.
        for chunk in bytes.chunks(64 * 1024) {
            match timeout(SILENCE, self.stream.write_all(chunk)).await {
                Ok(sent) => sent.map_err(|e| self.lost(Some(&e)))?,
                Err(_) => return Err(timed_out()),
            }
        }
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), ImapError> {
        match timeout(SILENCE, self.stream.flush()).await {
            Ok(sent) => sent.map_err(|e| self.lost(Some(&e))),
            Err(_) => Err(timed_out()),
        }
    }

    /// Eine vollständige Antwort: eine Zeile samt allem, was sie mit Längenangabe
    /// ankündigt, und was danach noch dazugehört.
    async fn frame(&mut self) -> Result<Vec<u8>, ImapError> {
        let mut frame = Vec::new();
        loop {
            let start = frame.len();
            self.read_line(&mut frame).await?;
            let line = &frame[start..];
            if start == 0 && is_status(line) {
                return Ok(frame);
            }
            match literal_length(line) {
                Some((_, length)) => self.read_exact(&mut frame, length).await?,
                None => return Ok(frame),
            }
        }
    }

    /// Hängt eine Zeile an, immer mit `\r\n` am Ende.
    async fn read_line(&mut self, frame: &mut Vec<u8>) -> Result<(), ImapError> {
        loop {
            let available = self.available().await?;
            let end = available.iter().position(|&b| b == b'\n');
            let taken = end.map_or(available.len(), |at| at + 1);
            frame.extend_from_slice(&available[..taken]);
            self.consume(taken);
            check_size(frame.len())?;
            if end.is_some() {
                if !frame.ends_with(b"\r\n") {
                    frame.pop();
                    frame.extend_from_slice(b"\r\n");
                }
                return Ok(());
            }
        }
    }

    async fn read_exact(&mut self, frame: &mut Vec<u8>, length: usize) -> Result<(), ImapError> {
        check_size(frame.len().saturating_add(length))?;
        let mut missing = length;
        while missing > 0 {
            let available = self.available().await?;
            let taken = available.len().min(missing);
            frame.extend_from_slice(&available[..taken]);
            self.consume(taken);
            missing -= taken;
        }
        Ok(())
    }

    /// Was schon angekommen ist, mindestens ein Byte.
    async fn available(&mut self) -> Result<&[u8], ImapError> {
        // Zweimal, weil der Fehlerfall `self` noch braucht; das zweite Mal wartet nie.
        let received = match timeout(SILENCE, self.stream.fill_buf()).await {
            Ok(received) => received.map(<[u8]>::len),
            Err(_) => return Err(timed_out()),
        };
        match received {
            Ok(0) => Err(self.lost(None)),
            Ok(_) => Ok(self.stream.buffer()),
            Err(e) => Err(self.lost(Some(&e))),
        }
    }

    fn consume(&mut self, taken: usize) {
        self.stream.consume(taken);
        self.received += taken as u64;
    }

    fn lost(&self, error: Option<&std::io::Error>) -> ImapError {
        // Der Abschiedsgruß des Servers sagt mehr als „connection reset“.
        ImapError::Closed(match error {
            Some(error) if self.farewell.is_empty() => error.to_string(),
            _ => self.farewell.clone(),
        })
    }
}

fn check_size(size: usize) -> Result<(), ImapError> {
    if size > MAX_RESPONSE {
        let reason = texts::imap::response_too_large();
        return Err(ImapError::Unexpected(reason.to_owned()));
    }
    Ok(())
}

fn timed_out() -> ImapError {
    ImapError::Closed(texts::imap::timed_out().to_owned())
}

/// Zerlegt `NO [CODE] Text` in den Status in Großbuchstaben und den Rest.
fn status_text(line: &[u8]) -> (String, String) {
    let line = String::from_utf8_lossy(line);
    let line = line.trim_end();
    let (status, text) = line.split_once(' ').unwrap_or((line, ""));
    (status.to_ascii_uppercase(), clip(text, MAX_TEXT))
}

/// `NONEXISTENT` aus `[NONEXISTENT] Text`, sonst leer. `imap-proto` kennt die
/// Gründe aus RFC 5530 nicht.
fn code_name(text: &str) -> String {
    text.strip_prefix('[')
        .and_then(|rest| rest.split([' ', ']']).next())
        .unwrap_or_default()
        .to_ascii_uppercase()
}

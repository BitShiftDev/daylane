//! Aufbau einer Mail: welche Teile ihr Text sind und welche Anhänge.
//!
//! Den Aufbau nennt der Server, dann genügt es, einzelne Teile zu holen: bei IMAP als
//! `BODYSTRUCTURE` (`imap::structure`), bei Gmail als Baum (`google::content`). Lässt sich
//! seine Angabe nicht lesen, liest Daylane die ganze Mail selbst. Alle Wege führen zu
//! demselben [`Part`], und was Text ist und was Anhang, entscheidet nur [`Layout`].

use std::borrow::Cow;
use std::ops::Range;

use mail_parser::{Charset, Encoding, MessageParser, MessagePart, PartKind};

use crate::model::{AttachmentKind, BodyType, MessageBody, RemoteAttachment};
use crate::text::collapse_whitespace;
use crate::texts;

/// Ein Teil einer Mail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Part {
    /// Nummer nach RFC 3501, etwa `2.1`; damit lässt er sich einzeln holen.
    pub section: String,
    /// Klein geschrieben, etwa `text/html`.
    pub media_type: String,
    pub charset: Option<String>,
    pub encoding: Encoding,
    /// `Content-Disposition: attachment`
    pub is_attachment: bool,
    /// `Content-Disposition: inline`
    pub is_inline: bool,
    pub name: Option<String>,
    pub content_id: Option<String>,
    /// Der Anbieter hat Text vielleicht schon in UTF-8 umgewandelt, was auch immer in `charset`
    /// steht.
    pub may_be_utf8: bool,
    /// Größe auf dem Server, also noch kodiert, wenn `encoding` das sagt.
    pub size: usize,
    /// Wo der Inhalt in der ganzen Mail steht, falls Daylane sie selbst gelesen hat.
    pub range: Range<usize>,
    /// Nur bei `multipart/…`. Eine angehängte Mail ist ein Anhang und hat hier keine.
    pub children: Vec<Part>,
}

pub(crate) fn below(section: &str, number: usize) -> String {
    if section.is_empty() {
        number.to_string()
    } else {
        format!("{section}.{number}")
    }
}

pub(crate) fn without_brackets(id: &str) -> Option<String> {
    let id = id.trim().trim_start_matches('<').trim_end_matches('>');
    (!id.is_empty()).then(|| id.to_owned())
}

impl Part {
    // ---------- Selbst gelesen ----------

    /// `None`, wenn `mail` gar keine Mail ist.
    pub fn of_mail(mail: &[u8]) -> Option<Self> {
        let message = MessageParser::new().parse(mail)?;
        let root = message.root().root_part();
        let section = if root.is_multipart() { "" } else { "1" };
        Some(Self::parsed(&root, section.to_owned()))
    }

    /// Ein einzelner Teil nach seinen Kopfzeilen. Den Inhalt hat der Anbieter schon dekodiert.
    pub fn of_header(raw: &[u8]) -> Self {
        let message = MessageParser::new().parse_headers(raw);
        let part = message.map(|m| Self::parsed(&m.root().root_part(), String::new()));
        Self {
            encoding: Encoding::None,
            range: 0..0,
            children: Vec::new(),
            ..part.unwrap_or_default()
        }
    }

    fn parsed(part: &MessagePart<'_>, section: String) -> Self {
        let content_type = part.content_type();
        let media_type = match (part.kind(), &content_type) {
            (_, Some(t)) => format!("{}/{}", t.ctype(), t.subtype().unwrap_or_default()),
            (PartKind::Message(_), None) => "message/rfc822".to_owned(),
            (_, None) => "text/plain".to_owned(),
        };
        let subject = part.nested().and_then(|m| m.subject().map(str::to_owned));
        let disposition = part.content_disposition();
        Self {
            media_type: media_type.to_ascii_lowercase(),
            charset: content_type.and_then(|t| Some(t.attribute("charset")?.to_owned())),
            encoding: part.encoding(),
            is_attachment: disposition.is_some_and(|d| d.is_attachment()),
            is_inline: disposition.is_some_and(|d| d.is_inline()),
            name: subject.or_else(|| part.attachment_name().map(str::to_owned)),
            content_id: part.content_id().and_then(without_brackets),
            may_be_utf8: false,
            size: part.raw_body().len(),
            range: part.offset_body() as usize..part.offset_end() as usize,
            children: part
                .children()
                .enumerate()
                .map(|(at, child)| Self::parsed(&child, below(&section, at + 1)))
                .collect(),
            section,
        }
    }

    /// Der noch kodierte Inhalt aus der ganzen Mail.
    pub fn cut<'m>(&self, mail: &'m [u8]) -> &'m [u8] {
        mail.get(self.range.clone()).unwrap_or_default()
    }

    // ---------- Was wohin gehört ----------

    pub fn find(&self, section: &str) -> Option<&Part> {
        if self.section == section && !self.is_multipart() {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(section))
    }

    pub fn is_html(&self) -> bool {
        self.media_type == "text/html"
    }

    /// Unterschriebene Mails nach S/MIME, deren Text im selben Umschlag steckt, zählen dazu:
    /// Auch in sie kann Daylane nicht hineinsehen.
    pub fn is_encrypted(&self) -> bool {
        matches!(
            self.media_type.as_str(),
            "multipart/encrypted" | "application/pkcs7-mime" | "application/x-pkcs7-mime"
        )
    }

    pub fn is_multipart(&self) -> bool {
        self.media_type.starts_with("multipart/")
    }

    /// Text, der zur Mail selbst gehören kann.
    fn is_readable(&self) -> bool {
        !self.is_attachment && matches!(self.media_type.as_str(), "text/plain" | "text/html")
    }

    fn has(&self, wanted: &impl Fn(&Part) -> bool) -> bool {
        if self.is_multipart() {
            self.children.iter().any(|child| child.has(wanted))
        } else {
            wanted(self)
        }
    }

    fn leaves<'a>(&'a self, found: &mut Vec<&'a Part>) {
        if self.is_multipart() {
            self.children.iter().for_each(|child| child.leaves(found));
        } else {
            found.push(self);
        }
    }

    pub fn layout(&self) -> Layout<'_> {
        let mut layout = Layout::default();
        layout.add(self);
        layout
    }

    /// Der Teil, dessen Anfang sich am besten als Vorschau eignet: reiner Text, sonst HTML.
    pub fn preview(&self) -> Option<&Part> {
        let mut leaves = Vec::new();
        self.leaves(&mut leaves);
        let mut readable = leaves.into_iter().filter(|p| p.is_readable());
        let first = readable.next()?;
        // Eine Fassung in reinem Text steht immer vor der in HTML.
        if first.is_html() {
            Some(
                readable
                    .find(|p| !p.is_html() && p.name.is_none())
                    .unwrap_or(first),
            )
        } else {
            Some(first)
        }
    }

    pub fn decode<'c>(&self, content: &'c [u8]) -> Cow<'c, [u8]> {
        self.encoding.decode(content)
    }

    /// Der Text in `content`, auch wenn der mittendrin endet.
    pub fn text(&self, content: &[u8]) -> String {
        let decoded = self.decode(content);
        // ISO-2022-JP schaltet mit ESC um, UTF-16 enthält Nullen. Beides wäre auch als UTF-8
        // gültig, kommt in echtem aber nicht vor.
        if self.may_be_utf8
            && !decoded.iter().any(|byte| matches!(byte, 0 | 0x1b))
            && let Ok(text) = std::str::from_utf8(&decoded)
        {
            return text.to_owned();
        }
        let declared = self
            .charset
            .as_deref()
            .and_then(|label| Charset::from_label(label.as_bytes()));
        // Fehlt die Angabe oder stimmt sie nicht, ist es im Westen UTF-8 oder Windows-1252.
        if matches!(declared, None | Some(Charset::Utf8 | Charset::Windows1252)) {
            return match std::str::from_utf8(&decoded) {
                Ok(text) => text.to_owned(),
                Err(e) if e.error_len().is_none() && declared != Some(Charset::Windows1252) => {
                    String::from_utf8_lossy(&decoded[..e.valid_up_to()]).into_owned()
                }
                Err(_) if declared == Some(Charset::Utf8) => {
                    String::from_utf8_lossy(&decoded).into_owned()
                }
                Err(_) => Charset::Windows1252.decode(&decoded).into_owned(),
            };
        }
        declared.unwrap_or_default().decode(&decoded).into_owned()
    }

    pub fn attachment(&self) -> RemoteAttachment {
        let is_mail = self.media_type == "message/rfc822";
        let name = self.name.clone().unwrap_or_else(|| {
            match self.media_type.as_str() {
                "text/calendar" => texts::attachments::invitation(),
                _ => texts::attachments::unnamed(),
            }
            .to_owned()
        });
        // Base64 macht aus 57 Bytes eine Zeile mit 78.
        let size = match self.encoding {
            Encoding::Base64 => self.size as i64 * 57 / 78,
            _ => self.size as i64,
        };
        RemoteAttachment {
            id: self.section.clone(),
            name,
            content_type: Some(self.media_type.clone()),
            size,
            is_inline: self.is_inline,
            content_id: self.content_id.clone(),
            kind: if is_mail {
                AttachmentKind::Item
            } else {
                AttachmentKind::File
            },
        }
    }
}

/// Die Teile einer Mail, wie sie erscheinen, in ihrer Reihenfolge.
#[derive(Debug, Default)]
pub(crate) struct Layout<'a> {
    /// Zusammen der Text der Mail.
    pub text: Vec<&'a Part>,
    pub attachments: Vec<&'a Part>,
}

impl<'a> Layout<'a> {
    fn add(&mut self, part: &'a Part) {
        if !part.is_multipart() {
            // Mit Dateinamen ist ein Text eher eine Datei, außer es gibt noch keinen anderen.
            if part.is_readable() && (part.name.is_none() || self.text.is_empty()) {
                self.text.push(part);
            } else {
                self.attachments.push(part);
            }
            return;
        }
        match part.media_type.as_str() {
            "multipart/alternative" => self.add_best(&part.children),
            // Der erste Teil zeigt die übrigen an, etwa Bilder.
            "multipart/related" => {
                if let [first, others @ ..] = &part.children[..] {
                    self.add(first);
                    for other in others {
                        other.leaves(&mut self.attachments);
                    }
                }
            }
            _ => part.children.iter().for_each(|child| self.add(child)),
        }
    }

    /// Von mehreren Fassungen desselben Inhalts die in HTML, sonst die in reinem Text.
    fn add_best(&mut self, versions: &'a [Part]) {
        let best = versions
            .iter()
            .rposition(|v| v.has(&|p| p.is_readable() && p.is_html()))
            .or_else(|| versions.iter().position(|v| v.has(&Part::is_readable)));
        for (at, version) in versions.iter().enumerate() {
            if Some(at) == best {
                self.add(version);
                continue;
            }
            // Eine Einladung steht oft als weitere Fassung neben dem Text.
            let mut leaves = Vec::new();
            version.leaves(&mut leaves);
            let is_version =
                |p: &Part| p.media_type.starts_with("text/") && p.media_type != "text/calendar";
            leaves.retain(|p| p.is_attachment || !is_version(p));
            self.attachments.extend(leaves);
        }
    }

    /// Ob die Liste die Mail mit einer Büroklammer zeigt: nicht für Bilder, die der Text
    /// selbst zeigt, und nicht für Unterschriften.
    pub fn has_attachments(&self) -> bool {
        self.attachments.iter().any(|part| {
            let in_text = part.content_id.is_some()
                && !part.is_attachment
                && part.media_type.starts_with("image/");
            let is_signature = matches!(
                part.media_type.as_str(),
                "application/pkcs7-signature"
                    | "application/x-pkcs7-signature"
                    | "application/pgp-signature"
            );
            !in_text && !is_signature
        })
    }

    /// Name und Größe jedes Anhangs, auch der Bilder im Text. `size` nennt sie ohne Kodierung. Eine
    /// angehängte Mail hat beides nicht, denn jeder Anbieter nennt dafür etwas anderes.
    pub fn files(&self, size: impl Fn(&Part) -> usize) -> Vec<(String, usize)> {
        let files = self.attachments.iter().map(|part| {
            if part.media_type == "message/rfc822" {
                return Default::default();
            }
            let name = part.name.as_deref().unwrap_or_default();
            (collapse_whitespace(name), size(part))
        });
        files.collect()
    }

    /// Setzt den Text zusammen; `content` liefert der Reihe nach den noch kodierten Inhalt
    /// jedes Teils aus [`Self::text`].
    pub fn body<'c>(&self, mut content: impl FnMut(&Part) -> &'c [u8]) -> MessageBody {
        let mut text = |part: &Part| part.text(content(part));
        if !self.text.iter().any(|part| part.is_html()) {
            let texts: Vec<String> = self.text.iter().map(|part| text(part)).collect();
            return MessageBody {
                content_type: BodyType::Text,
                content: texts.join("\n"),
            };
        }
        let mut html = String::new();
        for part in &self.text {
            if part.is_html() {
                html.push_str(&text(part));
            } else {
                let text = text(part).replace('&', "&amp;").replace('<', "&lt;");
                html.push_str("<div style=\"white-space: pre-wrap\">");
                html.push_str(&text);
                html.push_str("</div>");
            }
        }
        MessageBody {
            content_type: BodyType::Html,
            content: html,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text und Anhänge einer Mail, die Daylane selbst liest.
    fn read(mail: &str) -> (MessageBody, Vec<RemoteAttachment>, bool) {
        let mail = mail.replace('\n', "\r\n");
        let root = Part::of_mail(mail.as_bytes()).unwrap();
        let layout = root.layout();
        let attachments = layout.attachments.iter().map(|p| p.attachment()).collect();
        let body = layout.body(|part| part.cut(mail.as_bytes()));
        (body, attachments, layout.has_attachments())
    }

    #[test]
    fn html_wins_and_an_invitation_becomes_an_attachment() {
        let (body, attachments, clip) = read(
            "Content-Type: multipart/mixed; boundary=a\n\n--a\n\
             Content-Type: multipart/alternative; boundary=b\n\n--b\n\
             Content-Type: text/plain\n\nHallo\n--b\n\
             Content-Type: multipart/related; boundary=c\n\n--c\n\
             Content-Type: text/html; charset=iso-8859-1\n\
             Content-Transfer-Encoding: quoted-printable\n\n<p>Gr=FC=DFe</p>\n--c\n\
             Content-Type: image/png; name=logo.png\nContent-ID: <logo@x>\n\nPNG\n--c--\n--b\n\
             Content-Type: text/calendar\n\nBEGIN:VCALENDAR\n--b--\n--a--\n",
        );
        assert_eq!(body.content_type, BodyType::Html);
        assert_eq!(body.content, "<p>Grüße</p>");
        let found: Vec<_> = attachments
            .iter()
            .map(|a| (a.id.as_str(), a.name.as_str(), a.content_id.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                ("1.2.2", "logo.png", Some("logo@x")),
                ("1.3", "Einladung.ics", None),
            ]
        );
        assert!(clip);
    }

    #[test]
    fn several_texts_belong_together_but_a_named_one_is_a_file() {
        let (body, attachments, _) = read(
            "Content-Type: multipart/mixed; boundary=a\n\n--a\n\
             Content-Type: text/plain\n\nVorher <1>\n--a\n\
             Content-Type: text/html\n\n<b>Mitte</b>\n--a\n\
             Content-Type: text/plain; name=\"notiz.txt\"\n\nDatei\n--a\n\
             Content-Type: message/rfc822\n\nSubject: =?utf-8?q?Gr=C3=BC=C3=9Fe?=\n\nInnen\n--a--\n",
        );
        assert_eq!(
            body.content,
            "<div style=\"white-space: pre-wrap\">Vorher &lt;1></div><b>Mitte</b>"
        );
        let names: Vec<_> = attachments.iter().map(|a| (&a.name[..], a.kind)).collect();
        assert_eq!(
            names,
            [
                ("notiz.txt", AttachmentKind::File),
                ("Grüße", AttachmentKind::Item)
            ]
        );
    }

    #[test]
    fn a_plain_mail_is_part_one() {
        let (body, attachments, clip) = read("Subject: x\n\nHallo\n");
        assert_eq!(
            (body.content_type, body.content.as_str()),
            (BodyType::Text, "Hallo\r\n")
        );
        assert!(attachments.is_empty() && !clip);
        assert_eq!(
            Part::of_mail(b"Subject: x\r\n\r\nHallo").unwrap().section,
            "1"
        );
    }

    #[test]
    fn a_picture_in_the_text_and_a_signature_need_no_paper_clip() {
        let (_, attachments, clip) = read(
            "Content-Type: multipart/signed; boundary=a\n\n--a\n\
             Content-Type: multipart/related; boundary=b\n\n--b\n\
             Content-Type: text/html\n\n<img src=cid:x>\n--b\n\
             Content-Type: image/png\nContent-ID: <x>\n\nPNG\n--b--\n--a\n\
             Content-Type: application/pgp-signature; name=signature.asc\n\nSIG\n--a--\n",
        );
        assert_eq!(attachments.len(), 2);
        assert!(!clip);
    }

    #[test]
    fn text_without_a_true_charset_stays_readable() {
        let part = |charset: Option<&str>| Part {
            charset: charset.map(str::to_owned),
            ..Part::default()
        };
        assert_eq!(part(None).text(b"Gr\xfc\xdfe"), "Grüße");
        assert_eq!(part(Some("us-ascii")).text("Grüße".as_bytes()), "Grüße");
        assert_eq!(part(Some("x-unbekannt")).text(b"Gr\xfc\xdfe"), "Grüße");
        assert_eq!(part(Some("shift_jis")).text(b"\x93\xfa\x96\x7b"), "日本");
        // Mittendrin abgeschnitten.
        assert_eq!(part(Some("utf-8")).text(b"Gr\xc3\xbc\xc3"), "Grü");
    }

    #[test]
    fn deep_nesting_does_not_crash() {
        let mut mail = String::new();
        for n in 0..5000 {
            mail.push_str(&format!(
                "Content-Type: multipart/mixed; boundary=b{n}\n\n--b{n}\n"
            ));
        }
        mail.push_str("Content-Type: text/plain\n\nTief unten\n");
        read(&mail);
    }
}

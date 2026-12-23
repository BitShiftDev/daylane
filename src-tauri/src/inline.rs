//! Eingebettete Bilder: Welche Anhänge zeigt der Mailtext selbst an?
//!
//! HTML verweist mit `cid:<Content-ID>` auf einen Anhang derselben Mail, etwa
//! das Logo in einer Signatur. Die Angabe `isInline` des Anbieters genügt
//! nicht: Manche Programme markieren auch gewöhnliche Dateien so. Eingebettet
//! ist deshalb nur, was der Text nennt und die Oberfläche als Bild zeigen kann;
//! alles andere gehört in die Liste der Anhänge.

use std::collections::HashSet;

use crate::model::{AttachmentKind, BodyType, MessageBody, RemoteAttachment};
use crate::text::decode_entities;

/// Größere Bilder stehen in der Liste der Anhänge statt im Text.
const MAX_IMAGE_SIZE: i64 = 10 * 1024 * 1024;

/// Bildarten, die der Mailtext zeigen kann, mit Endung und Medientyp.
const IMAGE_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("svg", "image/svg+xml"),
];

/// Bildarten, die sich in den eigenen Text einfügen lassen; jedes Mailprogramm zeigt sie.
const EMBEDDABLE_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Ob eine Datei als Bild in den eigenen Text darf.
pub fn is_embeddable(content_type: &str, size: usize) -> bool {
    EMBEDDABLE_TYPES.contains(&content_type) && size as i64 <= MAX_IMAGE_SIZE
}

/// Content-IDs, auf die ein Mailtext verweist, klein geschrieben.
pub fn referenced_ids(body: &MessageBody) -> HashSet<String> {
    if body.content_type != BodyType::Html {
        return HashSet::new();
    }
    let html = decode_entities(&body.content);
    let lower = html.to_ascii_lowercase();
    lower
        .match_indices("cid:")
        .map(|(start, prefix)| {
            let id = lower[start + prefix.len()..]
                .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '<' | '>'))
                .next()
                .unwrap_or_default();
            percent_decode(id)
        })
        .filter(|id| !id.is_empty())
        .collect()
}

/// Medientyp eines Anhangs, den der Text als Bild zeigt; `None`, wenn er in
/// die Liste der Anhänge gehört.
pub fn embedded_image_type(
    attachment: &RemoteAttachment,
    referenced: &HashSet<String>,
) -> Option<&'static str> {
    let id = attachment.content_id.as_deref()?.to_ascii_lowercase();
    if attachment.kind != AttachmentKind::File
        || attachment.size > MAX_IMAGE_SIZE
        || !referenced.contains(&id)
    {
        return None;
    }
    image_type(attachment)
}

/// Bildart laut Anbieter, sonst nach der Endung: Manche Programme verschicken
/// Bilder als `application/octet-stream`.
fn image_type(attachment: &RemoteAttachment) -> Option<&'static str> {
    let declared = attachment
        .content_type
        .as_deref()
        .and_then(|t| t.split(';').next())
        .map(|t| t.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let by_type = match declared.as_str() {
        "image/jpg" | "image/pjpeg" => Some("image/jpeg"),
        "image/x-png" => Some("image/png"),
        other => IMAGE_TYPES
            .iter()
            .find(|(_, media)| *media == other)
            .map(|(_, media)| *media),
    };
    by_type.or_else(|| {
        let extension = attachment.name.rsplit_once('.')?.1.to_ascii_lowercase();
        IMAGE_TYPES
            .iter()
            .find(|(ext, _)| *ext == extension)
            .map(|(_, media)| *media)
    })
}

/// Löst `%40` und Ähnliches auf; was keine gültige Angabe ist, bleibt stehen.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let decoded = (bytes[i] == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match decoded {
            Some(byte) => {
                out.push(byte.to_ascii_lowercase());
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(content: &str) -> MessageBody {
        MessageBody {
            content_type: BodyType::Html,
            content: content.into(),
        }
    }

    fn attachment(name: &str, content_type: Option<&str>, id: Option<&str>) -> RemoteAttachment {
        RemoteAttachment {
            id: "a-1".into(),
            name: name.into(),
            content_type: content_type.map(Into::into),
            size: 4096,
            is_inline: true,
            content_id: id.map(Into::into),
            kind: AttachmentKind::File,
        }
    }

    #[test]
    fn finds_references_in_attributes_and_styles() {
        let ids = referenced_ids(&html(
            r#"<img src="cid:Logo@01DB"><img src='CID:foto%40x'>
               <td style="background:url(cid:muster)"><p style="background:url(&quot;cid:rand&quot;)">"#,
        ));
        assert_eq!(
            ids,
            ["logo@01db", "foto@x", "muster", "rand"]
                .map(String::from)
                .into()
        );
        let text = MessageBody {
            content_type: BodyType::Text,
            content: "cid:logo".into(),
        };
        assert!(referenced_ids(&text).is_empty());
    }

    #[test]
    fn only_referenced_images_are_embedded() {
        let ids = referenced_ids(&html(r#"<img src="cid:logo@x"><a href="cid:plan">"#));
        let check = |a: &RemoteAttachment| embedded_image_type(a, &ids);
        assert_eq!(
            check(&attachment("logo", Some("image/PNG"), Some("Logo@x"))),
            Some("image/png")
        );
        assert_eq!(
            check(&attachment(
                "Logo.JPG",
                Some("application/octet-stream"),
                Some("logo@x")
            )),
            Some("image/jpeg")
        );
        // Als eingebettet markiert, aber im Text nicht zu sehen.
        for listed in [
            attachment("foto.png", Some("image/png"), Some("anders")),
            attachment("foto.png", Some("image/png"), None),
            attachment("Plan.pdf", Some("application/pdf"), Some("plan")),
            attachment("scan.tiff", Some("image/tiff"), Some("logo@x")),
            RemoteAttachment {
                size: MAX_IMAGE_SIZE + 1,
                ..attachment("logo.png", Some("image/png"), Some("logo@x"))
            },
        ] {
            assert_eq!(check(&listed), None, "{listed:?}");
        }
    }
}

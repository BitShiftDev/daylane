//! Aufbau einer Mail nach Angabe des Servers (`BODYSTRUCTURE`).

use std::borrow::Cow;

use mail_parser::{Encoding, HeaderForm};

use super::proto::{BodyContentCommon, BodyContentSinglePart, BodyStructure, ContentEncoding};
use crate::mail_structure::{Part, below, without_brackets};

type Parameters<'a> = [(Cow<'a, str>, Cow<'a, str>)];

/// Dateinamen kommen in mehreren Schreibweisen, auch auf mehrere Angaben verteilt
/// (RFC 2231). Der Parser für Kopfzeilen kennt sie, also bekommt er wieder eine.
fn parameter(parameters: &Parameters<'_>, name: &str) -> Option<String> {
    let mut line = String::from("x/x");
    for (key, value) in parameters {
        let value = value.replace(['\r', '\n'], " ");
        if key.ends_with('*') {
            line.push_str(&format!("; {key}={value}"));
        } else {
            let value = value.replace('\\', "\\\\").replace('"', "\\\"");
            line.push_str(&format!("; {key}=\"{value}\""));
        }
    }
    line.push_str("\r\n");
    let parsed = HeaderForm::ContentType.parse(line.as_bytes());
    let value = parsed.value().as_content_type()?.attribute(name)?.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

impl Part {
    pub fn of_structure(structure: &BodyStructure<'_>) -> Self {
        match structure {
            BodyStructure::Multipart { .. } => Self::structured(structure, String::new()),
            _ => Self::structured(structure, "1".to_owned()),
        }
    }

    fn structured(structure: &BodyStructure<'_>, section: String) -> Self {
        match structure {
            BodyStructure::Multipart { common, bodies, .. } => {
                let children = bodies.iter().enumerate();
                let children = children
                    .map(|(at, body)| Self::structured(body, below(&section, at + 1)))
                    .collect();
                Self {
                    media_type: media_type(common),
                    section,
                    children,
                    ..Self::default()
                }
            }
            BodyStructure::Basic { common, other, .. }
            | BodyStructure::Text { common, other, .. } => Self::leaf(section, common, other),
            BodyStructure::Message {
                common,
                other,
                envelope,
                ..
            } => {
                let mut part = Self::leaf(section, common, other);
                let subject = envelope.subject.as_deref().unwrap_or_default();
                let subject = HeaderForm::Text.parse(subject);
                part.name = subject
                    .value()
                    .as_text()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_owned)
                    .or(part.name);
                part
            }
        }
    }

    fn leaf(
        section: String,
        common: &BodyContentCommon<'_>,
        other: &BodyContentSinglePart<'_>,
    ) -> Self {
        let parameters = common.ty.params.as_deref().unwrap_or_default();
        let disposition = common.disposition.as_ref();
        let is = |name| disposition.is_some_and(|d| d.ty.eq_ignore_ascii_case(name));
        let file_name = disposition
            .and_then(|d| d.params.as_deref())
            .and_then(|p| parameter(p, "filename"));
        Self {
            section,
            media_type: media_type(common),
            charset: parameter(parameters, "charset"),
            encoding: match other.transfer_encoding {
                ContentEncoding::Base64 => Encoding::Base64,
                ContentEncoding::QuotedPrintable => Encoding::QuotedPrintable,
                _ => Encoding::None,
            },
            is_attachment: is("attachment"),
            is_inline: is("inline"),
            name: file_name.or_else(|| parameter(parameters, "name")),
            content_id: other.id.as_deref().and_then(without_brackets),
            size: other.octets as usize,
            ..Self::default()
        }
    }
}

fn media_type(common: &BodyContentCommon<'_>) -> String {
    format!("{}/{}", common.ty.ty, common.ty.subtype).to_ascii_lowercase()
}

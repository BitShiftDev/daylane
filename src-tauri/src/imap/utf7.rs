//! Ordnernamen: IMAP schreibt sie in einer eigenen Abwandlung von UTF-7
//! (RFC 3501, 5.1.3): `Entw&APw-rfe` heißt „Entwürfe“, `&-` ist ein „&“.

use base64::Engine;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::general_purpose::{GeneralPurpose, NO_PAD};

const ENGINE: GeneralPurpose = GeneralPurpose::new(&IMAP_MUTF7, NO_PAD);

/// Der Name in lesbarer Form. Was nicht passt, bleibt stehen, wie es ist: Manche
/// Server schicken UTF-8 oder ein einzelnes „&“.
pub fn decode(name: &str) -> String {
    let mut decoded = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(start) = rest.find('&') {
        decoded.push_str(&rest[..start]);
        rest = &rest[start..];
        let shifted = rest.find('-').and_then(|end| {
            let text = match &rest[1..end] {
                "" => "&".to_owned(),
                shifted => decode_shifted(shifted)?,
            };
            Some((text, end))
        });
        match shifted {
            Some((text, end)) => {
                decoded.push_str(&text);
                rest = &rest[end + 1..];
            }
            None => {
                decoded.push('&');
                rest = &rest[1..];
            }
        }
    }
    decoded.push_str(rest);
    decoded
}

/// Ein Name, wie ihn der Server erwartet; der Rückweg zu [`decode`].
pub fn encode(name: &str) -> String {
    let mut encoded = String::with_capacity(name.len());
    let is_plain = |c: char| (' '..='~').contains(&c);
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let same = |c: char| is_plain(c) == is_plain(first);
        let end = rest.find(|c| !same(c)).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        if is_plain(first) {
            encoded.push_str(&run.replace('&', "&-"));
        } else {
            let units: Vec<u8> = run.encode_utf16().flat_map(u16::to_be_bytes).collect();
            encoded.push('&');
            encoded.push_str(&ENGINE.encode(units));
            encoded.push('-');
        }
        rest = after;
    }
    encoded
}

fn decode_shifted(text: &str) -> Option<String> {
    let bytes = ENGINE.decode(text).ok()?;
    let (units, []) = bytes.as_chunks::<2>() else {
        return None;
    };
    let units: Vec<u16> = units.iter().map(|unit| u16::from_be_bytes(*unit)).collect();
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};

    #[test]
    fn reads_and_writes_folder_names() {
        for (name, expected) in [
            ("INBOX", "INBOX"),
            ("Entw&APw-rfe", "Entwürfe"),
            ("Gel&APY-schte Objekte", "Gelöschte Objekte"),
            ("Tom &- Jerry", "Tom & Jerry"),
            ("&ZeVnLIqe-/&U,BTFw-", "日本語/台北"),
            ("&2D3eAA-", "😀"),
        ] {
            assert_eq!(decode(name), expected);
            assert_eq!(encode(expected), name);
        }
    }

    #[test]
    fn keeps_what_is_not_utf7() {
        for name in ["Entwürfe", "Tom & Jerry", "&", "&AP", "&A-", "&!!-x"] {
            assert_eq!(decode(name), name);
        }
    }
}

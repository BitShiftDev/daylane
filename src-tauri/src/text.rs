//! Reiner Text aus Mail-HTML, für die Suche und für Vorschauen.
//!
//! Kein vollständiger HTML-Parser: Tags fallen weg, Inhalte von `head`,
//! `style`, `script` und `title` ebenso, die üblichen Entitäten werden
//! aufgelöst. Für die Anzeige wird HTML nie so behandelt.

/// Elemente, deren Inhalt kein lesbarer Text ist.
const SKIPPED: &[&str] = &["head", "style", "script", "title", "template"];

/// Elemente, die einen Zeilenumbruch bedeuten.
const BREAKS: &[&str] = &[
    "br",
    "p",
    "div",
    "li",
    "tr",
    "td",
    "th",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "hr",
    "table",
    "ul",
    "ol",
    "pre",
];

/// Text aus HTML, Leerraum auf einzelne Leerzeichen zusammengezogen.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut rest = html;
    let mut skipping: Option<String> = None;
    while let Some(start) = rest.find('<') {
        if skipping.is_none() {
            push_text(&mut out, &rest[..start]);
        }
        let tag_and_after = &rest[start..];
        // Kommentare enden mit `-->`, nicht mit dem ersten `>`.
        if let Some(comment) = tag_and_after.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let Some(end) = tag_and_after.find('>') else {
            rest = "";
            break;
        };
        let tag = &tag_and_after[1..end];
        rest = &tag_and_after[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match &skipping {
            Some(skipped) => {
                if closing && *skipped == name {
                    skipping = None;
                }
            }
            None if !closing && SKIPPED.contains(&name.as_str()) && !tag.ends_with('/') => {
                skipping = Some(name);
            }
            None if BREAKS.contains(&name.as_str()) => out.push(' '),
            None => {}
        }
    }
    if skipping.is_none() {
        push_text(&mut out, rest);
    }
    collapse_whitespace(&out)
}

fn push_text(out: &mut String, text: &str) {
    out.push_str(&decode_entities(text));
}

/// Löst benannte Entitäten der häufigsten Art und numerische auf.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after
            .char_indices()
            .take(12)
            .find(|&(_, c)| c == ';')
            .map(|(i, _)| i);
        let decoded = end.and_then(|end| entity(&after[..end]).map(|c| (c, end)));
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "auml" => 'ä',
        "ouml" => 'ö',
        "uuml" => 'ü',
        "Auml" => 'Ä',
        "Ouml" => 'Ö',
        "Uuml" => 'Ü',
        "szlig" => 'ß',
        "euro" => '€',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "bdquo" => '„',
        "ldquo" => '“',
        "rdquo" => '”',
        "lsquo" => '‘',
        "rsquo" => '’',
        _ => return None,
    })
}

pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Die ersten `max` Zeichen, am Wortende gekürzt.
pub fn preview(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    match cut.rfind(' ') {
        Some(space) if space > max / 2 => format!("{}…", &cut[..space]),
        _ => format!("{cut}…"),
    }
}

/// Kleinbuchstaben ohne Akzente, zum Vergleichen von Namen und Adressen
/// beim Tippen: „Renée Müller“ wird zu „renee muller“, wie es auch der
/// Volltextindex (`remove_diacritics 2`) sieht. Deckt die lateinischen
/// Buchstaben Europas ab; andere Zeichen bleiben, wie sie sind.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ĥ' | 'ħ' => 'h',
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
            'ĵ' => 'j',
            'ķ' => 'k',
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' => 's',
            'ţ' | 'ť' | 'ŧ' => 't',
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ŵ' => 'w',
            'ý' | 'ÿ' | 'ŷ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_drops_case_and_accents() {
        assert_eq!(fold("Renée MÜLLER"), "renee muller");
        assert_eq!(fold("Łukasz Wójcik-Šťastný"), "lukasz wojcik-stastny");
        assert_eq!(fold("Straße 3"), "straße 3");
    }

    #[test]
    fn strips_tags_and_invisible_parts() {
        let html = "<html><head><title>T</title><style>p{color:red}</style></head>\
            <body><p>Hallo&nbsp;Anna,</p><!-- <p>versteckt</p> --><div>der Plan &amp; die \
            <b>Kosten</b></div><script>alert(1)</script>Gruß</body></html>";
        assert_eq!(html_to_text(html), "Hallo Anna, der Plan & die Kosten Gruß");
    }

    #[test]
    fn decodes_numeric_and_german_entities() {
        assert_eq!(
            decode_entities("Gr&uuml;&szlig;e &#8211; &#x2764; &unbekannt; & mehr"),
            "Grüße – ❤ &unbekannt; & mehr"
        );
    }

    #[test]
    fn breaks_separate_words() {
        assert_eq!(
            html_to_text("eins<br>zwei<p>drei</p>vier"),
            "eins zwei drei vier"
        );
    }

    #[test]
    fn unclosed_tag_does_not_panic() {
        assert_eq!(html_to_text("Text <a href="), "Text");
        assert_eq!(html_to_text("<!-- offen"), "");
    }

    #[test]
    fn preview_cuts_at_word_end() {
        assert_eq!(preview("Hallo Anna, wie geht es", 14), "Hallo Anna,…");
        assert_eq!(preview("kurz", 14), "kurz");
    }
}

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

/// Was beim Lesen von HTML der Reihe nach vorkommt.
enum Piece<'a> {
    /// Text zwischen zwei Tags, noch mit Entitäten.
    Text(&'a str),
    Tag {
        /// Klein geschrieben.
        name: &'a str,
        is_closing: bool,
        /// Alles zwischen `<` und `>`.
        whole: &'a str,
    },
}

/// Geht das HTML durch, ohne Kommentare und ohne die Elemente in [`SKIPPED`].
fn read_html(html: &str, mut found: impl FnMut(Piece<'_>)) {
    let mut rest = html;
    let mut skipping: Option<String> = None;
    while let Some(start) = rest.find('<') {
        if skipping.is_none() {
            found(Piece::Text(&rest[..start]));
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
        let is_closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match &skipping {
            Some(skipped) => {
                if is_closing && *skipped == name {
                    skipping = None;
                }
            }
            None if !is_closing && SKIPPED.contains(&name.as_str()) && !tag.ends_with('/') => {
                skipping = Some(name);
            }
            None => found(Piece::Tag {
                name: &name,
                is_closing,
                whole: tag,
            }),
        }
    }
    if skipping.is_none() {
        found(Piece::Text(rest));
    }
}

/// Text aus HTML, Leerraum auf einzelne Leerzeichen zusammengezogen.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    read_html(html, |piece| match piece {
        Piece::Text(text) => out.push_str(&decode_entities(text)),
        Piece::Tag { name, .. } if BREAKS.contains(&name) => out.push(' '),
        Piece::Tag { .. } => {}
    });
    collapse_whitespace(&out)
}

/// Text aus HTML mit seinen Zeilen und Absätzen, wie ihn ein Mailprogramm ohne HTML
/// zeigt. Hinter einem Link steht seine Adresse.
pub fn html_to_lines(html: &str) -> String {
    let mut out = Lines::default();
    read_html(html, |piece| match piece {
        Piece::Text(text) => out.push(&decode_entities(text)),
        Piece::Tag {
            name,
            is_closing,
            whole,
        } => out.tag(name, is_closing, whole),
    });
    out.text.trim().to_owned()
}

#[derive(Default)]
struct Lines {
    text: String,
    /// So viele `<pre>` sind offen; darin zählt jeder Leerraum.
    pre: usize,
    /// So viele Punkte einer Aufzählung sind offen. Absätze darin sind nur Zeilen.
    items: usize,
    /// Adresse eines offenen Links und wo sein Text beginnt.
    link: Option<(String, usize)>,
}

impl Lines {
    fn tag(&mut self, name: &str, is_closing: bool, whole: &str) {
        match name {
            "br" => {
                self.trim_line();
                self.text.push('\n');
            }
            "td" | "th" => self.push(" "),
            "tr" | "div" => self.end_line(),
            "li" => {
                self.end_line();
                if is_closing {
                    self.items = self.items.saturating_sub(1);
                } else {
                    self.items += 1;
                    self.text.push_str("- ");
                }
            }
            "hr" => {
                self.end_paragraph();
                self.text.push_str("________________________________\n");
            }
            "a" if is_closing => {
                if let Some((address, start)) = self.link.take() {
                    let shown = self.text.get(start..).unwrap_or_default().trim();
                    if !shown.is_empty() && shown != address {
                        self.text.push_str(&format!(" <{address}>"));
                    }
                }
            }
            "a" => self.link = web_address(whole).map(|address| (address, self.text.len())),
            _ if BREAKS.contains(&name) => {
                self.end_paragraph();
                if name == "pre" {
                    self.pre = match is_closing {
                        true => self.pre.saturating_sub(1),
                        false => self.pre + 1,
                    };
                }
            }
            _ => {}
        }
    }

    fn push(&mut self, text: &str) {
        if self.pre > 0 {
            self.text.push_str(&text.replace('\r', ""));
            return;
        }
        for c in text.chars() {
            if !c.is_whitespace() {
                self.text.push(c);
            } else if !self.text.is_empty() && !self.text.ends_with([' ', '\n']) {
                self.text.push(' ');
            }
        }
    }

    fn trim_line(&mut self) {
        let end = self.text.trim_end_matches(' ').len();
        self.text.truncate(end);
    }

    /// Beginnt eine neue Zeile, wenn in der letzten schon etwas steht.
    fn end_line(&mut self) {
        if self.items > 0 && self.text.ends_with("- ") {
            return;
        }
        self.trim_line();
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
        }
    }

    fn end_paragraph(&mut self) {
        self.end_line();
        if self.items == 0 && !self.text.is_empty() && !self.text.ends_with("\n\n") {
            self.text.push('\n');
        }
    }
}

/// Wohin ein Link im Web führt; `tag` ist alles zwischen `<` und `>`.
fn web_address(tag: &str) -> Option<String> {
    let value = &tag[tag.to_ascii_lowercase().find("href=")? + "href=".len()..];
    let address = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split_whitespace().next()?,
    };
    let address = decode_entities(address.trim());
    (address.starts_with("https://") || address.starts_with("http://")).then_some(address)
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
    fn lines_and_paragraphs_survive() {
        let html = "<style>p{}</style><p>Hallo Anna,</p>\n<p>der <b>Plan</b><br>steht\n hier.</p>\
            <ul><li><p>eins</p></li><li><p>zwei</p></li></ul><hr>\
            <div><b>Von:</b> Bernd</div><div>An: Anna</div>\
            <pre>so  &lt;wie&gt;\r\n  getippt</pre>Gru&szlig;";
        assert_eq!(
            html_to_lines(html),
            "Hallo Anna,\n\nder Plan\nsteht hier.\n\n- eins\n- zwei\n\n\
             ________________________________\nVon: Bernd\nAn: Anna\n\n\
             so  <wie>\n  getippt\n\nGruß"
        );
    }

    #[test]
    fn a_link_names_its_address_unless_it_shows_it() {
        for (html, expected) in [
            (
                "<a class=x href=\"https://a.example/?b=1&amp;c=2\">Zum Plan</a>.",
                "Zum Plan <https://a.example/?b=1&c=2>.",
            ),
            (
                "<A HREF='https://a.example'>https://a.example</A>",
                "https://a.example",
            ),
            ("<a href=https://a.example><img src=x></a>", ""),
            ("<a href=\"mailto:a@b.example\">Anna</a>", "Anna"),
            ("<a href=>leer</a><a href=\"offen", "leer"),
        ] {
            assert_eq!(html_to_lines(html), expected, "{html}");
        }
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

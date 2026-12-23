//! Einwahl einer Online-Besprechung im Text eines Termins.
//!
//! Exchange schreibt den Beitrittslink samt Kennung und Einwahlnummern als
//! eigenen Block ans Ende der Beschreibung, eingerahmt von zwei Linien aus
//! Unterstrichen. Fehlt der Block nach einer Änderung der Beschreibung, ist
//! der Termin keine Online-Besprechung mehr. Der Kern trennt ihn deshalb vom
//! eigenen Text: Das Formular bekommt nur den eigenen Text, und beim Senden
//! hängt der Kern den Block, wie er beim Anbieter steht, wieder an.

/// Klasse des Blocks, wie Teams ihn schreibt.
const BLOCK_CLASS: &str = "me-email-text";
/// Beitrittslinks, falls die Klasse fehlt.
const JOIN_LINKS: &[&str] = &[
    "https://teams.microsoft.com/l/meetup-join/",
    "https://teams.microsoft.com/meet/",
    "https://teams.live.com/meet/",
];
/// So viele Unterstriche hintereinander gelten als Trennlinie.
const RULE: &str = "______________________________";

/// Beschreibung ohne die Einwahl und die Einwahl selbst, beides HTML.
#[derive(Debug, PartialEq, Eq)]
pub struct Split {
    pub text: String,
    pub block: String,
}

/// Trennt die Einwahl vom eigenen Text; `None`, wenn keine zu finden ist.
pub fn split(html: &str) -> Option<Split> {
    // Groß- und Kleinschreibung der Tags ist egal; ASCII behält die Stellen.
    let lower = html.to_ascii_lowercase();
    let marker = lower
        .rfind(BLOCK_CLASS)
        .or_else(|| JOIN_LINKS.iter().filter_map(|link| lower.find(link)).min())?;

    let rule_before = lower[..marker].rfind(RULE);
    let rule_after = lower[marker..].find(RULE).map(|at| marker + at);
    let (start, end) = match rule_before.and_then(|at| block_start(&lower, at)) {
        Some(start) => {
            let end = rule_after
                .and_then(|at| block_end(&lower, at))
                .unwrap_or_else(|| document_end(&lower));
            (start, end)
        }
        // Ohne Linie davor: der Block selbst bis zum Ende bzw. nur der Link.
        None if lower.contains(BLOCK_CLASS) => (lower[..marker].rfind('<')?, document_end(&lower)),
        None => {
            let start = lower[..marker].rfind("<a")?;
            let end = marker + lower[marker..].find("</a>")? + "</a>".len();
            (start, end)
        }
    };
    (start < end).then(|| Split {
        text: format!("{}{}", &html[..start], &html[end..]),
        block: html[start..end].to_owned(),
    })
}

/// Neue Beschreibung mit der Einwahl aus `current`, dem Stand beim Anbieter.
pub fn keep_block(new: &str, current: &str) -> String {
    match split(current) {
        Some(Split { block, .. }) if split(new).is_none() => format!("{new}{block}"),
        _ => new.to_owned(),
    }
}

/// Beginn des Absatzes, in dem die Trennlinie bei `at` steht.
fn block_start(lower: &str, at: usize) -> Option<usize> {
    ["<div", "<p"]
        .iter()
        .filter_map(|tag| lower[..at].rfind(tag))
        .max()
}

/// Ende des Absatzes, in dem die Trennlinie bei `at` steht.
fn block_end(lower: &str, at: usize) -> Option<usize> {
    ["</div>", "</p>"]
        .iter()
        .filter_map(|tag| lower[at..].find(tag).map(|end| at + end + tag.len()))
        .min()
}

fn document_end(lower: &str) -> usize {
    lower
        .rfind("</body>")
        .or_else(|| lower.rfind("</html>"))
        .unwrap_or(lower.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEAMS: &str = include_str!("../fixtures/graph/teams_body.html");

    #[test]
    fn separates_own_text_from_the_join_block() {
        let Split { text, block } = split(TEAMS).unwrap();
        assert!(text.contains("Passt euch 12 Uhr?"));
        assert!(!text.contains("meetup-join"));
        assert!(!text.contains("____"));
        assert!(text.trim_end().ends_with("</html>"));
        assert!(block.starts_with("<div style=\"width:100%; height:20px\">"));
        assert!(block.ends_with("</div>"));
        assert!(block.contains("meetup-join"));
        // Der Block ist für sich vollständig: so viele Enden wie Anfänge.
        assert_eq!(
            block.matches("<div").count(),
            block.matches("</div>").count()
        );
    }

    #[test]
    fn puts_the_block_back_once() {
        let kept = keep_block("<p>Neue Agenda – mit Ümläuten</p>", TEAMS);
        assert!(kept.starts_with("<p>Neue Agenda – mit Ümläuten</p><div"));
        assert_eq!(kept.matches("meetup-join").count(), 1);
        assert_eq!(keep_block(&kept, TEAMS), kept);
        assert_eq!(keep_block("<p>x</p>", "<p>ohne Einwahl</p>"), "<p>x</p>");
    }

    #[test]
    fn works_without_rules_or_class() {
        let class_only = "<body><p>Text</p><div class=\"me-email-text\">Beitreten</div></body>";
        let parts = split(class_only).unwrap();
        assert_eq!(parts.text, "<body><p>Text</p></body>");
        assert_eq!(parts.block, "<div class=\"me-email-text\">Beitreten</div>");

        let link = "<p>Hier: <a href=\"https://teams.microsoft.com/meet/123?p=x\">Los</a>.</p>";
        let parts = split(link).unwrap();
        assert_eq!(parts.text, "<p>Hier: .</p>");
        assert!(parts.block.starts_with("<a href"));

        assert_eq!(split("<p>Nur Text</p>"), None);
        assert_eq!(split(""), None);
    }
}

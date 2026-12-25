//! Mensch oder automatisch? Entscheidet allein anhand der Adresse; wen das
//! falsch einordnet, den sortiert man in „Angekommen“ von Hand um
//! (`sender_group`). Oberfläche und Mail-Regeln nutzen dieselbe Fassung.

/// Wörter im vorderen Teil einer Adresse, an denen man automatische Absender
/// erkennt. „info“, „kontakt“ oder „support“ fehlen mit Absicht: Dahinter
/// sitzen oft Menschen, und eine übersehene Nachricht wiegt schwerer als eine
/// automatische zu viel.
const AUTOMATIC_WORDS: &[&str] = &[
    "alert",
    "alerts",
    "auto",
    "automated",
    "benachrichtigung",
    "benachrichtigungen",
    "billing",
    "bounce",
    "bounces",
    "buchhaltung",
    "daemon",
    "digest",
    "invoice",
    "invoices",
    "mailer",
    "marketing",
    "news",
    "newsletter",
    "notification",
    "notifications",
    "notify",
    "postmaster",
    "rechnung",
    "rechnungen",
    "system",
    "ticket",
    "tickets",
    "ticketsystem",
    "updates",
];

/// „noreply“, „do_not_reply“, „nicht-antworten“ usw.: das zweite Wort und was
/// davor stehen kann, getrennt durch höchstens ein Zeichen.
// check:texts aus: Wörter zum Erkennen, in jeder Sprache dieselben
const NO_REPLY: &[(&str, &[&str])] = &[
    ("reply", &["no", "not", "dont", "never"]),
    ("antwort", &["keine", "nicht"]),
];

/// Schreibt von dieser Adresse vermutlich ein Mensch?
pub fn looks_like_person(address: &str) -> bool {
    let address = address.trim().to_lowercase();
    let local = address.split('@').next().unwrap_or_default();
    !local.is_empty()
        && !refuses_replies(local)
        && !local
            .split(|c: char| !c.is_alphabetic())
            .any(|word| AUTOMATIC_WORDS.contains(&word))
}

fn refuses_replies(local: &str) -> bool {
    NO_REPLY.iter().any(|(word, refusals)| {
        local.match_indices(word).any(|(at, _)| {
            let before = &local[..at];
            let before = before.strip_suffix(['.', '_', '-']).unwrap_or(before);
            refusals.iter().any(|r| before.ends_with(r))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_people_from_machines() {
        for person in [
            "anna.berger@example.org",
            "info@example.org",
            "support@example.org",
            "newsom@example.org",
            "Ben.Hoff+projekt@example.org",
            "reply@example.org",
        ] {
            assert!(looks_like_person(person), "{person}");
        }
        for machine in [
            "noreply@example.org",
            "No-Reply.shop@example.org",
            "do_not_reply@example.org",
            "nicht-antworten@example.org",
            "team-newsletter@example.org",
            "Buchhaltung@example.org",
            "notifications+42@example.org",
            " ",
            "",
        ] {
            assert!(!looks_like_person(machine), "{machine}");
        }
    }
}

//! Texte zur Anmeldung: Fehler, Einrichtung und die Seite, auf der der Browser
//! danach landet.

use super::language;
use crate::language::Language::{De, En};

// ---------- Fehler ----------

pub fn denied(description: &str, error: &str) -> String {
    match language() {
        De => format!("Anmeldung abgelehnt: {description} ({error})"),
        En => format!("Sign-in declined: {description} ({error})"),
    }
}

pub fn timed_out(minutes: u64) -> String {
    match language() {
        De => format!("Keine Rückmeldung aus dem Browser innerhalb von {minutes} Minuten"),
        En => format!("No response from the browser within {minutes} minutes"),
    }
}

pub fn cancelled() -> &'static str {
    match language() {
        De => "Anmeldung abgebrochen",
        En => "Sign-in cancelled",
    }
}

pub fn signed_out() -> &'static str {
    match language() {
        De => "Nicht angemeldet",
        En => "Not signed in",
    }
}

/// Womit eine laufende Aufgabe endet, wenn sich jemand abmeldet.
pub fn signed_out_meanwhile() -> &'static str {
    match language() {
        De => "Abgemeldet",
        En => "Signed out",
    }
}

pub fn reauth_required() -> &'static str {
    match language() {
        De => "Anmeldung abgelaufen, bitte neu anmelden",
        En => "Sign-in expired, please sign in again",
    }
}

pub fn consent_required() -> &'static str {
    match language() {
        De => "Dafür fehlt noch deine Zustimmung bei Microsoft",
        En => "Microsoft still needs your consent for this",
    }
}

/// `reason` kommt von Microsoft.
pub fn admin_consent_required(reason: &str) -> String {
    match language() {
        De => format!("Deine Organisation muss Daylane erst freigeben: {reason}"),
        En => format!("Your organisation has to approve Daylane first: {reason}"),
    }
}

pub fn google_denied() -> &'static str {
    match language() {
        De => "Du hast die Anmeldung bei Google abgebrochen oder Daylane den Zugriff nicht erlaubt",
        En => "You cancelled signing in with Google or didn’t allow Daylane access",
    }
}

pub fn google_blocked_by_admin() -> &'static str {
    match language() {
        De => "Deine Organisation erlaubt Daylane keinen Zugriff auf ihre Google-Konten",
        En => "Your organisation doesn’t allow Daylane to access its Google accounts",
    }
}

/// Sagt auch, was hilft: Google zeigt die Häkchen beim nächsten Mal wieder.
pub fn gmail_not_allowed() -> &'static str {
    match language() {
        De => {
            "Daylane braucht Zugriff auf Gmail. Melde dich noch einmal an und setze bei Google \
             das Häkchen für Gmail"
        }
        En => {
            "Daylane needs access to Gmail. Sign in again and tick the box for Gmail on Google’s \
             page"
        }
    }
}

/// Ohne Punkt am Ende, die Oberfläche hängt noch einen Satz an.
pub fn other_account(expected: &str, found: &str) -> String {
    match language() {
        De => format!("Im Browser war {found} angemeldet, erwartet war {expected}"),
        En => format!("The browser was signed in as {found}, but {expected} was expected"),
    }
}

pub fn network(reason: &str) -> String {
    match language() {
        De => format!("Netzwerkfehler: {reason}"),
        En => format!("Network error: {reason}"),
    }
}

pub fn invalid_response(details: &str) -> String {
    match language() {
        De => format!("Unerwartete Antwort: {details}"),
        En => format!("Unexpected response: {details}"),
    }
}

pub fn token_response(reason: &str) -> String {
    match language() {
        De => format!("Token-Antwort: {reason}"),
        En => format!("Token response: {reason}"),
    }
}

pub fn no_refresh_token() -> &'static str {
    match language() {
        De => "kein Refresh-Token erhalten",
        En => "no refresh token received",
    }
}

pub fn no_refresh_token_from_microsoft() -> &'static str {
    match language() {
        De => "kein Refresh-Token erhalten (fehlt offline_access?)",
        En => "no refresh token received (is offline_access missing?)",
    }
}

pub fn profile_unavailable(reason: &str) -> String {
    match language() {
        De => format!("Profil nicht abrufbar: {reason}"),
        En => format!("Could not load the profile: {reason}"),
    }
}

pub fn keyring_unavailable(reason: &str) -> String {
    match language() {
        De => format!("Schlüsselbund nicht verfügbar: {reason}"),
        En => format!("Keyring unavailable: {reason}"),
    }
}

/// Vor dem Grund, wenn die Anmeldung am Schlüsselbund scheitert.
pub fn keyring(reason: &str) -> String {
    match language() {
        De => format!("Schlüsselbund: {reason}"),
        En => format!("Keyring: {reason}"),
    }
}

pub fn only_secret_service() -> &'static str {
    match language() {
        De => "Nur der Secret Service unter Linux wird unterstützt",
        En => "Only the Secret Service on Linux is supported",
    }
}

pub fn local_port(reason: &str) -> String {
    match language() {
        De => format!("Lokaler Port für die Rückleitung: {reason}"),
        En => format!("Local port for the redirect: {reason}"),
    }
}

pub fn browser_failed(reason: &str) -> String {
    match language() {
        De => format!("Browser konnte nicht geöffnet werden: {reason}"),
        En => format!("Could not open the browser: {reason}"),
    }
}

// ---------- Einrichtung ----------

pub fn client_id_missing() -> &'static str {
    match language() {
        De => "Keine Client-ID eingerichtet",
        En => "No client ID set up",
    }
}

pub fn config_unreadable(reason: &str) -> String {
    match language() {
        De => format!("Konfigurationsdatei nicht lesbar: {reason}"),
        En => format!("Could not read the configuration file: {reason}"),
    }
}

pub fn client_id_invalid(value: &str) -> String {
    match language() {
        De => format!("Client-ID ist keine GUID: {value}"),
        En => format!("Client ID is not a GUID: {value}"),
    }
}

pub fn tenant_invalid(value: &str) -> String {
    match language() {
        De => format!("Tenant ungültig: {value}"),
        En => format!("Invalid tenant: {value}"),
    }
}

pub fn client_id_fixed() -> &'static str {
    match language() {
        De => "Die Client-ID ist für alle Konten vorgegeben",
        En => "The client ID is set for all accounts",
    }
}

pub fn google_missing() -> &'static str {
    match language() {
        De => "Die Anmeldung bei Google ist nicht eingerichtet",
        En => "Signing in with Google isn’t set up",
    }
}

pub fn google_client_id_invalid(value: &str) -> String {
    match language() {
        De => format!("Keine Client-ID von Google: {value}"),
        En => format!("Not a Google client ID: {value}"),
    }
}

// ---------- Seite im Browser ----------

/// Überschrift und Text einer Seite.
pub type Page = (&'static str, &'static str);

pub fn page_success() -> Page {
    match language() {
        De => (
            "Anmeldung abgeschlossen",
            "Du kannst dieses Fenster schließen und zu Daylane zurückkehren.",
        ),
        En => (
            "Sign-in complete",
            "You can close this window and return to Daylane.",
        ),
    }
}

pub fn page_denied() -> Page {
    match language() {
        De => (
            "Anmeldung abgebrochen",
            "Die Anmeldung wurde nicht abgeschlossen. Details zeigt Daylane an.",
        ),
        En => (
            "Sign-in cancelled",
            "The sign-in was not completed. Daylane shows the details.",
        ),
    }
}

pub fn page_not_found() -> Page {
    match language() {
        De => ("Nicht gefunden", ""),
        En => ("Not found", ""),
    }
}

pub fn page_bad_request() -> Page {
    match language() {
        De => ("Ungültige Anfrage", ""),
        En => ("Invalid request", ""),
    }
}

#[cfg(test)]
mod tests {
    use crate::auth::{AuthError, ConfigError};
    use crate::texts::tests_support::in_english;

    #[test]
    fn errors_speak_the_language_of_the_app() {
        let errors: [(AuthError, &str, &str); 4] = [
            (
                AuthError::TimedOut(5),
                "Keine Rückmeldung aus dem Browser innerhalb von 5 Minuten",
                "No response from the browser within 5 minutes",
            ),
            (
                AuthError::OtherAccount {
                    expected: "a@example.org".into(),
                    found: "b@example.org".into(),
                },
                "Im Browser war b@example.org angemeldet, erwartet war a@example.org",
                "The browser was signed in as b@example.org, but a@example.org was expected",
            ),
            (
                AuthError::Denied {
                    error: "access_denied".into(),
                    description: "Text von Microsoft".into(),
                },
                "Anmeldung abgelehnt: Text von Microsoft (access_denied)",
                "Sign-in declined: Text von Microsoft (access_denied)",
            ),
            (
                ConfigError::Missing.into(),
                "Keine Client-ID eingerichtet",
                "No client ID set up",
            ),
        ];
        for (error, german, _) in &errors {
            assert_eq!(error.to_string(), *german);
        }
        let _english = in_english();
        for (error, _, english) in &errors {
            assert_eq!(error.to_string(), *english);
        }
    }
}

# Sicherheitskonzept

Stand: Version 0.5.0, Dezember 2026. Dieses Dokument beschreibt Schutzbedarf,
Bedrohungen, die umgesetzten Maßnahmen mit Verweis auf den Code, die
verbleibenden Risiken und wie die Sicherheit laufend geprüft wird. Die
Architektur steht in [architektur.md](architektur.md), der Datenschutz in
[datenschutz.md](datenschutz.md).

## Geltungsbereich und Schutzbedarf

Daylane ist ein lokaler Client für die Microsoft-365-Konten und IMAP-Postfächer
eines einzelnen Benutzers. Es betreibt keinen Server, speichert keine Daten bei
Dritten und hat keine eigenen Benutzerkonten. Schützenswert sind:

| Schutzobjekt | Vertraulichkeit | Integrität | Verfügbarkeit |
| --- | --- | --- | --- |
| Refresh- und Access-Token | hoch: Zugriff auf das ganze Postfach | hoch | normal |
| Passwörter der IMAP-Konten | sehr hoch: Zugriff auf das ganze Postfach, ohne App-Passwort oft auf das ganze Konto beim Anbieter | hoch | normal |
| Lokale Kopie von Mails, Terminen, Kontakten, Anhängen | hoch: personenbezogene und geschäftliche Inhalte | normal: Der Anbieter bleibt führend | normal: jederzeit neu abgleichbar |
| Termine im lokalen Kalender eines IMAP-Kontos | hoch | hoch: Es gibt keinen zweiten Stand | hoch: nur auf diesem Rechner, Sicherung siehe [betrieb.md](betrieb.md#mailkonten-über-imap) |
| Noch nicht gesendete Mails und Änderungen (Outbox) | hoch | hoch: dürfen nicht doppelt oder verfälscht ankommen | normal |
| Ausgelieferte Pakete | niedrig | hoch: Lieferkette | normal |

Microsoft 365 selbst, Entra ID, die Mailserver anderer Anbieter und das
Betriebssystem liegen außerhalb des Geltungsbereichs; ihre Kontrollen (MFA,
bedingter Zugriff, Aufbewahrung, Protokollierung) gelten unverändert.

## Bedrohungen und Maßnahmen

| Nr. | Bedrohung | Maßnahmen | Code |
| --- | --- | --- | --- |
| B1 | Bösartige Mail führt Skript aus, liest Daten aus oder ruft Kommandos auf | DOMPurify entfernt Skripte, Ereignis-Attribute, Formulare, Frames und alles, was nachlädt. Anzeige in iframe mit `sandbox="allow-same-origin"` ohne `allow-scripts`. Eigene CSP im Mail-Dokument (`default-src 'none'`). CSP der App ohne `unsafe-eval` und ohne fremde Skriptquellen, `Object.prototype` eingefroren (`src-tauri/scripts/freeze-prototype.js`). Für Stile gilt `'unsafe-inline'`, weil Angular sie zur Laufzeit einfügt; Tauri ergänzt dort deshalb keine Nonces (`dangerousDisableAssetCspModification` nur für `style-src`), für Skripte schon. Testsammlung bösartiger Mails. Gedruckt wird dieselbe bereinigte Mail mit derselben CSP in einer eigenen WebView ohne JavaScript, die keiner Adresse folgt und nichts speichert. | `src/app/features/mail/mail-html.ts`, `mail-body.ts`, `mail-html.spec.ts`, `mail-print.ts`, `src-tauri/src/print.rs`, `src-tauri/tauri.conf.json` |
| B2 | Tracking über externe Bilder (Lesebestätigung, IP-Adresse) | Externe Bilder und CSS-Hintergründe blockiert, Laden erst nach Klick und nur über https, `referrerpolicy="no-referrer"`. Bilder, die an der Mail hängen, kommen über den Kern vom Anbieter und stehen als `data:`-Adresse im Text | `mail-html.ts`, `mail-body.ts` |
| B3 | Link in einer Mail startet Programme oder öffnet lokale Dateien | Kommando `open_link` öffnet nur `http`, `https`, `mailto`. Gespeicherte Anhänge öffnet `open_saved_file` nur im Download-Ordner und nur für Dokument-, Bild- und Textformate, nie Skripte, `.desktop`-Dateien oder Programme. | `src-tauri/src/commands/mod.rs`, `commands/attachments.rs` |
| B4 | Diebstahl von Tokens | Kein Client-Secret (öffentlicher Client). Refresh-Token nur im Schlüsselbund, Access-Token nur im Speicher, beide nie in Datenbank oder Ausgabe. Token nur an die Graph-Basisadresse; Folge-Links vom Server werden auf denselben Ursprung geprüft. Upload-Adressen außerhalb von Graph bekommen kein Token und müssen https sein. | `src-tauri/src/auth/store.rs`, `auth/token.rs`, `graph/http.rs` |
| B5 | Abfangen oder Einschleusen bei der Anmeldung | Authorization Code mit PKCE (`S256`), zufälliger `state`, Empfänger nur auf `127.0.0.1`/`::1`, nur während der Anmeldung, Zeitlimit fünf Minuten, Anfragen mit falschem `state` ändern nichts. Anmeldung im Systembrowser, sodass MFA und bedingter Zugriff greifen und Daylane das Passwort eines Microsoft-Kontos nie sieht. Zu IMAP-Konten siehe B15. | `src-tauri/src/auth/mod.rs`, `auth/loopback.rs`, `auth/pkce.rs`, `auth/tests.rs` |
| B6 | Abhören oder Manipulation im Netz | Nur HTTPS und TLS mit rustls und den Wurzelzertifikaten des Systems (rustls-platform-verifier), kein Abschalten der Zertifikatsprüfung, Zeitlimits für Verbindungen. IMAP nur mit TLS ab dem ersten Byte; SMTP ebenso oder per STARTTLS. Bietet ein Server das nicht an, endet das Gespräch vor der Anmeldung; was er vor der Verschlüsselung angeboten hat, zählt danach nicht | `src-tauri/Cargo.toml`, `auth/mod.rs`, `imap/connection.rs`, `smtp/connection.rs` |
| B7 | Zugriff auf die lokale Kopie (andere Benutzer, gestohlenes oder ausgebautes Laufwerk, Datensicherung) | Datenbank mit SQLCipher verschlüsselt (AES-256), auch WAL- und temporäre Dateien; zufälliger 256-Bit-Rohschlüssel nur im Schlüsselbund; bestehende unverschlüsselte Datenbanken werden beim Start übernommen; Datenordner mit Rechten `0700` | `src-tauri/src/db/crypt.rs`, `db/mod.rs`, `lib.rs` |
| B8 | Kompromittierte WebView missbraucht den Kern | Nur die genutzten Kommandos sind in den Capabilities freigegeben; keine Dateisystem-, Shell- oder HTTP-Plugins für die Oberfläche. Der Kern prüft Argumente selbst. | `src-tauri/capabilities/default.json`, `src-tauri/src/commands/` |
| B9 | Doppelte oder verlorene Mails und Änderungen | Outbox mit gespeicherten Schritten, Markierungen per `transactionId` bzw. MAPI-Eigenschaft, Wiederholung mit wachsendem Abstand, sichtbare Fehler. Bei IMAP trägt jede Mail vor dem ersten Versuch eine feste Message-ID; ist unklar, ob sie hinausging, und steht sie nicht in „Gesendet“, fragt Daylane, statt sie erneut zu senden. Endgültig gelöscht werden nur einzeln benannte Mails (`UID EXPUNGE`) | `src-tauri/src/sync/outbox.rs`, `sync/pending.rs`, `graph/drafts.rs`, `imap/sending.rs`, `imap/changes.rs` |
| B10 | Verwundbare oder gekaperte Abhängigkeit | Lockfiles (`package-lock.json`, `Cargo.lock`), `npm ci` und `--locked` in der CI, Dependabot mit sieben Tagen Wartezeit, `npm audit`, `cargo audit`, `cargo deny`, Dependency Review in Pull Requests | `.github/`, `src-tauri/deny.toml` |
| B11 | Manipulierte Release-Pakete | Pakete werden nur in GitHub Actions gebaut, Actions auf Commit-SHA gepinnt, SHA256-Prüfsummen und signierter Herkunftsnachweis (Artifact Attestation) je Paket, SBOM im Release | `.github/workflows/release.yml` |
| B12 | Secrets im Repository | Keine Secrets nötig; die Client-ID ist öffentlich. gitleaks in der CI über die ganze Historie, GitHub Secret Scanning mit Push Protection | `.github/workflows/security.yml` |
| B13 | Daten oder Aktionen landen beim falschen Konto (etwa privat statt Arbeit) | Jedes Kommando nennt sein Konto, der Kern prüft, ob es angemeldet ist. Nur zwei lesen über alle zugleich (gemeinsamer Posteingang), und jede Zeile daraus trägt ihr Konto, das jede Aktion wieder nennt. Eigene Sitzung und eigenes Token je Konto; Entwürfe ziehen nur auf ausdrückliche Wahl um. Der Absender steht im Formular, Antworten bleiben beim Konto der Mail. Meldet sich ein anderes Konto an als erwartet, ändert sich nichts. Eine Organisation kann mit `tenant` fremde Microsoft-Konten ausschließen, IMAP-Konten nicht | `src-tauri/src/app_state.rs`, `src-tauri/src/accounts/`, `commands/accounts_tests.rs`, `commands/joint.rs`, `commands/joint_tests.rs`, `src/app/features/account/` |
| B14 | Daylane greift über geteilte Postfächer auf mehr zu als gewollt oder verändert dort etwas unbemerkt | Die Berechtigungen dafür fragt es erst an, wenn jemand ein Postfach hinzufügt, und nur die Abrufe dieses Postfachs benutzen sie. Exchange prüft jeden Zugriff; die Adresse wird geprüft und in Graph-Adressen kodiert. Regeln, Meldungen, „gelesen“ beim Öffnen und die Anzeige unter „Alle Konten“ sind dort aus, bis sie jemand einschaltet | `src-tauri/src/accounts/mailbox.rs`, `commands/mailboxes.rs`, `commands/mailboxes_tests.rs`, `auth/microsoft.rs`, `graph/http.rs` |
| B15 | Diebstahl oder Fehlleitung des Passworts eines IMAP-Kontos | Das Passwort steht nur im Schlüsselbund, nie in Datenbank, Einstellungen, Ausgabe oder Fehlermeldungen, und geht nach dem Speichern nie zurück an die Oberfläche. Es geht nur an die Server, die im Fenster stehen, und erst, wenn deren Zertifikat gilt. Die Server kommen aus der eingebauten Liste, von der Domain der Adresse (nur HTTPS, nur Angaben mit TLS, höchstens 256 KB, Zeitlimit zehn Sekunden) oder vom Benutzer. Gmail, iCloud und andere verlangen ein App-Passwort, das sich dort einzeln widerrufen lässt; das Fenster weist darauf hin | `src-tauri/src/commands/mail_accounts.rs`, `mail_servers/`, `imap/connection.rs`, `smtp/connection.rs`, `auth/store.rs` |
| B16 | Bösartiger oder fehlerhafter Mailserver bringt den Kern mit seinen Antworten aus dem Tritt oder schleust Befehle ein | Größe jeder Antwort begrenzt, Fristen für jede; was sich nicht lesen lässt, gilt als Fehler und nie als leeres Postfach. Befehle mit unerlaubten Zeichen gehen nicht hinaus. Mailinhalte durchlaufen dieselbe Bereinigung wie bei Microsoft (B1, B2) | `src-tauri/src/imap/wire.rs`, `imap/line.rs`, `imap/fetch.rs`, `smtp/connection.rs` |

## Zur Client-ID

Die Client-ID einer Entra-App-Registrierung ist kein Geheimnis. Sie steht bei
jeder Anmeldung in der Adresse, die der Browser öffnet. Ein öffentlicher
Client hat kein Secret; Schutz entsteht durch Redirect-URI, PKCE und die
Zustimmung des Benutzers bzw. Administrators. Wer die Anmeldung auf die eigene
Organisation beschränken will, setzt die Registrierung auf „nur diese
Organisation“ und `tenant` auf die eigene Tenant-ID (siehe
[betrieb.md](betrieb.md#entra-app-registrierung)). Eine Client-ID, die jemand für
ein einzelnes Konto einträgt, prüft der Kern auf ihre Form. Angemeldet wird auch
damit nur bei `login.microsoftonline.com`.

## Restrisiken

| Risiko | Bewertung | Umgang |
| --- | --- | --- |
| Wer die entsperrte Sitzung des Benutzers hat, erreicht den Schlüsselbund und damit den Schlüssel der Datenbank. | mittel | Bildschirmsperre und Anmeldung am Rechner schützen den Schlüsselbund; die Verschlüsselung schützt vor allem ruhende Daten (Laufwerk, Sicherungen) |
| Gespeicherte Anhänge, als PDF gesicherte Mails und als Datei gesicherte Mail-Regeln im Download-Ordner verschlüsselt Daylane nicht. | niedrig | Speichern nur auf ausdrücklichen Wunsch; Festplattenverschlüsselung empfohlen |
| Schadsoftware unter dem Benutzerkonto kann den entsperrten Schlüsselbund und die Datenbank lesen. | mittel | Liegt außerhalb dessen, was eine App verhindern kann; Schutz über die Endpunktsicherheit des Rechners |
| Bei IMAP-Konten ohne App-Passwort liegt das normale Passwort des Postfachs im Schlüsselbund. MFA und bedingter Zugriff greifen dabei je nach Anbieter nicht. | mittel | App-Passwort verwenden, wo der Anbieter es bietet; Abmelden entfernt das Passwort aus dem Schlüsselbund |
| Die Angaben unter der Domain einer Mailadresse bestimmt, wer diese Domain oder ihren Webserver kontrolliert. | niedrig | Nur über HTTPS; das Fenster nennt die gefundenen Server vor der Anmeldung |
| Nach entzogenem Zugriff auf ein geteiltes Postfach bleibt die lokale Kopie, bis jemand es entfernt. | mittel | Liegt wie alle Mails verschlüsselt; beim Austritt oder Wechsel das Postfach entfernen, siehe [datenschutz.md](datenschutz.md#löschung) |
| WebKitGTK-Lücken betreffen die Mailanzeige. | mittel | WebKitGTK kommt aus der Distribution und wird mit deren Updates aktualisiert; Mail-HTML läuft zusätzlich ohne Skripte |
| Vier Rust-Crates sind als „unmaintained“ gemeldet (`chrono`, `zbus_names`, `zvariant`, `zvariant_derive`), ohne bekannte Schwachstelle und ohne Ersatz. | niedrig | Als begründete Ausnahme in `deny.toml`, wöchentliche Prüfung durch `cargo audit` |
| Benachrichtigungen zeigen Absender, Betreff und Vorschau auf dem Bildschirm, auch bei gesperrter Sitzung je nach Desktop. | niedrig | Benachrichtigungen lassen sich in den Einstellungen abschalten |
| Ein bereits ausgestelltes Access-Token gilt nach einem Widerruf noch bis zu rund einer Stunde. | niedrig | Eigenschaft von Entra ID; Continuous Access Evaluation des Tenants verkürzt das |

## Sichere Entwicklung

- Jede Änderung an `main` kommt über einen Pull Request mit grüner CI
  (Branch-Regel im Repository).
- CI: Build, Typprüfung, Tests (Rust und Angular), `cargo clippy -D warnings`,
  `cargo fmt --check`.
- Sicherheitsprüfung bei jedem Push, jedem Pull Request und wöchentlich:
  CodeQL (JavaScript/TypeScript, Rust, Actions), `npm audit`, `cargo audit`,
  `cargo deny` (Schwachstellen, Lizenzen, Quellen), gitleaks, Dependency
  Review.
- SBOM im CycloneDX-Format für npm und Cargo bei jedem Lauf und in jedem
  Release.
- Workflows laufen mit nur lesendem Token; Schreibrechte bekommen nur die
  Jobs, die sie brauchen (Release, Attestation, Hochladen der Ergebnisse).
- Sicherheitslücken meldet man privat, siehe [SECURITY.md](../SECURITY.md).

## Bezug zu ISO/IEC 27001:2022 Anhang A

Die Tabelle zeigt, wo das Projekt Nachweise für softwarebezogene Kontrollen
liefert. Organisatorische Kontrollen einer einsetzenden Organisation ersetzt sie
nicht.

| Kontrolle | Nachweis im Projekt |
| --- | --- |
| 5.21 IKT-Lieferkette | Lockfiles, Dependabot, `cargo deny`, SBOM, Herkunftsnachweis |
| 5.32 Geistiges Eigentum | `LICENSE` (GPL-3.0-or-later), Lizenzprüfung der Abhängigkeiten in `cargo deny` und Dependency Review |
| 5.34 Datenschutz | [datenschutz.md](datenschutz.md) |
| 5.37 Dokumentierte Betriebsabläufe | [betrieb.md](betrieb.md) |
| 8.4 Zugang zum Quellcode | Öffentliches Repository, Schreibrecht nur für Maintainer, Branch-Regel für `main` |
| 8.5 Sichere Authentisierung | OAuth 2.0 mit PKCE über Entra ID, MFA und bedingter Zugriff der Organisation; IMAP-Konten mit Passwort oder App-Passwort, nur über TLS |
| 8.8 Technische Schwachstellen | Wöchentliche und ereignisgesteuerte Scans, [SECURITY.md](../SECURITY.md) |
| 8.9 Konfigurationsmanagement | Konfiguration in `config.json`/`settings.json`, Vorgaben im Code, Versionskontrolle |
| 8.10 Löschung von Informationen | Abmelden löscht Tokens, Passwörter und alle Kontodaten, siehe [datenschutz.md](datenschutz.md#löschung) |
| 8.15 Protokollierung | Keine lokalen Logs mit Inhalten; Protokollierung über Entra ID und Microsoft 365 bzw. den Mailanbieter, siehe [betrieb.md](betrieb.md#protokollierung) |
| 8.24 Kryptografie | TLS mit rustls, Datenbank mit SQLCipher (AES-256), Schlüssel, Tokens und Passwörter im Schlüsselbund |
| 8.25 Sicherer Entwicklungslebenszyklus | Abschnitt „Sichere Entwicklung“, [entwicklung.md](entwicklung.md) |
| 8.26 Anforderungen an Anwendungssicherheit | Bedrohungen und Maßnahmen oben |
| 8.28 Sichere Programmierung | Rust ohne `unsafe` im eigenen Code, clippy, CodeQL, Tests für Angriffsfälle |
| 8.29 Sicherheitstests | `auth/tests.rs`, `mail-html.spec.ts`, Tests für fremde Adressen in `graph/http.rs`, für ungültige Zertifikate und fehlende Verschlüsselung in `imap/connection_tests.rs` und `smtp/tests.rs`, Verschlüsselungstests in `db/crypt.rs` |
| 8.32 Änderungsmanagement | Pull Requests, CI, `CHANGELOG.md`, getaggte Releases |

# Sicherheitsrichtlinie

## Unterstützte Versionen

| Version | Sicherheitsupdates |
| --- | --- |
| neueste 0.x-Version | ja |
| ältere Versionen | nein, bitte aktualisieren |

Solange Daylane vor 1.0 steht, erscheinen Sicherheitskorrekturen nur als neue
Version auf dem aktuellen Stand von `main`.

## Sicherheitslücke melden

Bitte **kein öffentliches Issue** anlegen. Sicherheitslücken meldest du
vertraulich über GitHub:

1. Im Repository auf **Security → Report a vulnerability** gehen
   ([direkt](https://github.com/BitShiftDev/daylane/security/advisories/new)).
2. Beschreiben, was betroffen ist, wie es sich nachstellen lässt und welche
   Auswirkung du erwartest. Ein Proof of Concept hilft, echte Postfachdaten
   bitte weglassen.

Wir bestätigen den Eingang innerhalb von drei Werktagen und melden uns mit
einer ersten Einschätzung innerhalb von zehn Werktagen. Eine Korrektur für
kritische und hohe Lücken (CVSS ab 7.0) streben wir innerhalb von 30 Tagen an.
Wir veröffentlichen ein Security Advisory, sobald eine korrigierte Version
verfügbar ist, und nennen dich dort auf Wunsch.

## Was als Sicherheitslücke gilt

Zum Beispiel:

- Ausführung von Skripten oder Kommandos über Mail- oder Terminbeschreibungen
- Umgehung der Sperre für externe Bilder oder Links mit unerlaubten Schemata
- Abfluss von Tokens, Passwörtern oder Postfachdaten an Dritte
- Verbindungen zu Mailservern ohne Verschlüsselung oder mit ungültigem Zertifikat
- Umgehung von PKCE oder `state` bei der Anmeldung
- Lücken in Abhängigkeiten, die in Daylane tatsächlich ausnutzbar sind

Nicht dazu gehören Lücken in Microsoft 365, Entra ID, den Servern anderer
Mailanbieter, WebKitGTK oder dem Betriebssystem selbst; bitte melde sie dem jeweiligen Hersteller.

## Wie Daylane geprüft wird

Bedrohungsmodell, Schutzmaßnahmen und die automatischen Prüfungen (CodeQL,
`cargo audit`, `cargo deny`, `npm audit`, gitleaks, Dependency Review, SBOM)
beschreibt [docs/sicherheitskonzept.md](docs/sicherheitskonzept.md).

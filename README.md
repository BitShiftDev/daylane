# Daylane

Desktop-Client für Linux mit Mail, Kalender und Kontakten eines
Microsoft-365-Kontos. Gebaut mit Tauri 2 (Rust) und Angular 22, lizenziert
unter GPL-3.0-or-later.

![Posteingang mit geöffneter Konversation](docs/screenshots/mail.png)

| Kalender mit Einladung | Kontakte |
| --- | --- |
| ![Wochenansicht mit geöffneter Einladung](docs/screenshots/calendar.png) | ![Kontaktliste mit den Details eines Kontakts](docs/screenshots/contacts.png) |
| **Neue Mail mit Adressvorschlägen** | **Dunkles Design** |
| ![Schreibformular mit Adressvorschlag](docs/screenshots/compose.png) | ![Mail mit Anhängen im dunklen Design](docs/screenshots/mail-dark.png) |

<sub>Alle Bilder stammen aus dem Demo-Modus mit erfundenen Daten.</sub>

## Was Daylane kann

- **Mail:** Ordner, Konversationen, Lesen mit abgesicherter HTML-Anzeige,
  Schreiben, Antworten, Weiterleiten, Entwürfe, Anhänge, lokale Suche und
  Suche beim Anbieter, Archivieren, Verschieben, Kennzeichnen
- **Kalender:** Tag, Woche, Monat; Termine anlegen, ändern, löschen,
  Einladungen beantworten, Serien, Erinnerungen
- **Kontakte:** Ordner, Suche, Anlegen, Bearbeiten, Löschen,
  Adressvorschläge beim Schreiben
- **Offline:** Abgeglichene Daten bleiben lesbar; Änderungen warten in einer
  Outbox und gehen nach, sobald die Verbindung zurück ist
- **Verschlüsselt:** Die lokale Kopie liegt in einer mit SQLCipher
  verschlüsselten Datenbank, Schlüssel und Tokens im Schlüsselbund
- **Kein eigener Server, keine Telemetrie:** Daylane spricht nur mit
  Microsoft Entra ID (Anmeldung) und Microsoft Graph

## Installation

Release-Pakete (`.deb`, `.rpm`, AppImage für x86-64) stehen unter
[Releases](https://github.com/BitShiftDev/daylane/releases), jeweils mit
SHA256-Prüfsummen, SBOM und Herkunftsnachweis. Prüfen vor der Installation:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify Daylane_0.1.0_amd64.deb --repo BitShiftDev/daylane
```

Voraussetzungen, Entra-App-Registrierung, Konfiguration und Speicherorte
beschreibt [docs/betrieb.md](docs/betrieb.md).

## Schnellstart für Entwickler

```bash
npm ci
npm run tauri dev       # App mit Rust-Kern, braucht eine Client-ID
npm run start:demo      # nur Oberfläche mit erfundenen Daten, http://localhost:1420
```

Build, Tests, Demo-Modus und Release-Ablauf stehen in
[docs/entwicklung.md](docs/entwicklung.md).

## Dokumentation

| Dokument | Inhalt |
| --- | --- |
| [docs/architektur.md](docs/architektur.md) | Komponenten, Datenflüsse, Vertrauensgrenzen |
| [docs/betrieb.md](docs/betrieb.md) | Installation, Entra-Registrierung, Konfiguration, Speicherorte, Deinstallation |
| [docs/sicherheitskonzept.md](docs/sicherheitskonzept.md) | Bedrohungsmodell, Schutzmaßnahmen, Restrisiken, Prüfwerkzeuge |
| [docs/datenschutz.md](docs/datenschutz.md) | Verarbeitete Daten, Speicherung, Löschung, technische und organisatorische Maßnahmen |
| [docs/funktionen.md](docs/funktionen.md) | Abruf, Outbox, Kalender, Kontakte, Suche im Detail |
| [docs/entwicklung.md](docs/entwicklung.md) | Entwickeln, Tests, CI, Releases |
| [SECURITY.md](SECURITY.md) | Sicherheitslücken melden |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Mitarbeiten |
| [CHANGELOG.md](CHANGELOG.md) | Änderungen je Version |

Projektplan und Mockup aus der Entstehung liegen in
[docs/planung/](docs/planung/).

## Sicherheit

Sicherheitslücken bitte nicht als öffentliches Issue melden, sondern wie in
[SECURITY.md](SECURITY.md) beschrieben über die private Meldung bei GitHub.

## Lizenz

Daylane ist freie Software: Du kannst es unter den Bedingungen der GNU General
Public License, wie von der Free Software Foundation veröffentlicht, weitergeben
und/oder verändern, entweder gemäß Version 3 der Lizenz oder (nach deiner Wahl)
jeder späteren Version (`GPL-3.0-or-later`).

Daylane wird in der Hoffnung verbreitet, dass es nützlich ist, aber OHNE JEDE
GEWÄHRLEISTUNG, sogar ohne die implizite Gewährleistung der MARKTREIFE oder der
EIGNUNG FÜR EINEN BESTIMMTEN ZWECK. Den vollständigen Lizenztext enthält
[`LICENSE`](LICENSE).

Daylane ist kein Produkt von Microsoft und steht in keiner Verbindung zu
Microsoft. Microsoft 365, Outlook und Entra sind Marken von Microsoft.

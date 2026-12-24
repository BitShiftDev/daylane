# Daylane

<p>
  <img src="src/assets/mascot/dayli-gross-winkt.svg" alt="Dayli, ein kleiner Postvogel in Pixelgrafik, hält einen Brief hoch." width="96" height="102">
</p>

Desktop-Client für Linux mit Mail, Kalender und Kontakten aus einem oder
mehreren Microsoft-365-Konten. Gebaut mit Tauri 2 (Rust) und Angular 22, lizenziert
unter GPL-3.0-or-later.

![Der Tag als Zeitspur, darunter die offenen Mails](docs/screenshots/mail.png)

| Mail lesen und einplanen | Woche mit Einladung |
| --- | --- |
| ![Geöffnete Mail, daneben freie Lücken im Kalender](docs/screenshots/reading.png) | ![Sieben gestapelte Tagesspuren mit geöffneter Einladung](docs/screenshots/calendar.png) |
| **Person: offen, kommt, bisher** | **Dunkles Design** |
| ![Mails und Termine mit einer Person](docs/screenshots/people.png) | ![Zeitspur und offene Mails im dunklen Design](docs/screenshots/mail-dark.png) |
| **Klassische Oberfläche, in den Einstellungen wählbar** | **Ein Suchfeld für alles (Strg+K)** |
| ![Ordner, Mailliste und Lesebereich nebeneinander](docs/screenshots/classic.png) | ![Suchfeld über der klassischen Oberfläche mit Ordnern, Personen und Mails](docs/screenshots/classic-search.png) |
| **Kalender in der klassischen Oberfläche** | **Mail-Regeln** |
| ![Woche mit Seitenleiste und Monatsübersicht](docs/screenshots/classic-calendar.png) | ![Liste der Mail-Regeln in den Einstellungen](docs/screenshots/rules.png) |
| **Alle Konten in einem Posteingang** | **Wann haben die anderen Zeit?** |
| ![Gemeinsamer Posteingang mit geöffnetem Umschalter für Konten und geteilte Postfächer](docs/screenshots/accounts.png) | ![Terminformular mit den Zeiten der Teilnehmenden und Vorschlägen](docs/screenshots/attendees.png) |

<sub>Alle Bilder stammen aus dem Demo-Modus mit erfundenen Daten.</sub>

## Was Daylane kann

- **Zeitspur:** Der Tag läuft über die ganze Breite, darunter liegen die Mails,
  um die sich noch niemand gekümmert hat. Eine Mail lässt sich in eine freie
  Lücke im Kalender legen. Wer es gewohnter mag, wählt in den Einstellungen die
  klassische Oberfläche
- **Mail:** Ordner, Konversationen, Lesen mit abgesicherter HTML-Anzeige,
  Schreiben, Antworten, Weiterleiten, Entwürfe, Anhänge, Bilder im Text,
  Signatur, Senden rückgängig machen oder später senden, lokale Suche und
  Suche beim Anbieter, Archivieren, Verschieben, Kennzeichnen,
  Abwesenheitsnotiz
- **Mehrere Konten:** Private und Konten beliebig vieler Organisationen
  nebeneinander, mit eigener Signatur, oben im Fenster umschaltbar oder alle
  zusammen in einem Posteingang, einem Kalender und einer Suche
- **Geteilte Postfächer:** Lesen, ablegen und im Namen des Postfachs senden, im
  selben Umschalter
- **Ordner und Druck:** Ordner anlegen, umbenennen und löschen; Mails drucken
  oder als PDF sichern
- **Mail-Regeln:** Neue Mails verschieben, archivieren, kennzeichnen oder mit
  Kategorien versehen, mit Vorschau vor dem Speichern, Verlauf und
  „Rückgängig“; auch für vorhandene Mails. Vorschläge für Regeln sind
  abschaltbar, die Regeln liegen nur auf dem Gerät
- **Kalender:** Tag, Woche, Monat; Termine anlegen, ändern, löschen,
  Einladungen beantworten, Serien, Teams-Besprechungen, freie Zeiten der
  Teilnehmenden, Erinnerungen
- **Kontakte:** Ordner, Suche, Anlegen, Bearbeiten, Löschen,
  Adressvorschläge beim Schreiben
- **Eigene Farben:** Die Farben der Oberfläche lassen sich in den Einstellungen
  ändern, getrennt für hell und dunkel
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
gh attestation verify Daylane_0.3.1_amd64.deb --repo BitShiftDev/daylane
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

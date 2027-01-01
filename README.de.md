<p align="center">
  <img src="src-tauri/icons/icon.svg" width="112" alt="">
</p>

<h1 align="center">Daylane</h1>

<p align="center">
  <strong>Mails und Termine in einer gemeinsamen Spur.</strong><br>
  Desktop-Client für Microsoft 365 und IMAP-Postfächer unter Linux: offline lesbar, lokal verschlüsselt, ohne Telemetrie.
</p>

<p align="center">
  <a href="https://github.com/BitShiftDev/daylane/releases/latest"><strong>Herunterladen</strong></a>
  · <a href="https://bitshiftdev.de/daylane">Website</a>
  · <a href="ROADMAP.md">Roadmap</a>
  · <a href="#dokumentation">Dokumentation</a>
  · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/BitShiftDev/daylane/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fbitshiftdev.de%2Fdownloads%2Fdaylane.json" alt="Downloads"></a>
</p>

![Eine Mail wird aus „Angekommen“ in die freie Lücke um 10:30 Uhr gezogen und hängt dann als Zettel unter den Terminen des Tages](docs/screenshots/einplanen.gif)

Eine Mail ist oft eine Aufgabe, die Zeit braucht. Der Kalender, in dem diese Zeit
steht, liegt meist in einer anderen Ansicht. In Daylane läuft der Tag oben über
die ganze Breite, darunter liegen die Mails, um die sich noch niemand gekümmert
hat. Zieh eine Mail in eine freie Lücke, und sie hat ihren Platz im Tag.

**Passt zu dir,** wenn du unter Linux arbeitest und deine Mails als Teil des Tages
planen willst, mit Konten bei Microsoft 365, Postfächern anderer Anbieter oder beidem.

**Passt noch nicht,** wenn du Kalender und Kontakte von einem anderen Anbieter als
Microsoft brauchst oder Windows oder macOS nutzt.

Die Oberfläche gibt es auf Deutsch und Englisch, umschaltbar in den Einstellungen.

| Freie Lücken neben jeder Mail | Die Woche als sieben Spuren |
| --- | --- |
| ![Geöffnete Mail, daneben Vorschläge für freie Zeiten im Kalender](docs/screenshots/reading.png) | ![Sieben gestapelte Tagesspuren mit geöffneter Einladung](docs/screenshots/calendar.png) |
| **Alle Konten in einem Posteingang** | **Auf Wunsch klassisch mit Ordnern und Liste** |
| ![Gemeinsamer Posteingang mit geöffnetem Umschalter für Konten und geteilte Postfächer](docs/screenshots/accounts.png) | ![Ordner, Mailliste und Lesebereich nebeneinander](docs/screenshots/classic.png) |

<sub>Alle Bilder stammen aus dem Demo-Modus mit erfundenen Daten. Weitere stehen in
[docs/funktionen.md](docs/funktionen.md).</sub>

## Was Daylane kann

- **Zeitspur:** Der Tag läuft über die ganze Breite, darunter liegen die Mails,
  um die sich noch niemand gekümmert hat. Eine Mail lässt sich in eine freie
  Lücke im Kalender legen. Wer es gewohnter mag, wählt in den Einstellungen die
  klassische Oberfläche
- **Mail:** Ordner, Konversationen, Lesen mit abgesicherter HTML-Anzeige,
  Schreiben, Antworten, Weiterleiten, Entwürfe, Anhänge, Bilder im Text,
  Signaturen, Senden rückgängig machen oder später senden, lokale Suche und
  Suche beim Anbieter, Archivieren, Verschieben, Kennzeichnen,
  Abwesenheitsnotiz
- **Postfächer über IMAP:** GMX, WEB.DE, Gmail, iCloud, der eigene Webhoster und
  andere, mit Lesen, Ordnen, Schreiben, Entwürfen, Regeln und Suche. Kontakte
  und Kategorien gibt es dort nicht; ein Kalender, der nur auf dem Rechner liegt, lässt
  sich je Konto einschalten
- **Mehrere Konten:** Private und Konten beliebig vieler Organisationen
  nebeneinander, oben im Fenster umschaltbar oder alle zusammen in einem
  Posteingang, einem Kalender und einer Suche
- **Signaturen:** Beliebig viele, jede mit einem Namen. Für jedes Konto wählst du
  eine für neue Mails und eine für Antworten, und beim Schreiben wechselst du sie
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
  verschlüsselten Datenbank, Schlüssel, Tokens und Passwörter im Schlüsselbund
- **Kein eigener Server, keine Telemetrie:** Daylane spricht nur mit
  Microsoft Entra ID (Anmeldung) und Microsoft Graph und bei Konten über IMAP mit
  deinem Mailanbieter

## Installation

Pakete für x86-64 stehen unter
[Releases](https://github.com/BitShiftDev/daylane/releases), jeweils mit
SHA256-Prüfsummen, SBOM und Herkunftsnachweis. Daylane braucht ein Linux ab
Ubuntu 24.04, Debian 13, Fedora 40 oder vergleichbar und einen Schlüsselbund,
etwa GNOME Keyring oder KWallet.

```bash
# Prüfen
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify Daylane_*_amd64.deb --repo BitShiftDev/daylane

# Installieren
sudo apt install ./Daylane_*_amd64.deb      # Debian, Ubuntu
sudo dnf install ./Daylane-*.x86_64.rpm   # Fedora
chmod +x Daylane_*_amd64.AppImage && ./Daylane_*_amd64.AppImage
```

Daylane aktualisiert sich nicht selbst, neue Versionen kommen als Paket. Viele
Firmen und Hochschulen lassen neue Programme erst nach einer Freigabe durch die
IT zu; Daylane zeigt dann den Link dafür. Das und die Entra-App-Registrierung,
Konfiguration und Speicherorte beschreibt [docs/betrieb.md](docs/betrieb.md).

## Roadmap

Geplant sind Gmail und Google Kalender mit Anmeldung bei Google, Kalender und Kontakte
über CalDAV und CardDAV sowie das Senden unter Alias-Adressen. Mehr dazu in
[ROADMAP.md](ROADMAP.md).

## Schnellstart für Entwickler

```bash
npm ci
npm run tauri dev       # App mit Rust-Kern, braucht eine Client-ID
npm run start:demo      # nur Oberfläche mit erfundenen Daten, http://localhost:1420
```

Daylane besteht aus einem Kern in Rust (Tauri 2) und einer Oberfläche in
Angular 22. Build, Tests, Demo-Modus und Release-Ablauf stehen in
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
| [ROADMAP.md](ROADMAP.md) | Was als Nächstes kommt |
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

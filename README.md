# Daylane

Desktop-Client für Linux mit Mail, Kalender und Kontakten eines Microsoft-365-Kontos.
Gebaut mit Tauri 2 (Rust) und Angular 22.

## Entwickeln

```bash
npm install
npm run tauri dev
```

## Anmeldung einrichten

Daylane braucht die Client-ID einer App-Registrierung in Microsoft Entra
(öffentlicher Client, Plattform „Mobile und Desktop“, Redirect-URI
`http://localhost`). Eingetragen wird sie in
`~/.config/io.github.BitShiftDev.daylane/config.json`:

```json
{ "clientId": "00000000-0000-0000-0000-000000000000", "tenant": "common" }
```

`tenant` ist optional (`common`, `organizations`, `consumers`, Tenant-ID oder
Domain). Die Umgebungsvariablen `DAYLANE_CLIENT_ID` und `DAYLANE_TENANT` haben
Vorrang vor der Datei. Ohne Client-ID startet die App und zeigt diesen Hinweis.

Das Refresh-Token liegt im Schlüsselbund (Secret Service), das Access-Token nur
im Speicher. Abmelden löscht beides und alle Daten des Kontos aus der Datenbank.

## Abruf und Anzeige

Solange die App läuft, fragt sie Ordner, Posteingang und gesendete Elemente
jede Minute ab; neue Mails erscheinen ohne Klick. Die Texte der 50 neuesten
Mails im Posteingang und der 20 neuesten gesendeten werden danach vorab
gespeichert und sind offline lesbar, alle anderen werden beim Öffnen geholt und
ebenfalls gespeichert.

Die Mailliste fasst Mails nach Konversation zusammen (`conversationId` von
Graph); der Knopf neben dem Ordnernamen schaltet auf einzelne Mails um. Eine
Zeile steht für die neueste Mail der Konversation im Ordner und zählt alle
Mails der Konversation aus den abgeglichenen Ordnern, ohne Gelöschte und Junk
(außer man sieht gerade einen dieser Ordner an). Der Lesebereich zeigt den
Verlauf, älteste Mail oben; aufgeklappt sind die neueste und die ungelesenen,
ihre Texte werden erst beim Aufklappen geladen.

Mail-HTML ist fremder Inhalt und wird dreifach abgesichert:

- DOMPurify entfernt Skripte, Ereignis-Attribute, Formulare, Frames und
  alles, was nachlädt (`src/app/features/mail/mail-html.ts`).
- Angezeigt wird in einem iframe mit `sandbox="allow-same-origin"`, also ohne
  Skripte, Formulare, Popups und Navigation. `allow-same-origin` dient nur dazu,
  Klicks auf Links abzufangen.
- Das Mail-Dokument hat eine eigene Content Security Policy
  (`default-src 'none'`). Externe Bilder lädt es erst nach Klick auf
  „Bilder laden“, und nur über https.

Links öffnet das Kommando `open_link` im Systembrowser, aber nur für `http`,
`https` und `mailto`.

## Tests

```bash
cd src-tauri && cargo test
```

```bash
npm test -- --watch=false
```

Rust: Anmeldung und Graph-Client werden gegen nachgebaute Server (wiremock)
getestet, Sync und Parser gegen die Testdaten in `src-tauri/fixtures/graph`.

Angular: Vitest mit jsdom und Angular Testing Library, Testdateien als
`*.spec.ts` neben dem Quelltext. Die Rust-Kommandos und ihre Ereignisse ersetzt
`src/app/testing/mock-commands.ts` über `mockIPC` von Tauri.
`mail-html.spec.ts` enthält die Sammlung bösartiger und kaputter Mails.

## Aufbau

- `src/app/features/{mail,calendar,contacts}`: Angular-Oberfläche je Bereich
- `src/app/shared/icons`: eigenes Icon-Set (`icons.ts`) und `<dl-icon name="…" />`;
  im Entwicklungsmodus zeigt `/dev/icons` alle Icons in allen Größen
- `src-tauri/src/{auth,graph,sync,db,commands}`: Rust-Kern (Anmeldung, Graph-Client, Sync, SQLite, Tauri-Kommandos)

Projektplan und Mockup liegen in `docs/`.

## Lizenz

Daylane ist freie Software: Du kannst es unter den Bedingungen der GNU General
Public License, wie von der Free Software Foundation veröffentlicht, weitergeben
und/oder verändern, entweder gemäß Version 3 der Lizenz oder (nach deiner Wahl)
jeder späteren Version (`GPL-3.0-or-later`).

Daylane wird in der Hoffnung verbreitet, dass es nützlich ist, aber OHNE JEDE
GEWÄHRLEISTUNG, sogar ohne die implizite Gewährleistung der MARKTREIFE oder der
EIGNUNG FÜR EINEN BESTIMMTEN ZWECK. Den vollständigen Lizenztext enthält
[`LICENSE`](LICENSE).

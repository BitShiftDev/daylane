# Daylane

Desktop-Client für Linux mit Mail, Kalender und Kontakten eines Microsoft-365-Kontos.
Gebaut mit Tauri 2 (Rust) und Angular 22.

## Entwickeln

```bash
npm install
npm run tauri dev
```

## Oberfläche ohne Client-ID prüfen

Für die Oberfläche allein braucht es weder Client-ID noch Microsoft-Konto:
Der Demo-Modus startet nur die Angular-Oberfläche im Browser und ersetzt den
Rust-Kern durch Beispieldaten im Speicher.

```bash
npm run start:demo
```

Dann <http://localhost:1420> im Browser öffnen. Ordner, Mails und
Konversationen sind erfunden; nach einem Neuladen ist alles wieder im
Ausgangszustand. Schreiben, Antworten und Weiterleiten funktionieren:

- Gesendete Mails stehen kurz im Postausgang und landen nach etwa zwei
  Sekunden in „Gesendete Elemente“ bzw. in ihrer Konversation.
- Eine Empfängeradresse, die `abgelehnt` enthält (etwa
  `test@abgelehnt.example.org`), lehnt die Demo ab wie Graph. So lassen sich
  „Erneut versuchen“ und „Verwerfen“ prüfen.
- Unter „Entwürfe“ liegt ein Entwurf, der „in Outlook angefangen“ wurde; ein
  Klick übernimmt ihn ins Formular. Eigene Entwürfe erscheinen dort ebenfalls.
- „Rechnung Dezember“ und „Abstimmung Projektplan Q1“ haben Anhänge;
  „Speichern“ lädt in der Demo eine kleine Textdatei herunter.
- Die Suche findet Betreff, Absender und Vorschau; die Suche „beim Anbieter“
  antwortet nach einer kurzen Pause (mit `?demo=offline` gar nicht).
- Der Kalender (Symbol in der Leiste links) zeigt erfundene Termine rund um
  die laufende Woche, darunter eine offene Einladung („Abstimmung
  Projektplan“), eine Absage, einen privaten und einen ganztägigen Termin.
  Die Beispieldaten liegen in `src/app/demo/demo-calendar.ts`.

Weitere Zustände über den Parameter `demo`:

| Adresse | Zeigt |
| --- | --- |
| `http://localhost:1420/?demo=abgemeldet` | Anmeldeseite |
| `http://localhost:1420/?demo=ohne-client-id` | Hinweis auf die fehlende Client-ID |
| `http://localhost:1420/?demo=offline` | Abruf ohne Verbindung; gesendete Mails warten im Postausgang |

Der Demo-Modus steckt nur in diesem Build (`demo` in `angular.json` ersetzt
`src/app/demo/demo-mode.ts` durch `demo-mode.enabled.ts`); `npm run tauri dev`
und Release-Builds enthalten ihn nicht. Die Beispieldaten liegen in
`src/app/demo/demo-data.ts`. Was der echte Rust-Kern tut (Sync, Outbox,
Graph), prüft die Demo nicht, dafür gibt es die Tests unten.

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

## Schreiben und Senden

„Neue Mail“, „Antworten“, „Allen antworten“ und „Weiterleiten“ öffnen das
Formular im Lesebereich; der Text entsteht im Editor (Tiptap, nur einfache
Formatierungen, Links nur mit `http`, `https` und `mailto`). Strg+Enter sendet.

### Entwürfe

Was man im Formular tippt, wird 1,5 Sekunden nach der letzten Eingabe lokal
als Entwurf gespeichert, ebenso beim Schließen (×) und wenn ein anderes
Formular oder eine Mail das Formular verdrängt. „Verwerfen“ löscht den
Entwurf, auch beim Anbieter. Ein Entwurf ist eine Mail in der Outbox mit
Status `draft`: Der Abruf im Hintergrund legt ihn beim Anbieter als Entwurf ab
und aktualisiert ihn nach jeder Änderung (`revision` gegen
`uploaded_revision`), verschickt ihn aber erst nach „Senden“. Halb getippte
Adressen bleiben lokal erhalten und gehen erst mit, wenn sie gültig sind.

Der Ordner „Entwürfe“ zeigt zuerst die lokalen Entwürfe, dann die beim
Anbieter; ein schon hochgeladener steht nur einmal da. Ein Klick öffnet den
Entwurf im Formular. Ein in Outlook angefangener Entwurf wird dabei beim
Anbieter geholt und als lokaler übernommen; sein Text kommt ganz in den
Editor, der nur einfache Formatierungen kennt, und Anhänge, die schon am
Entwurf hängen, gehen beim Senden mit.

### Anhänge

„Datei anhängen“ oder Dateien auf das Formular ziehen. Die Datei kommt roh
(ohne JSON) über IPC in den Rust-Kern und liegt bis zum Senden als BLOB in der
Tabelle `outbox_attachment`; Abmelden löscht sie mit allem anderen. Vor dem
Senden gehen die Anhänge an den Entwurf beim Anbieter: unter 3 MB in einem
Aufruf, größere in Teilen von 3,75 MB über eine Upload-Sitzung (höchstens
150 MB je Datei). Die Upload-Adresse liegt außerhalb von Graph und bekommt
kein Token. Ging die Antwort auf einen Upload verloren, ordnet der nächste
Versuch den schon angekommenen Anhang über seinen Namen zu, statt ihn doppelt
anzuhängen. Entfernte Anhänge werden beim Anbieter gelöscht.

Anhänge empfangener Mails stehen über dem Text, ohne eingebettete Bilder. Die
Liste und der Inhalt kommen beim Anbieter (offline nicht verfügbar).
„Speichern“ legt die Datei im Download-Ordner ab, ohne Vorhandenes zu
überschreiben; angehängte Mails werden `.eml`. Danach lässt sie sich im
Dateimanager zeigen. „Öffnen“ mit dem Standardprogramm gibt es nur für
Dokumente, Bilder, Text und Ähnliches, nicht für Skripte, `.desktop`-Dateien
oder Programme.

### Outbox

Senden legt die Mail zuerst lokal in die Outbox (Tabelle `outbox`). Von dort
geht sie im Hintergrund an Graph, sofort und danach mit jedem Abruf, bis der
Anbieter sie angenommen hat (`src-tauri/src/sync/outbox.rs`):

1. Entwurf anlegen: neue Mails mit `POST /me/messages`, Antworten und
   Weiterleitungen mit `createReply`, `createReplyAll` bzw. `createForward`.
   So setzt Exchange Zitat, Verweise und bei Weiterleitungen die Anhänge.
   Ein schon gespeicherter Entwurf wird weiterverwendet.
2. Den eigenen Text über das Zitat setzen und den Entwurf vollständig
   schreiben (Betreff, Empfänger, Text). Jeder Entwurf trägt eine eigene
   MAPI-Eigenschaft mit der Outbox-ID.
3. Anhänge hochladen bzw. entfernte löschen (siehe oben).
4. Senden mit `POST /me/messages/{id}/send`.

Jeder Schritt wird gespeichert. Geht eine Antwort verloren (offline, App
beendet), findet der nächste Versuch den Entwurf über die Markierung wieder,
statt einen zweiten anzulegen oder doppelt zu senden. Ohne Verbindung wartet
die Mail mit wachsendem Abstand (30 s bis 30 min), bei `429` so lange wie
`Retry-After` sagt. Lehnt Graph die Mail ab (4xx), steht sie im Postausgang
der Seitenleiste mit der Meldung, bis man sie erneut versucht oder verwirft.

## Kalender

Die Leiste links schaltet zwischen Mail und Kalender um; die App merkt sich
den Bereich. Der Kalender zeigt Tag, Woche oder Monat (FullCalendar), links
einen Monatsüberblick und die Kalender des Kontos zum Ein- und Ausblenden,
rechts die Details des gewählten Termins: Zeit, Ort, Serie, eigene Antwort,
Teilnehmende mit ihren Antworten, Räume, Erinnerung, Besprechungslink und
Beschreibung (abgesichert wie Mail-HTML). Termine anlegen, ändern und auf
Einladungen antworten folgt.

Abgeglichen wird ein fester Zeitraum: vom Ersten des Monats drei Monate
zurück bis zum Ende der nächsten zwölf Monate (`src-tauri/src/sync/calendar.rs`).
Mit dem Monatswechsel verschiebt er sich. Graph löst Serien darin zu
einzelnen Vorkommen auf; die App rechnet Wiederholungen nicht selbst aus.
Zeiten kommen in UTC (`Prefer: outlook.timezone="UTC"`) und werden in der
Zeitzone des Systems angezeigt; ganztägige Termine bleiben auf ihren Tagen.

- **Standardkalender:** `calendarView/delta`. Der Delta-Link gilt nur für den
  Zeitraum, mit dem der Abgleich begann, und wird je Zeitraum gespeichert
  (`events:<Kalender>:<Monat>`). Verschiebt sich der Zeitraum, beginnt ein
  Vollabgleich, der alles außerhalb entfernt. Abgefragt wird jede Minute.
- **Weitere Kalender** (Geburtstage, Feiertage, abonnierte): Graph v1.0 kennt
  für sie kein Delta. Sie werden über `calendarView` vollständig geholt, im
  Hintergrund höchstens alle 15 Minuten, und bei „Abgleichen“ sofort. Ein
  freigegebener Kalender ohne Zugriff (403/404) hält die übrigen nicht auf.
- **Kalenderliste:** ebenfalls ohne Delta, vollständig im selben Takt.
  Verschwundene Kalender werden samt Terminen entfernt.

## Suche

Das Suchfeld über der Mailliste sucht in allen Ordnern, 300 ms nach der
letzten Eingabe. Zuerst lokal: Ein Volltextindex (SQLite FTS5, Tabelle
`message_search`) enthält Betreff, Absender, Empfänger, Vorschau und den Text
aller gespeicherten Mails; jedes Wort muss vorkommen, auch als Wortanfang,
Umlaute und Akzente zählen nicht (`Kramer` findet `Krämer`). Trigger halten den
Index bei jedem Abgleich aktuell. Gleichzeitig fragt die Suche den Anbieter
(`$search`, bis zu 50 Treffer), der das ganze Postfach samt aller Texte kennt.
Seine Treffer werden gespeichert und mit den lokalen zusammengeführt. Offline
bleibt es bei den lokalen Treffern, und die Liste sagt das. Jeder Treffer
zeigt seinen Ordner; Escape oder ein Ordnerwechsel beendet die Suche.

## Anzeige von Mails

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
getestet, Sync und Parser gegen die Testdaten in `src-tauri/fixtures/graph`,
auch für Kalender (Delta, Neuabgleich, verschobener Zeitraum, Kalender ohne
Delta).

Angular: Vitest mit jsdom und Angular Testing Library, Testdateien als
`*.spec.ts` neben dem Quelltext. Die Rust-Kommandos und ihre Ereignisse ersetzt
`src/app/testing/mock-commands.ts` über `mockIPC` von Tauri.
`mail-html.spec.ts` enthält die Sammlung bösartiger und kaputter Mails.

## Aufbau

- `src/app/features/{mail,calendar,contacts}`: Angular-Oberfläche je Bereich,
  `src/app/features/workspace` schaltet zwischen ihnen um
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

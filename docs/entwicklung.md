# Entwicklung

## Voraussetzungen

- Node.js 26 und npm
- Rust (stable) mit `clippy` und `rustfmt`
- Unter Debian/Ubuntu: `libwebkit2gtk-4.1-dev libxdo-dev libssl-dev
  libayatana-appindicator3-dev librsvg2-dev`
- Für die Tests gegen einen Mailserver zusätzlich `dovecot-imapd` und
  `dovecot-submissiond` (Dovecot 2.3, Debian 12 und Ubuntu 24.04). Fehlt eines, überspringen
  sich die Tests, die es brauchen

## Entwickeln

```bash
npm ci
npm run tauri dev
```

Für die echte App braucht es eine Client-ID (siehe
[betrieb.md](betrieb.md#entra-app-registrierung)).

### Google-Konto ausprobieren

Release-Pakete enthalten keine Client-ID von Google, und ohne sie ist von Google nichts zu
sehen. Ein Google-Konto zeigt seine Mails, samt Texten, Anhängen und
eigenen Labels; diese stehen auch in der Ordnerleiste. Die Suche umfasst das ganze Postfach bei Gmail, auch was hier noch fehlt.
Mails lassen sich lesen, markieren, archivieren, verschieben, in den Papierkorb legen und
einplanen, und mit der Taste `L` bekommen sie Labels oder verlieren sie. Labels lassen sich in der
Ordnerleiste anlegen, bearbeiten, ausblenden und löschen. All das ändert das echte
Postfach. Schreiben, Antworten und Weiterleiten verschicken echte Mails, also am besten nur an eigene
Adressen. Ein Entwurf liegt auch bei Gmail und lässt sich hier wie im Browser fortsetzen; löscht man
ihn, ist er sofort endgültig weg. Regeln, Termine und Kontakte fehlen noch. Der erste Abgleich holt
etwa 300 Mails in der Minute. Was bei Gmail danach gelesen, verschoben oder gelöscht wird,
übernimmt der nächste Abruf. Lief Daylane länger als etwa eine Woche nicht, vergleicht es danach
im Hintergrund das ganze Postfach. Für eigene Versuche
braucht es eine Test-Client-ID:

1. In der [Google Cloud Console](https://console.cloud.google.com/auth/overview) ein Projekt
   anlegen, unter „Google Auth Platform“ den Namen der App und eine Kontaktadresse
   eintragen und als Zielgruppe „Extern“ wählen.
2. Unter „Zielgruppe“ den Status „Test“ lassen und die Adresse des Google-Kontos als
   Testnutzer eintragen. Nur Testnutzer können sich anmelden.
3. Unter „Clients“ einen Client vom Typ „Desktopanwendung“ anlegen. Das Client-Secret zeigt
   Google nur dabei an, also gleich kopieren. Eine Rückleitung trägt man nicht ein.
4. Client-ID und Client-Secret in die `config.json` schreiben, neben das, was für Microsoft
   schon darin steht:

   ```json
   {
     "google": {
       "clientId": "….apps.googleusercontent.com",
       "clientSecret": "…"
     }
   }
   ```

   Die Umgebungsvariablen `DAYLANE_GOOGLE_CLIENT_ID` und `DAYLANE_GOOGLE_CLIENT_SECRET` gehen
   vor. Beides gehört nie ins Repository.
5. Daylane neu starten. „Mit Google anmelden“ steht dann auf der Anmeldeseite und unter
   Einstellungen → Konten.

- Google warnt vor der App, weil sie nicht geprüft ist; Testnutzer kommen trotzdem weiter.
- Den Zugriff auf Gmail muss man erlauben, sonst scheitert die Anmeldung. Kalender und
  Kontakte sind freiwillig.
- Im Status „Test“ läuft die Anmeldung nach sieben Tagen ab. Daylane zeigt dann „Anmeldung
  abgelaufen“.
- Laut Google ist das Client-Secret bei Desktop-Apps freiwillig, der Tausch des Codes scheitert
  ohne es aber oft. Fehlt es in der Einrichtung, schickt Daylane keins mit.
- Abmelden entfernt nur, was auf diesem Rechner liegt. Den Zugriff ganz entziehen lässt sich
  im [Google-Konto](https://myaccount.google.com/connections).

### IMAP-Konto ausprobieren

Für ein Konto über IMAP braucht es keine Client-ID; „Anderes Mailkonto“ steht auch unter
dem Hinweis auf die fehlende. `npm run tauri dev` benutzt sonst dieselben Daten wie ein
installiertes Daylane; ein eigenes Profil hält beides auseinander:

```bash
XDG_DATA_HOME=/tmp/daylane-test/data XDG_CONFIG_HOME=/tmp/daylane-test/config npm run tauri dev
```

Vorher ein laufendes Daylane beenden, sonst kommt nur dessen Fenster nach vorn. Am besten
taugt ein Testpostfach, denn Verschieben, Löschen und Senden wirken wirklich. Die
automatischen Tests laufen nur gegen Testserver, echte Anbieter prüft man von Hand.
Welcher Anbieter vorher eine Einstellung oder ein App-Passwort verlangt, steht unter
[Mailserver prüfen](#mailserver-prüfen); die App zeigt es im Fenster ebenfalls an. Danach
das Konto in der App abmelden, das entfernt auch das Passwort aus dem Schlüsselbund.

## Demo-Modus: Oberfläche ohne Client-ID prüfen

Für die Oberfläche allein braucht es weder Client-ID noch Microsoft-Konto:
Der Demo-Modus startet nur die Angular-Oberfläche im Browser und ersetzt den
Rust-Kern durch Beispieldaten im Speicher.

```bash
npm run start:demo
```

Dann <http://localhost:1420> im Browser öffnen. Ordner, Mails und
Konversationen sind erfunden; nach einem Neuladen ist alles wieder im
Ausgangszustand. Angemeldet sind zwei Konten, Arbeit und privat; „Microsoft-Konto“
bringt ein drittes, „Anderes Mailkonto“ eines über IMAP. Schreiben, Antworten und
Weiterleiten funktionieren:

- Gesendete Mails warten die Bedenkzeit ab (so lange geht „Rückgängig“) und
  landen etwa zwei Sekunden danach in „Gesendete Elemente“ bzw. in ihrer Konversation.
- Mit „Später senden“ wartet eine Mail im Postausgang, in der Demo bis zum
  Neuladen. Bilder lassen sich in den Text einfügen und stehen danach auch in
  der gesendeten Mail.
- Eine Empfängeradresse, die `abgelehnt` enthält (etwa
  `test@abgelehnt.example.org`), lehnt die Demo ab wie Graph. So lassen sich
  „Erneut versuchen“ und „Verwerfen“ prüfen.
- Bei einer Adresse mit `unklar` (etwa `test@unklar.example.org`) bleibt offen, ob die Mail
  hinausging, wie nach einem Abbruch bei SMTP. Der Postausgang fragt dann nach.
- Unter „Entwürfe“ liegt ein Entwurf, der „in Outlook angefangen“ wurde; ein
  Klick übernimmt ihn ins Formular. Eigene Entwürfe erscheinen dort ebenfalls. Der im
  privaten Konto bringt einen Anhang mit, wie bei IMAP.
- „Rechnung Dezember“ und „Abstimmung Projektplan Q1“ haben Anhänge;
  „Speichern“ lädt in der Demo eine kleine Textdatei herunter.
- Die Suche findet Betreff, Absender und Vorschau; die Suche „beim Anbieter“
  antwortet nach einer kurzen Pause (mit `?demo=offline` gar nicht).
- Der Kalender zeigt erfundene Termine rund um
  die laufende Woche, darunter eine offene Einladung („Abstimmung
  Projektplan“), eine Absage, einen privaten und einen ganztägigen Termin.
  Die Beispieldaten liegen in `src/app/demo/demo-calendar.ts`.
- Zu einer offenen Mail gibt es Archivieren („Erledigt“ in der Zeitspur),
  Löschen, Verschieben, Gelesen/Ungelesen und Kennzeichnen; eine ungelesene
  Mail gilt beim
  Öffnen als gelesen. Änderungen stehen kurz als wartend da; Verschieben
  nach „Newsletter“ lehnt die Demo ab, so lassen sich „Erneut versuchen“
  und „Verwerfen“ prüfen. In „Gelöschte Elemente“ wird nach Rückfrage
  endgültig gelöscht.
- Ordner lassen sich über „…“ anlegen, umbenennen und löschen. In „Projekte“
  verschiebt eine Beispielregel; das Fenster zum Löschen nennt sie, und in den
  Einstellungen steht sie danach als angehalten. Mit `?demo=offline` lehnt die
  Demo das alles ab.
- „Drucken“ öffnet den Druckdialog des Browsers. „PDF“ lädt statt eines PDFs die
  Seite als HTML herunter, die der Kern drucken würde.
- Im dunklen Design (Einstellungen oder System) erscheinen alle Mails dunkel. Der
  Newsletter im Ordner „Newsletter“ bringt eigene Farben mit, an ihm lässt sich
  das Umfärben prüfen, und der Knopf oben rechts zeigt ihn im Original. „Junk-E-Mail“ ist leer und zeigt den leeren Zustand.
- Termine lassen sich anlegen (Knopf oder Zeitraum im Raster aufziehen),
  ändern, löschen und beantworten; Änderungen stehen kurz als „Wird mit
  Microsoft abgeglichen …“ da. Einen Termin mit `abgelehnt` im Titel lehnt
  die Demo beim ersten Versuch ab; mit `?demo=offline` warten Änderungen.
  Neue Serien zeigt die Demo mit höchstens 60 Terminen; eine neue
  Teams-Besprechung bekommt nach dem Abgleich einen erfundenen Link.
  In der klassischen Oberfläche lassen sie sich auch ziehen: „Wochenrückblick“
  sofort, „Sprint-Planung“ (Eingeladene) und „Stand-up“ (Serie) mit Rückfrage.
- Lädt man jemanden ein, zeigt das Formular erfundene Zeiten für Adressen unter
  `example.org` und `example.com`; alle anderen gelten als nicht sichtbar. Mit
  `?demo=offline` erscheint stattdessen die Meldung samt „Erneut versuchen“.
- Die Kontakte (in der Zeitspur „Personen“) liegen im Standardordner
  „Kontakte“ und im Ordner „Familie“, darunter ein Kontakt nur mit Firma
  und ein Geburtstag ohne Jahr („Max Neumann“). Die Suche verlangt jedes
  Wort als Wortanfang (`mul` findet „Müller“). „Mail schreiben“ wechselt in
  die Mail und öffnet eine neue Mail an den Kontakt. Kontakte lassen sich
  anlegen („Neuer Kontakt“), bearbeiten und löschen; Änderungen stehen kurz
  als „Wird mit Microsoft abgeglichen …“ da. Einen Namen mit `abgelehnt`
  lehnt die Demo beim ersten Versuch ab. Die Beispieldaten liegen in
  `src/app/demo/demo-contacts.ts`.
- In den Empfängerzeilen einer neuen Mail schlägt die Demo Kontakte und
  Korrespondenten vor (`an`, `ca`), mit `le` auch Personen „vom Anbieter“
  (`src/app/demo/demo-suggestions.ts`).
- Die Einstellungen (Regler-Symbol) merkt sich die Demo als
  Einzige über ein Neuladen hinweg, im `localStorage` unter
  `daylane.demo.settings`; löschen setzt sie zurück.
- Unter Einstellungen → Mail liegen drei Signaturen („Arbeit“, „Kurz“, „Privat“) mit
  Vorgaben für das Arbeits- und das private Konto (`src/app/demo/demo-signatures.ts`).
  Beim Schreiben wechselt sie das Menü „Signatur“ rechts über dem Mailtext.
- Die Demo startet mit der Zeitspur, samt Einführung beim ersten Mal. Die
  klassische Oberfläche wählt man in den Einstellungen. „Angebot Teamausflug“ ist älter als sieben Tage und steht
  deshalb nicht in „Angekommen“, nur im Posteingang.
- „Angekommen“ und Personen gibt es nur in der Zeitspur, das Suchfeld (Strg+K)
  in beiden Oberflächen. Zu „Jana Köhler“ zeigt die Demo Offenes, Kommendes und
  Bisheriges, ohne dass sie ein Kontakt ist; „Anna Berger“ ist einer.
- Unter Einstellungen → Regeln liegen zwei Beispielregeln, eine davon
  mit Gruppe, Mailtext und Wartezeit. Anlegen, Ordnen,
  Vorschau, Aufräumen und Verlauf funktionieren; neue Mails kommen in der Demo
  keine an. Bei einigen Mails gilt der Text als noch nicht geladen, damit
  „Texte laden und prüfen“ etwas zu tun hat. Eine schon sortierte liegt in „Projekte“.
- Verschiebt man „Rechnung Dezember“ nach „Projekte“, schlägt die Demo eine
  Regel vor; zwei frühere Rechnungen gelten schon als dorthin verschoben.
- Unter Einstellungen → Abwesenheit „stimmt“ die Demo nach zwei Sekunden selbst zu;
  nach einem Neuladen fehlt die Zustimmung wieder und die Notiz ist aus.
- Neben den beiden Konten steht das geteilte Postfach `info@example.org`
  (`src/app/demo/demo-shared-data.ts`). Weitere kommen unter Einstellungen →
  Konten über ihre Adresse dazu; auf Adressen mit `gesperrt` fehlt der Zugriff.
- Eingeplante Mails gelten in der Demo bis zum Neuladen. Viele Zettel neben
  vielen Terminen zeigt `?demo=voller-tag`.

Weitere Zustände über den Parameter `demo`:

| Adresse | Zeigt |
| --- | --- |
| `http://localhost:1420/?demo=abgemeldet` | Anmeldeseite |
| `http://localhost:1420/?demo=ein-konto` | Nur ein Konto, ohne Umschalter; „Microsoft-Konto“ bringt weitere, das erste geteilte Postfach fragt nach der Zustimmung |
| `http://localhost:1420/?demo=entzogen` | Auf das geteilte Postfach fehlt der Zugriff |
| `http://localhost:1420/?demo=abgelaufen` | Die Anmeldung des privaten Kontos läuft gleich nach dem Start ab |
| `http://localhost:1420/?demo=freigabe` | Anmeldeseite; Anmelden scheitert an der fehlenden Freigabe durch die IT, mit eigener App-Registrierung klappt es |
| `http://localhost:1420/?demo=ohne-client-id` | Hinweis auf die fehlende Client-ID |
| `http://localhost:1420/?demo=alte-datenbank` | Anmeldeseite mit dem Hinweis auf eine beiseitegelegte Datenbank |
| `http://localhost:1420/?demo=voller-tag` | Überladener heutiger Tag: viele gleichzeitige, sehr kurze, frühe, späte und über Mitternacht laufende Termine |
| `http://localhost:1420/?demo=offline` | Abruf ohne Verbindung; gesendete Mails warten im Postausgang |
| `http://localhost:1420/?demo=imap` | Ein IMAP-Konto als einziges, ohne Kalender und Kontakte; unter Einstellungen → Konten lassen sich sein lokaler Kalender einschalten und weitere hinzufügen, das Microsoft-Konto ist das der Arbeit |
| `http://localhost:1420/?demo=imap-passwort` | Wie `imap`, der Server nimmt das Passwort gleich nach dem Start nicht mehr an |
| `http://localhost:1420/?demo=google` | Anmeldeseite mit „Mit Google anmelden“ neben Microsoft; danach ein Gmail-Postfach, dessen Mails sich ändern lassen; Schreiben, Antworten und Weiterleiten gehen wie bei den anderen Konten, und unter „Entwürfe“ liegt einer, der „im Browser begonnen“ wurde; mit einer Adresse, die `limit` enthält (etwa `test@limit.example.org`), ist das Sendelimit erreicht, und die Mail wartet zwei Stunden oder bis „Erneut versuchen“; die Einkaufsliste ist eine Mail an sich selbst und liegt archiviert in „Gesendete Elemente“; unter „Gelöschte Elemente“ fehlt „Löschen“, und die Absage für Dienstag lässt sich von dort wieder zu den gesendeten legen; die ersten Mails kommen nach gut einer Sekunde, ältere nach und nach, und eine wird nach einer Weile „bei Gmail“ gelesen; an den Mails stehen eigene Labels, „Bücherei“ nur an der offenen; dieselben Labels stehen unter den Ordnern, „Rechnungen“ nur, solange etwas ungelesen ist, und „Bücherei“ gar nicht, sie findet nur das Suchfeld oder „Alle Labels“; das Plus neben „Labels“ legt eines an, und das Menü „…“ an jedem bearbeitet, versteckt und löscht es; „reisen“ lehnt die Demo als vergebenen Namen ab; `L` öffnet die Auswahl der Labels, auch für mehrere Mails, und mit „Verschieben“ kommt eine Mail in ein Label und ins Archiv; die Mails von „Reisen“ kommen erst beim Öffnen, in zwei Abschnitten; die Suche nach „Mietvertrag“ findet eine Mail aus dem Archiv, bevor es jemand geöffnet hat |
| `http://localhost:1420/?demo=nur-google` | Dasselbe Postfach ohne Client-ID für Microsoft: Google steht über dem Hinweis zur Einrichtung |
| `http://localhost:1420/?demo=google-gesperrt` | Die Anmeldung bei Google scheitert an einer Sperre durch die Organisation |

Der Mailserver der Demo nimmt jedes Passwort an außer `falsch`. Zu Adressen mit
`unbekannt` findet sich kein Server, und Server mit `unbekannt` im Namen antworten nicht.
Adressen bei `outlook.…` und `hotmail.…` verweisen auf die Anmeldung bei Microsoft.

Mit `?lang=en` startet die Demo auf Englisch, mit `?lang=en-US` samt den
Formaten dieser Region; beides geht zusammen mit `demo`, etwa
`http://localhost:1420/?demo=abgemeldet&lang=en`. Auch die Sprachwahl in den
Einstellungen und auf der Anmeldeseite wirkt; „Wie das System“ meint in der Demo den Browser. Beispieldaten
und Meldungen der Demo stehen in beiden Sprachen nebeneinander (`say` in
`src/app/demo/demo-text.ts`), Personen in `demo-people.ts`. Statt `abgelehnt` und
`gesperrt` erkennt die Demo auch `rejected` und `locked`, statt `falsch` und `unbekannt`
auch `wrong` und `unknown`.

Der Demo-Modus steckt nur in diesem Build (`demo` in `angular.json` ersetzt
`src/app/demo/demo-mode.ts` durch `demo-mode.enabled.ts`); `npm run tauri dev`
und Release-Builds enthalten ihn nicht. Die Beispieldaten liegen in
`src/app/demo/demo-data.ts` und `demo-private-data.ts`; `demo-accounts.ts` setzt
daraus die Konten zusammen. Was der echte Rust-Kern tut (Sync, Outbox,
Graph), prüft die Demo nicht, dafür gibt es die Tests (siehe „Tests“).

### GIF für README und Website aufnehmen

`scripts/record-demo.mjs` zieht im Demo-Modus eine Mail in eine freie Lücke und
schreibt `docs/screenshots/einplanen.gif`. Datum und Uhrzeit stehen fest, jeder Lauf
zeigt dieselben Mails und Termine. Es braucht ffmpeg und Playwright; Playwright
gehört nicht zu den Abhängigkeiten und kommt nur bei Bedarf dazu:

```bash
npm install --no-save playwright && npx playwright install chromium
npm run start:demo        # in einem zweiten Terminal
npm run record:demo
npm run record:demo -- --en   # nach docs/screenshots/en, für README.md
```

Ist Chromium schon installiert, genügt statt des zweiten Befehls oben die Angabe
`CHROME=/usr/bin/chromium` vor `npm run record:demo`.

Die Bilder in `docs/screenshots` kommen aus der deutschen Demo (`README.de.md`,
`docs/funktionen.md`), gleichnamige in `docs/screenshots/en` aus der englischen
(`README.md`): 1280 × 800 mit Faktor 1,5, am 22. Dezember 2026 um 10:20 Uhr.

Für `arrived-empty.png` alle Mails erledigen, die Meldung unten schließen und warten, bis
Dayli stillsteht.

Nach sichtbaren Änderungen an „Angekommen“ oder der Zeitspur neu aufnehmen.

### Demo-Video aufnehmen

`scripts/record-video.mjs` nimmt knapp eine Minute mit Untertiteln auf: Mail einplanen,
Woche mit Einladung, Regel aus einem Vorschlag und alle Konten. Es braucht dasselbe wie das
GIF und je Sprache gut zwei Minuten:

```bash
npm run start:demo        # in einem zweiten Terminal
npm run record:video
npm run record:video -- --en
```

In `dist/video` liegen danach `daylane-de.mp4` und `daylane-en.mp4` (1920 × 1080), je mit
einem Vorschaubild. Ins Repository gehören sie nicht, sie stehen auf der Website. Ablauf und
Untertitel stehen oben in `record-video.mjs`, das Aussehen von Titel und Untertitel in
`demo-stage.html`. Bricht die Aufnahme ab, zeigt das angefangene Video, an welcher Stelle.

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
Delta) und eigene Änderungen an Terminen (verlorene Antwort, offline,
Ablehnung, Serien) und Mail-Aktionen (`mail_ops_tests.rs`: lokal zuerst,
Ersetzen, Abgleich während einer Änderung, neue ID beim Verschieben,
offline, Ablehnung, Verwerfen), Ordnern (`folder_ops_tests.rs`: vergebene
Namen, „Rückgängig“, angehaltene Regeln, endgültiges Löschen) und Mail-Regeln (`rules.rs`: Bedingungen,
Reihenfolge; `rules_tests.rs`: was als neu gilt, Abbruch, `410`, fehlender
Ordner, Protokoll, „Rückgängig“, vorhandene Mails, Mailtext, Wartezeit;
`rule_habits.rs`: Vorschläge; `rule_file.rs`: Sichern und Laden) und Kontakte (`contacts_tests.rs`: Ordner,
geleerte Felder, Duplikate, Abbruch, `410`, `429`, verschobener Kontakt;
`contact_ops_tests.rs`: lokal zuerst, Zusammenfassen, verlorene Antwort beim
Anlegen, Abgleich während einer Änderung, offline, Ablehnung, Verwerfen) und
Adressvorschläge (`db/recipients.rs`, `commands/recipients.rs`: eigene und
empfangene Mails, Akzente, Reihenfolge, automatische Absender) und
Einstellungen (`settings.rs`: fehlende, unbekannte und kaputte Datei,
Zurechtrücken). Feste Testfälle für Sommerzeit, Serienausnahmen und
fremde Zeitzonen: `events_dst_series*.json` im Rust-Kern,
`calendar-time.spec.ts` und `event-form-model.spec.ts` in der Oberfläche.

Angular: Vitest mit jsdom und Angular Testing Library, Testdateien als
`*.spec.ts` neben dem Quelltext. Die Rust-Kommandos und ihre Ereignisse ersetzt
`src/app/testing/mock-commands.ts` über `mockIPC` von Tauri. Ruft die
Oberfläche ein Kommando zu Postfachdaten ohne Konto auf, scheitert der Test;
Kommandos, die keines brauchen, stehen in `src/app/demo/account-commands.ts`.
Jedes Kommando steht in `lib.rs`, `build.rs`, `capabilities/default.json` und
als `invoke("…")` in der Oberfläche. Die Freigaben trägt man bewusst von Hand
ein; fehlt irgendwo ein Eintrag oder ist einer übrig, nennt ihn
`src-tauri/src/command_lists.rs`. Der Name muss dafür fest im Aufruf stehen.
Dass sich zwei Konten nicht in die Quere kommen, prüfen
`commands/accounts_tests.rs` im Kern und `accounts.spec.ts` in der Oberfläche.
`mail-html.spec.ts` enthält die Sammlung bösartiger und kaputter Mails. jsdom berechnet
Stile nur zum Teil; das Umfärben (`mail-dark.spec.ts`) deshalb auch in der Demo ansehen.
`npm run typecheck` prüft die Typen der Testdateien, `npm run test:scripts` die
Prüfskripte unter `scripts/`.

### Gegen einen echten Mailserver

`src-tauri/src/imap/test_server.rs` startet für einen Test ein eigenes Dovecot auf
einem freien Port, mit eigenem Zertifikat und leerem Postfach, und räumt danach auf.
Der Dienst des Systems bleibt unberührt. `deliver` legt Mails hinein, `untouched` zählt
die, die noch kein Programm gesehen hat. Fehlt Dovecot 2.3, meldet der Test
„Übersprungen“; ist `CI` gesetzt, scheitert er. Antworten, die Dovecot nie schickt,
stehen fest in `imap/wire_tests.rs`.

Andere Server verhalten sich anders. `imap/test_proxy.rs` steht dafür zwischen Daylane und
Dovecot, lässt Antworten weg, ändert sie oder lehnt Befehle ab. Es schreibt auch mit,
welche Befehle Daylane schickt.

`imap/changes_tests.rs` schickt eigene Änderungen durch die Outbox und zählt danach auf dem
Server nach, auch ohne `MOVE`, ohne `UIDPLUS` und nach verlorenen Antworten.

`imap/compose_tests.rs` beantwortet Mails, leitet sie weiter und liest danach nach, was
hinausginge: Verweise, Zitat, Bilder und Anhänge. `commands/gmail_compose_tests.rs` tut
dasselbe mit Mails bei Gmail und vergleicht beides, `commands/gmail_upload_tests.rs` lädt sie
hoch, auch mit Unterbrechung. In `commands/gmail_outbox_tests.rs` hängt ein Upload, und niemand
wartet darauf. Fristen für Uploads vergehen in den Tests zehnmal so schnell.

Zum Senden steht in `smtp/test_server.rs` ein nachgebauter SMTP-Server. Er merkt sich, was
ankommt, und lehnt auf Wunsch ab, legt auf oder nennt eine kleine Größengrenze.
`imap/sending_tests.rs` sendet darüber aus der Outbox und zählt nach, dass nichts verloren
geht oder doppelt ankommt. Für `smtp/tests.rs` nimmt außerdem ein echtes Dovecot die Mails
an und reicht sie an den nachgebauten Server weiter (`dovecot-submissiond`).

`imap/drafts_tests.rs` speichert, ändert und verwirft Entwürfe und zählt auf dem Server nach,
dass immer genau einer daliegt, auch nach einem Abbruch mittendrin. Es übernimmt außerdem
Entwürfe, wie andere Programme sie ablegen.

`commands/local_calendar_tests.rs` schaltet am Konto auf Dovecot den lokalen Kalender ein,
ändert Termine und Serien und prüft, was Ausschalten, Neustart und Abmelden übrig lassen.
Die Rechnung der Serien, auch über die Zeitumstellung, prüft `local_calendar/series.rs`.

### Tempo mit einem großen Postfach

`imap/speed_tests.rs` gleicht ein Postfach mit 50.000 Mails ab, über eine Leitung mit
40 ms Verzögerung und mit verschlüsselter Datenbank. Mit `MAILS=5000` davor geht es schneller:

```bash
cd src-tauri
cargo test --release --lib -- --ignored --nocapture imap::speed_tests
```

Ergebnis vom 25.12.2026 in einem Container mit vier Kernen, Dovecot auf demselben Rechner:

| 50.000 Mails | Dauer | Befehle |
| --- | --- | --- |
| Die ersten 200 Mails sind zu sehen | 0,7 s | 5 |
| Alle Mails in der Liste | 56 s | 206 |
| 500 ältere Vorschauen nachholen | 0,6 s | 4 |
| Eine neue Mail | 0,6 s | 5 |
| Text einer Mail | 0,3 s | 3 |
| Liste mit 100 Unterhaltungen (nur Datenbank) | 0,8 s | – |
| Suche in allen Ordnern, vier Treffer | 6,6 s | 15 |
| Suche ohne Treffer | 3,6 s | 10 |
| 100 Mails einzeln löschen (läuft im Hintergrund) | 38 s | 200 |
| Abgleich danach | 0,5 s | 4 |
| Vollabgleich, alles schon bekannt | 15 s | 53 |

Echte Server sind langsamer und bremsen teils bei vielen Abrufen.

### Mailserver prüfen

`imap-probe` meldet sich bei einem IMAP-Server an und berichtet, was er kann und ob
Daylane seine Antworten versteht. Es gehört nicht zu den Paketen und braucht nur Rust
und die Linux-Pakete aus den [Voraussetzungen](#voraussetzungen), kein npm:

```bash
cd src-tauri
cargo run --example imap-probe -- imap.example.org anna@example.org | tee bericht.txt
```

- Das Passwort fragt es ab, zeigt es nicht an und speichert es nicht. Es geht nur
  verschlüsselt an den genannten Server.
- Es liest nur: Der Posteingang wird mit `EXAMINE` geöffnet, nichts gilt danach als
  gelesen. Am Ende vergleicht es die Markierungen mit denen vom Anfang.
- Im Bericht stehen der Server, Zahlen und seine Fähigkeiten, aber keine Adressen,
  Betreffe, Texte oder Namen eigener Ordner.

| Anbieter | Server | Vorher |
| --- | --- | --- |
| GMX | `imap.gmx.net` | [IMAP einschalten](https://hilfe.gmx.net/pop-imap/einschalten.html) |
| WEB.DE | `imap.web.de` | [IMAP einschalten](https://hilfe.web.de/email/einstellungen/pop3-imap-einschalten.html) |
| Gmail | `imap.gmail.com` | [App-Passwort](https://support.google.com/accounts/answer/185833?hl=de) anlegen |
| iCloud | `imap.mail.me.com` | [App-Passwort](https://support.apple.com/de-de/102525) anlegen; als Benutzername nur der Teil vor dem `@` |

### Demo auf Englisch prüfen

`scripts/check-demo.mjs` geht in Chromium bei 900 × 600 durch die Hauptansichten
der gebauten Demo, in beiden Oberflächen und auch mit amerikanischer Region. Es
bricht ab, wenn irgendwo ein deutsches Wort steht oder ein Text nicht ganz zu lesen
ist, und probiert die Sprachwahl in beide Richtungen, in den Einstellungen und auf
der Anmeldeseite:

```bash
npx ng build --configuration production,demo --output-path dist/demo
npm run check:demo -- dist/demo dist/demo-bilder    # der zweite Ordner ist optional
```

### Gebautes Paket prüfen

Die CSP und die Startskripte von Tauri gelten so nur im gebauten Paket, nicht in
`npm run tauri dev` und nicht in der Demo im Browser. `scripts/check-package.mjs`
startet deshalb das Paket in einem echten Fenster auf einem virtuellen
Bildschirm und steuert es über WebDriver:

- Anmeldeseite samt dem Fenster „Mailkonto hinzufügen“, klassische Oberfläche
  (Kalender, Mail, Kontakte, Einstellungen) und Zeitspur (Kalender, Mail) erscheinen.
- In jeder Ansicht wirken alle Stylesheets.
- Beide Kalender zeigen einen Testtermin, der klassische dazu sieben Tage.
- Ein Auswahlfeld klappt mit der Liste von Daylane auf, in den Farben der App.
- Der Kern sichert ein Dokument als PDF, in der Fassung für breite Bildschirme.
- Mit Englisch in den Einstellungen ist die Anmeldeseite englisch, auch nach einem
  Neuladen und auf einem deutschen System; `DAYLANE_LANGUAGE` geht dem vor.
- Auf einem französischen System ist die Anmeldeseite englisch. Die Sprachwahl dort
  schaltet auf Deutsch, und es geht auf der Anmeldeseite weiter, mit dem Fokus auf der Wahl.
- Eine abgeschnittene `settings.json` aus der Zeit vor der Sprachwahl bleibt deutsch.
- Eine Installation ohne Angabe zur Sprache bleibt deutsch. Die Sprachwahl schaltet
  sie auf Englisch und zurück, samt Uhrzeitfeldern, und der Kern läuft dabei weiter.
  Lässt sich die Wahl nicht speichern, steht der Grund da und es bleibt bei Deutsch.

```bash
sudo apt install webkit2gtk-driver xvfb gnome-keyring
npm run tauri -- build --bundles deb
npm run check:package -- src-tauri/target/release/daylane
```

Jeder Durchlauf nutzt ein eigenes, leeres Profil samt Schlüsselbund und ein
Testkonto ohne Token; das eigene Profil bleibt unberührt, und nichts geht ins
Netz. Bilder der Ansichten liegen danach in `dist/package-check`, in der CI als
Artefakt `paketpruefung` am Lauf.

## Farben

Alle Farben der Oberfläche stehen als Farbrollen in `src/colors.css`, jede mit
einem Wert für hell und dunkel. Die Zeitspur und die klassische Oberfläche
nutzen dieselben Werte; sie unterscheiden sich in Aufbau, Schrift und Formen.

| Gruppe | Rollen |
| --- | --- |
| Flächen | `--bg`, `--surface`, `--ground`, `--line`, `--shadow`, `--scrim` |
| Schrift | `--text`, `--muted` |
| Akzent | `--accent`, `--accent-fg`, `--selected-bg`, `--selected-fg` |
| Meldungen | `--error-bg`, `--error-fg`, `--warning-bg`, `--warning-fg`, `--notice` |
| Kalender | `--now`, `--now-fg`, `--slip`, `--slip-line`, `--sky-0` bis `--sky-23` |
| Labels ohne eigene Farbe | `--label-bg`, `--label-fg` |
| Anmeldeseite | `--hero-…` |

- Durchscheinende Töne mischt `color-mix()` aus einer Rolle, etwa
  `color-mix(in srgb, var(--text) 6%, transparent)`.
- Avatare, Kategorien und Kontomarken bekommen ihren Farbton aus Name oder
  Konto: Das Element trägt die Klasse `dl-hue` und setzt `--hue`.
- Die aufgeklappte Liste eines `<select>` zeichnet `src/app/shared/select-menu.ts`,
  denn die von WebKitGTK folgt dem GTK-Design statt den Farbrollen. Das gilt von
  selbst für jedes `<select>` mit einfacher Auswahl. Aus dem Code klappt man es mit
  `SelectMenus.open()` auf, nicht mit `showPicker()`.
- Eigene Farben aus den Einstellungen überschreiben die Rollen, die in
  `src/app/features/settings/color-roles.ts` stehen. `AppColors` setzt sie als
  Variablen an die Seite. Die Vorgaben liest die App als Text aus `colors.css`;
  solche Rollen stehen dort deshalb als `--rolle: light-dark(#rrggbb, #rrggbb)`.
  Eine neue Rolle gehört auch in `color-roles.ts` oder in die Ausnahmen von
  `color-roles.spec.ts`. Wird sie als Schrift benutzt, gehört sie dort auch in
  die Prüfung der Kontraste (`TEXT_ON`).
- Mails ohne eigene Farben bekommen `--bg`, `--text` und `--accent` als Werte ins
  Dokument (`mail-html.ts`), denn Variablen erreichen ihr iframe nicht.
- Einen eigenen dunklen Stil der Mail nimmt `mail-light.ts` beim Bereinigen heraus.
  Ausgangspunkt ist also immer ihre helle Fassung.
- Im dunklen Design färbt `mail-dark.ts` Mails mit eigenen Farben um, im geladenen
  Dokument und nach dem Bereinigen. Es liest dort die berechneten Farben und setzt die neuen
  als `style` mit `!important`; bis dahin bleibt das iframe verborgen. Farben von
  `::before` und `::after` erreicht es nicht. Eine Mail mit 12.900 Elementen (457 KB,
  150 Tabellen) braucht dafür etwa 0,2 s in Chromium und 0,3 s in WebKitGTK.
- Fest bleiben Kalenderfarben aus Outlook samt der Schrift darauf, Labels aus
  Gmail (ohne eigene Farbe `--label-bg` und `--label-fg`), der Himmel der Zeitspur,
  die Markenfläche der Anmeldeseite, Logo und Anmeldeknopf von Microsoft und Google,
  im hellen Design Mails mit eigenen Farben und der Druck.

`npm run check:colors` bricht ab, wenn anderswo eine feste Farbe steht oder eine
Variable fehlt. Ausnahmen stehen mit Begründung in `scripts/check-colors.mjs`.

## Texte und Sprachen

Daylane spricht Deutsch und Englisch. Texte
stehen nicht im Code, sondern je Sprache in Textdateien, ohne eine Bibliothek
dafür. Welches englische Wort gilt, steht in der [Wortliste](wortliste.md).

Welche Sprache gilt, steht in den Einstellungen ([Regeln](funktionen.md#sprache)).
Zum Testen geht eine Umgebungsvariable vor:

| `DAYLANE_LANGUAGE` | Wirkung |
| --- | --- |
| `de` | Deutsch |
| `en` | Englisch |
| nicht gesetzt oder etwas anderes | `general.language` aus `settings.json` |

```bash
DAYLANE_LANGUAGE=en npm run tauri dev
```

### Oberfläche

`src/app/texts/de/` ist die Vorlage, `en/` muss dieselbe Form haben; fehlt dort
ein Text oder ist einer übrig, scheitern Build und Typprüfung. Je Bereich gibt es eine Datei:

```ts
// de/mail.ts
export const mail = {
  title: "Mail",
  selected: (n: number) => plural(n, { one: "1 Mail ausgewählt", other: `${n} Mails ausgewählt` }),
};
export type MailTexts = TextsLike<typeof mail>;

// en/mail.ts
export const mail: MailTexts = {
  title: "Mail",
  selected: (n) => plural(n, { one: "1 message selected", other: `${n} messages selected` }),
};
```

Ein neuer Bereich kommt in `de/index.ts` und `en/index.ts` dazu. Was mehrere
Bereiche gleich sagen, steht in `common.ts`. Benutzt werden die Texte überall gleich:

```ts
protected readonly t = texts.mail;   // in der Vorlage {{ t.title }}, {{ t.selected(count()) }}
```

- **Ganze Sätze:** Jeder Satz ist ein Text, Zahlen und Namen sind Parameter.
  Nie Satzteile im Code zusammensetzen, die Wortstellung ist je Sprache anders.
- **Elemente mitten im Satz**, etwa `<code>`: den Satz als `{ before, after }`
  darum herum ablegen, samt Leerzeichen (`ownRegistration.fixedTenant` in
  `sign-in.ts`), und in der Vorlage ohne Leerraum aneinanderreihen.
- **Konstanten eines Moduls** dürfen Texte lesen: `main.ts` fragt den Kern nach
  der Sprache, lädt nur deren Texte und erst danach die App. `main.ts` und
  `demo-mode.enabled.ts` importieren deshalb nichts aus der App fest.
- **Zahlen, Daten, Sortierung, Mehrzahl** gehen über `texts/format.ts`
  (`dateFormat`, `formatNumber`, `collator`, `formatList`, `plural`, `countOf`),
  nie über `"de-DE"` im Code. Auf Englisch gilt die Region des Systems, wenn es
  selbst auf Englisch steht, sonst die britische Form mit 24 Stunden.
  `plural(n, …, "ordinal")` wählt die Endung von Ordnungszahlen („3rd“),
  `formatList(…, "disjunction")` zählt mit „oder“ statt „und“ auf.
- **Uhrzeiten** können „AM“ und „PM“ tragen. `formatTime` nimmt einen Zeitpunkt,
  `formatClock` Minuten seit Mitternacht, `formatHour` die Stunde an einer Achse,
  `clockOptions()` ergänzt größere Formate und FullCalendar, in schmalen Tagen
  `narrowClockOptions()`. Der Wert von
  `<input type="time">` ist dagegen immer `09:15`: dafür `clockValue` aus
  `lane/lane-layout.ts`, nie eine der Anzeigen.
- **Zeitpunkte im Satz** („morgen um 08:00“, „on Monday at 08:00“) liefert
  `planLabel` samt Präposition; Texte nehmen sie als Parameter `when`.
- **Was aus dem Postfach kommt,** wird nicht übersetzt. Sätze, die einen Ordner
  nennen, bekommen seinen Namen als Parameter. Für Gelöschtes liefert ihn
  `trashName(folders)` aus `features/mail/folder-names.ts` samt
  Anführungszeichen: bei mehreren Konten jeden Namen einmal, vor dem ersten
  Abgleich den Namen, den Microsoft in der Sprache der Oberfläche benutzt.
  Ordner eines Kontos kennt `MailStore.foldersOf(accountId)`.
- **Antworten** beginnen mit `texts.compose.replyPrefix` bzw. `forwardPrefix`;
  ein Kürzel der anderen Sprache bleibt stehen und wird nicht verdoppelt. Das
  Zitat samt Kopfzeilen setzt der Anbieter, nicht Daylane.
- **FullCalendar** bekommt `locale: calendarLocale()` aus `texts/texts.ts` statt
  einer fest importierten Sprachdatei. Sie kommt mit den Texten der Sprache.
  Die Woche beginnt überall mit dem Tag aus den Einstellungen
  (`calendar.firstDay`), nie mit dem der Region.
- **Sätze mit vielen Teilen,** etwa die Beschreibung einer Serie, baut jede Sprache
  in ihrer Textdatei selbst. Der Code übergibt ihr nur fertige Tage und Zahlen
  (`SeriesWords` und `series.describe` in `texts/de/calendar.ts`).
- **Sätze zu Mail-Regeln** stehen in `rule-sentences.ts`. `rule-text.ts` kürzt lange
  Listen, setzt Ordnernamen ein und übergibt den Baum der Bedingungen; Bindewörter,
  Klammern, Verneinung und Großschreibung sind Sache der Sprache. Auf Englisch
  verneint sich jede Bedingung selbst („the importance isn’t high“), denn „not (…)“
  ist kein Satz. Eine neue Bedingung oder Aktion braucht dort in jeder Sprache ihren
  Satz; fehlt er, scheitert die Typprüfung.
- **Gespeicherte Texte** wie der automatische Name einer Regel entstehen in der
  Sprache der Oberfläche und bleiben danach, wie sie sind. Code darf an ihrem
  Wortlaut nichts festmachen, was nach einem Wechsel der Sprache falsch wäre.
  Sicherungsdateien enthalten nur Werte, Namen und Texte des Benutzers.
- **Auswahllisten und feste Listen** halten im Modul nur die Werte und holen die
  Texte erst in der Klasse oder in einer Funktion (`settings-page.ts`,
  `areaItems` in `areas.ts`); dann lassen sie sich auch auf Englisch testen.
- **Tests** laufen auf Deutsch. `inEnglish()` aus `src/app/testing/language.ts`
  stellt ein `describe` auf Englisch um. Alle Tests teilen sich die geladenen
  Module; was ein Modul in einer Konstanten festhält, bleibt dort deutsch.
  `germanIn(element)` nennt deutsche Reste in Text, `aria-label`, `title` und Platzhaltern.
- **Sprache wechseln:** `LanguageSwitch` speichert die Wahl und lädt die
  Oberfläche neu, der Kern läuft weiter. Das Feld dazu ist auf der Anmeldeseite und in
  den Einstellungen dasselbe, `<select appLanguageSelect>`. Wer Eingaben hält, die das
  nicht überstehen, meldet sie mit `noteUnsaved` aus `shared/unsaved-question.ts` an;
  dann fragt Daylane vorher danach. Kleines, das ohne Rückfrage bleiben soll, trägt
  `keepOverReload` aus `shared/reload-memory.ts` hinüber, etwa die Eingaben zur eigenen
  App-Registrierung.
- **Datums- und Uhrzeitfelder** zeichnet WebKit. Der Kern gibt ihm die Region vor
  (`apply_locale_to_fields` in `commands/settings.rs`), beim Start und nach einem
  Wechsel. Im Browser folgen die Felder dagegen dessen eigener Sprache, auch in der
  Demo.

### Kern

`src-tauri/src/texts/` hat je Bereich ein Modul und je Text eine Funktion mit
allen Sprachen. Kommt eine Sprache dazu, nennt der Compiler jede Lücke.

```rust
pub fn timed_out(minutes: u64) -> String {
    match language() {
        De => format!("Keine Rückmeldung aus dem Browser innerhalb von {minutes} Minuten"),
        En => format!("No response from the browser within {minutes} minutes"),
    }
}
```

- Feste Texte liefern `&'static str`. Fehlertypen holen ihren Text mit
  `#[error("{}", texts::auth::timed_out(*.0))]`.
- Die Sprache gilt für das ganze Programm, nach dem Speichern der Einstellungen
  sofort für neue Texte. Regeln und Region stehen in `src-tauri/src/language.rs`.
  Ein Text entsteht deshalb erst, wenn er gebraucht wird, nie in einer Konstanten.
  Was vor dem Lesen der Einstellungen schiefgeht, hält ein Fehlertyp fest, der
  seinen Text beim Anzeigen holt (`settings::Problem`).
- **Beschädigte `settings.json`:** `language::rescue` erkennt eine Datei aus der Zeit
  vor der Sprachwahl daran, dass vor `language` schon ein anderes Feld als `startArea`
  und `lastArea` kommt. `language` muss in `GeneralSettings` deshalb an seinem Platz vor
  `theme` bleiben und immer geschrieben werden, auch als `null`; ein Test in
  `settings.rs` prüft beides.
- **Bereiche:** `notify` (Benachrichtigungen), `mail`, `attachments`, `folders`,
  `calendar`, `contacts`, `rules`, `mailboxes`, `auth`, `common` und `provider`
  für technische Fehler im Gespräch mit dem Anbieter.
- **Uhrzeiten und Daten** auf Englisch kommen aus `texts/format.rs`, für jede
  Region gleich wie in der Oberfläche. Auf Deutsch stehen sie fest in den Texten.
- **Gleiche Prüfung, gleicher Satz:** Prüft die Oberfläche dasselbe, sagt der Kern
  es auf Englisch mit denselben Worten (`src/app/texts/en/`).
- **Der Ordner für Gelöschtes** heißt in Sätzen wie im Postfach
  (`Targets::trash_name`, `Folders::trash_name`); `folders::deleted_items` gilt
  nur, solange er nicht abgeglichen ist.
- **Ersatznamen für Dateien** (`attachments::unnamed`, `rules::backup_file`) sind
  auch Texte.
- **Gespeicherte Fehler** (`last_error`) behalten die Sprache, in der sie
  entstanden sind. Code entscheidet nach `ErrorKind` oder dem Fehlertyp, nie nach
  dem Wortlaut.
- Im Test schaltet `let _english = texts::tests_support::in_english();` nur den
  eigenen Test um, `in_english_of("US")` dazu auf eine Region.
- Meldungen von Microsoft bleiben, wie sie ankommen. Meldungen für die Konsole
  bleiben deutsch und stehen direkt im Code.

### Eine weitere Sprache

1. `Language` in `src-tauri/src/language.rs` samt Kürzel und Region, `LanguageChoice`
   ebenso. Danach nennt der Compiler jeden Text im Kern, der fehlt.
2. `Language` in `src/app/texts/texts.ts`. Danach nennt die Typprüfung die übrigen
   Stellen: `PACKS` und `DEFAULT_LOCALE` in `load-language.ts`, der Name für die
   Auswahl in `language-names.ts` und die Beispieldaten der Demo.
3. `src/app/texts/<kürzel>/` mit derselben Form wie `de/` und der Sprachdatei von
   FullCalendar. Sprachen mit mehreren Mehrzahlformen bekommen sie über `plural`.
4. Die Vorsilben von Antworten in `compose-draft.ts` und die Wörter für automatische
   Absender in `senders.rs` und `sender-kind.ts` durchsehen, dazu Wortliste,
   Metainfo (`<languages>`) und `check-demo.mjs`.

Die mitgelieferte Schrift deckt lateinische Schriften ab; für Griechisch oder
Kyrillisch bräuchte es eine weitere.

### Prüfung

`npm run check:texts` zählt feste Texte im Code, auch `"de-DE"`, und vergleicht
mit `scripts/texts-baseline.json`. Die Zahl je Datei darf nur sinken, neue
Dateien beginnen bei null. Tests, Demo-Daten, Kommentare und Meldungen für die
Konsole zählen nicht. Inzwischen ist alles umgestellt und die Datei leer: Jeder
neue feste Text scheitert.

Ist eine Fundstelle doch kein Text der Oberfläche, etwa ein Wort zum Erkennen oder
eine Meldung nur für die Konsole, nimmt ein Kommentar davor sie aus. Er nennt den
Grund und gilt in Rust für die nächste Anweisung, in Vorlagen für das nächste Element:

```rust
// check:texts aus: Wörter zum Erkennen, in jeder Sprache dieselben
const NO_REPLY: &[(&str, &[&str])] = &[("antwort", &["keine", "nicht"])];
```

```html
<!-- check:texts aus: Ausschnitt aus config.json --><code>"people": true</code>
```

Sinkt eine Zahl in der Baseline, übernimmt sie dieser Befehl; danach mit einchecken:

```bash
npm run check:texts -- --update
```

`npm run check:texts -- --list src/app/features/mail` zeigt, was dort noch gezählt wird.

## CI und Releases

Alle Workflows liegen in `.github/workflows/`, laufen auf Ubuntu 24.04 mit
nur lesendem `GITHUB_TOKEN` (Schreibrechte bekommen einzelne Jobs ausdrücklich)
und nutzen Actions, die auf einen Commit-SHA gepinnt sind. CodeQL, `npm audit`,
gitleaks und Dependency Review kommen als wiederverwendbare Workflows aus
[BitShiftDev/.github](https://github.com/BitShiftDev/.github), ihre Versionen
stehen nur dort.

| Workflow | Auslöser | Prüft |
| --- | --- | --- |
| `ci.yml` | Push auf `main`, Pull Request | Angular: Build (production und Demo), `npm run check:demo`, `npm run check:colors`, `npm run check:texts`, `npm run test:scripts`, `npm run typecheck`, `npm test`. Rust: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` (mit `--locked`, `Cargo.lock` muss also aktuell sein), auch gegen Dovecot. Linux-Metadaten: `appstreamcli validate` und `desktop-file-validate`, neuester Release-Eintrag der Metainfo passt zur Version. Gebautes Paket: siehe [oben](#gebautes-paket-prüfen) |
| `security.yml` | Push auf `main`, Pull Request, montags 05:17 UTC, manuell | `npm audit`, `cargo audit` und `cargo deny` (Schwachstellen, Lizenzen, Herkunft), gitleaks über die ganze Historie, in Pull Requests zusätzlich Dependency Review; SBOM im CycloneDX-Format als Artefakt |
| `codeql.yml` | Push auf `main`, Pull Request, wöchentlich | Statische Codeanalyse für JavaScript/TypeScript, Rust und die Workflows selbst |
| `release.yml` | Manuell auf `main` oder Tag `v*` | Version, CI, Pakete samt Prüfung ihres Inhalts, Prüfsummen, SBOM, Herkunftsnachweis |

Die Regeln für Lizenzen und Quellen der Rust-Abhängigkeiten stehen in
`src-tauri/deny.toml`. Erlaubt sind nur Lizenzen, die mit GPL-3.0-or-later
vereinbar sind; Crates kommen nur von crates.io. Warnungen ohne verfügbaren
Ersatz („unmaintained“) stehen dort mit Begründung als Ausnahme.

### Release

1. In `CHANGELOG.md` stehen die Änderungen unter „Unveröffentlicht“, in
   `.github/neues.yml` oben ein Satz zur neuen Version auf Deutsch und Englisch.
2. Die Version setzen:

   ```bash
   npm run version:set -- 0.6.0
   ```

   Der Befehl ändert `package.json`, `Cargo.toml`, `tauri.conf.json` und beide
   Lockfiles, schließt den Abschnitt im CHANGELOG ab, legt den Release-Eintrag in
   der AppStream-Metainfo an und richtet deren Bilder auf den neuen Tag. Dazu
   aktualisiert er den „Stand“ von `datenschutz.md` und `sicherheitskonzept.md`,
   beide also vorher durchsehen.
3. Wer mag, ergänzt in der Metainfo eine Liste der Neuerungen. Haben sich die
   Bilder in `docs/screenshots` geändert, dort die Bildtexte prüfen. Ohne `xml:lang`
   steht das englische Bild aus `docs/screenshots/en`, das deutsche daneben als
   `<image xml:lang="de">`.
4. Nach dem Merge den Workflow
   [Release](https://github.com/BitShiftDev/daylane/actions/workflows/release.yml)
   mit „Run workflow“ auf `main` starten, das geht auch am Handy. Er setzt den Tag
   auf den neuesten Commit, sobald die CI durch ist. Den Tag selbst zu setzen, geht
   ebenso:

   ```bash
   git tag v0.6.0 && git push origin v0.6.0
   ```

`release.yml` prüft, dass der Tag zur Version in `package.json`,
`src-tauri/Cargo.toml` und `src-tauri/tauri.conf.json` passt und in
`.github/neues.yml` steht, lässt die CI laufen und legt einen Release-Entwurf an
mit:

- `.deb`, `.rpm` und AppImage (x86-64), jeweils mit Desktop-Datei aus
  `src-tauri/linux/daylane.desktop.hbs` und AppStream-Metainfo; der Workflow
  prüft, dass beide im `.deb` und `.rpm` stecken und gültig sind
- `SHA256SUMS.txt` mit den Prüfsummen aller Pakete
- `daylane-npm.cdx.json` und `daylane-cargo.cdx.json` (SBOM, CycloneDX)
- einem Herkunftsnachweis (GitHub Artifact Attestation, SLSA Build Provenance)
  für jedes Paket, prüfbar mit `gh attestation verify <Datei> --repo BitShiftDev/daylane`

Der Entwurf wird erst nach Durchsicht von Hand veröffentlicht. Danach öffnet das
Repository der Website von selbst einen Pull Request mit Version, Neuigkeit und
neu gebauter Demo, spätestens am nächsten Morgen.

Tags mit Bindestrich (`v0.6.0-beta.1`) werden Vorabversionen. Die Client-ID kommt
aus der Repository-Variable `DAYLANE_CLIENT_ID`; sie ist kein Geheimnis (siehe
[sicherheitskonzept.md](sicherheitskonzept.md)).

### Abhängigkeiten

Dependabot schlägt wöchentlich Updates für npm und Cargo vor, monatlich für
Actions. Neue Versionen übernimmt es erst nach sieben Tagen, als Schutz vor
gekaperten Paketen. Jeder Update-PR durchläuft CI, Sicherheitsprüfung und
Dependency Review.

## Aufbau

- `src/app/features/{mail,calendar,contacts}`: Angular-Oberfläche je Bereich,
  `src/app/features/areas` enthält, was sie teilen (eigene Änderungen, Abgleich,
  Meldungsleiste), `src/app/features/workspace` schaltet zwischen ihnen um,
  `src/app/features/classic` hält die Spalten der klassischen Oberfläche,
  `src/app/features/finder` das Suchfeld für alles
- `src/app/shared/icons`: eigenes Icon-Set (`icons.ts`) und `<dl-icon name="…" />`;
  im Entwicklungsmodus zeigt `/dev/icons` alle Icons in allen Größen
- `src-tauri/src/{auth,graph,imap,smtp,sync,db,commands}`: Rust-Kern (Anmeldung, Graph-Client, IMAP, SMTP, Sync, SQLite, Tauri-Kommandos)
- `src-tauri/examples/imap-probe`: Prüfprogramm für Mailserver, siehe [oben](#mailserver-prüfen)
- `src-tauri/icons`: App-Symbol; Vorlage ist `icon.svg`. Nach einer Änderung als
  PNG mit 1024 × 1024 Pixeln ausgeben und mit `npm run tauri icon <PNG>` die
  übrigen Größen erzeugen (Ordner für Android und iOS wieder löschen,
  `256x256.png` ist dasselbe Bild wie `128x128@2x.png`)
- `src-tauri/linux`: Desktop-Datei (Vorlage für das Bundle von Tauri) und
  AppStream-Metainfo, die in alle Linux-Pakete kommen

# Projektplan: Mail- und Kalender-App mit Tauri 2

Dec 8, 2026 · @Timo

## Ziel und Umfang

Daylane 1.0 ist ein Desktop-Client für Linux, mit dem man den Arbeitstag in einem Microsoft-365-Konto bestreiten kann: Mail, Kalender, Kontakte. Angenommen sind ein Entwickler in Teilzeit und Microsoft 365 als erster Anbieter.

| Bereich | In 1.0 | Später | Nicht geplant |
| --- | --- | --- | --- |
| Mail | Ordner, Lesen, Schreiben, Anhänge, Suche, Konversationen | Regeln, geteilte Postfächer, Abwesenheitsnotiz | PST-Import |
| Kalender | Tag, Woche, Monat, Einladungen, Serientermine | Terminfindung, Räume, fremde Kalender |  |
| Kontakte und Aufgaben | Kontakte, Adressvorschläge | Aufgaben (Microsoft To Do) |  |
| Konten | Ein Microsoft-365-Konto | Mehrere Konten, IMAP und CalDAV | On-Premises-Exchange |
| Erweiterungen |  | S/MIME | Outlook-Add-ins |

## Architektur und Stack

Die Angular-Oberfläche zeigt nur an, was der Rust-Kern aus der lokalen Datenbank liefert. So startet die App schnell, arbeitet offline und synchronisiert auch bei geschlossenem Fenster.

&#91;embedded content: Architektur der App\]

| Aufgabe | Wahl |
| --- | --- |
| Build und UI | Angular 22 (zoneless, OnPush), TypeScript 6 im Strict-Modus |
| Zustand | Signals in Services mit `@Service()` |
| Formulare | Signal Forms |
| Lange Listen | CDK Virtual Scroll mit fester Zeilenhöhe |
| Mail-Editor | Tiptap Core in eigener Komponente |
| HTML-Mails | DOMPurify und iframe mit `sandbox` |
| Kalenderansicht | FullCalendar mit [Angular-Adapter](https://fullcalendar.io/docs/angular) (freie Standard-Module) |
| Icons | Eigenes, von Claude gezeichnetes SVG-Set als kleines Icon-Framework (siehe unten) |
| HTTP und Datenbank | `reqwest`, `sqlx` mit SQLite |
| Token-Ablage | `keyring`-Crate (Secret Service) |
| Typen zwischen Rust und TS | `tauri-specta` |
| Tauri-Plugins | single-instance, notification, opener, updater |

Projektstruktur: `src/app/features/{mail,calendar,contacts}` für Angular, `src-tauri/src/{auth,graph,sync,db,commands}` für Rust. Ein Trait `Provider` kapselt Graph, damit IMAP und CalDAV später danebenpassen.

**Icons**

Alle Icons zeichnet Claude selbst, es wird keine fremde Icon-Bibliothek eingebunden. Sie bilden ein kleines Framework, das die ganze UI nutzt.

- Stil wie im Mockup: Raster 24 × 24 mit 2 px Innenabstand, Strichstärke 2, runde Enden und Ecken.
- Nur Kontur (`stroke="currentColor"`, `fill="none"`) und nur `path`, `line`, `circle`, `rect` und `polyline`; kein Text, keine Verläufe.
- Jedes Icon ist bei 16 px erkennbar und wird bei 16, 20 und 24 px geprüft.
- Ablage in `src/app/shared/icons/`: ein Register `icons.ts` mit den Formen je Icon und einem Typ für die erlaubten Namen.
- Nutzung nur über die Komponente `<dl-icon name="mail" />` mit Eingaben für Größe und Beschriftung; ein Tippfehler im Namen fällt schon beim Build auf.
- Die Komponente setzt die Formen über Attribut-Bindungen (`[attr.d]` usw.), nicht per `innerHTML`. So braucht es keine Ausnahme vom Sanitizer und keine Lockerung der Content Security Policy.
- Barrierefreiheit: Icons neben Text sind `aria-hidden`, alleinstehende Icons bekommen ein `aria-label`.
- Eine Übersichtsseite im Entwicklungsmodus zeigt alle Icons in allen Größen, damit das Set einheitlich bleibt.
- Das Set wächst mit den Phasen: Grundset (Ordner, Mail, Suche, Navigation) in Phase 1, die übrigen Icons jeweils mit ihrer Funktion.

## Anmeldung und Synchronisation

Abgeglichen wird per Delta-Abfrage, sodass nach dem ersten Lauf nur Änderungen übertragen werden. Graph bietet sie [unter anderem für Mails, Ordner, Termine, Kontakte und Aufgaben](https://learn.microsoft.com/graph/delta-query-overview).

**Anmeldung**

1. App in Microsoft Entra als öffentlicher Client registrieren, Redirect auf `http://localhost`.
2. Authorization Code Flow mit PKCE im Systembrowser, Rückgabe an einen kurzlebigen lokalen Port.
3. Berechtigungen: `User.Read`, `offline_access`, `Mail.ReadWrite`, `Mail.Send`, `Calendars.ReadWrite`, `Contacts.ReadWrite`.

**Regeln für die Sync-Engine**

- Den `@odata.deltaLink` je Ordner und Kalender speichern und unverändert wiederverwenden.
- Bei `410 Gone` oder ungültigem Token den betroffenen Bestand neu laden.
- Änderungen doppelt verarbeiten können: Schreiben in SQLite immer als Upsert.
- Kalender über [`calendarView/delta`](https://learn.microsoft.com/graph/delta-query-events) mit festem Zeitfenster, das die App regelmäßig verschiebt.
- Eigene Aktionen erst lokal anwenden, in eine Outbox legen und mit Wiederholung senden.
- Bei `429` die Wartezeit aus `Retry-After` einhalten.
- Ohne eigenen Server gibt es keine Push-Nachrichten: Posteingang in kurzen Abständen abfragen.

## Phasen und Meilensteine

Bis Version 1.0 sind es grob 33 bis 50 Wochen bei etwa 15 Stunden pro Woche. Das ist eine Schätzung, die nach Phase 1 überprüft werden sollte.

| Phase | Inhalt | Fertig, wenn | Wochen |
| --- | --- | --- | --- |
| 0 Machbarkeit | Entra-Registrierung, Login, Posteingang abrufen, Editor und Kalender in WebKitGTK testen | Login klappt mit dem Zielkonto und überlebt einen Neustart | 2–3 |
| 1 Mail lesen | Datenbank, Delta-Sync, Ordner, Konversationen, sichere Anzeige, Icon-Framework mit Grundset | Postfach ist offline lesbar, neue Mails erscheinen selbst | 6–8 |
| 2 Mail schreiben | Editor, Antworten, Weiterleiten, Anhänge, Entwürfe, Outbox, Suche | Eine Woche Mailalltag ohne Outlook im Web | 6–9 |
| 3 Kalender | Ansichten, Termine, Einladungen, Serien, Zeitzonen, Erinnerungen | Serien mit Ausnahmen stimmen mit Outlook überein | 10–15 |
| 4 Kontakte und Feinschliff | Kontakte, Vorschläge, Tastenkürzel, Einstellungen, Benachrichtigungen | Alle Funktionen aus dem Umfang für 1.0 sind da | 5–8 |
| 5 Veröffentlichung | Pakete, Updates, Dokumentation, Betatest | Installation auf frischem System ohne Handarbeit | 4–7 |

## Sicherheit, Tests, Auslieferung

Das größte Sicherheitsrisiko ist fremdes HTML in Mails, deshalb darf es nie Skripte oder Tauri-Kommandos erreichen.

**Sicherheit**

- Mail-HTML bereinigen und in einem iframe ohne `allow-scripts` anzeigen.
- Strenge Content Security Policy, externe Bilder erst nach Klick laden. bypassSecurityTrustHtml nur auf bereits bereinigtes HTML anwenden.
- Tauri-Capabilities auf die wirklich genutzten Kommandos beschränken.
- Token nur im Keyring, nie in Logs oder in der Datenbank.
- Datenbankdatei nur für den Benutzer lesbar, Abmelden löscht sie.

**Tests**

- Rust: Sync-Engine gegen aufgezeichnete Graph-Antworten, auch mit Duplikaten, `410` und `429`.
- Angular: Vitest und Angular Testing Library.
- Kalender: feste Testfälle für Sommerzeit, Serienausnahmen und fremde Zeitzonen.
- HTML-Anzeige: Sammlung bösartiger und kaputter Mails.

**Auslieferung**

- AppImage, `.deb` und `.rpm` aus der CI, Flatpak danach.
- Selbst-Update für das AppImage mit signierten Releases.
- Tests unter GNOME und KDE, jeweils mit Wayland.

## Risiken und nächste Schritte

Zuerst muss feststehen, dass das Zielkonto die App überhaupt zulässt.

| Risiko | Gegenmaßnahme |
| --- | --- |
| Firmen- oder Uni-IT verweigert die Zustimmung | In Phase 0 testen, sonst mit privatem Konto entwickeln |
| WebKitGTK verhält sich anders als Chrome | Editor und Kalender früh unter Linux prüfen |
| Serientermine und Zeitzonen | Termine vom Server auflösen lassen, nicht selbst berechnen |
| Umfang wächst | Alles außerhalb der Spalte „In 1.0“ zurückstellen |
| Name und Aussehen | Eigenen Namen und eigenes Design verwenden, nicht „Outlook“ |

- [x] App-Namen festlegen: Daylane
- [ ] App in Microsoft Entra registrieren
- [x] Projekt mit `npm create tauri-app@latest` anlegen (Angular, TypeScript)
- [x] Login-Prototyp bauen (PKCE, Keyring, Graph-Client; getestet gegen nachgebaute Server)
- [ ] Login mit echtem Konto testen (braucht Client-ID)

**Stand Phase 2 (11.12.2026)**

- [x] Outbox mit Wiederholung, Senden über Entwürfe beim Anbieter
- [x] Editor (Tiptap), neue Mail, Antworten, Allen antworten, Weiterleiten
- [ ] Mit echtem Konto prüfen: Markierung an Antwort-Entwürfen, Suche danach, Zitat von Exchange
- [x] Anhänge (klein direkt, groß per Upload-Session), Anhänge empfangener Mails speichern
- [x] Entwürfe speichern und weiterbearbeiten, auch in Outlook angefangene
- [x] Suche (lokaler Volltextindex und Suche beim Anbieter)
- [ ] Mit echtem Konto prüfen: Entwürfe im Entwurfsordner, Upload-Sitzung für große Anhänge, `$search` mit privatem Konto
- [ ] Eine Woche Mailalltag ohne Outlook im Web (Abschlusskriterium Phase 2)

**Stand Phase 3 (11.12.2026)**

- [x] Kalender lesen: Kalenderliste, Termine im Zeitraum drei Monate zurück bis zwölf Monate voraus, Standardkalender per `calendarView/delta`, weitere Kalender vollständig (Graph v1.0 kennt für sie kein Delta)
- [x] Ansichten Tag, Woche, Monat (FullCalendar 7), Mini-Monat, Kalender ein- und ausblenden, Termindetails mit Teilnehmenden
- [ ] Mit echtem Konto prüfen: `outlook.timezone="UTC"` bei `calendarView/delta`, ganztägige Termine, `isDefaultCalendar` bei privatem Konto
- [ ] Termine anlegen, ändern, löschen (über die Outbox)
- [ ] Auf Einladungen antworten (Zusagen, Mit Vorbehalt, Absagen)
- [ ] Serien: ganze Serie oder einzelnes Vorkommen bearbeiten
- [ ] Erinnerungen als Benachrichtigung
- [ ] Testfälle Sommerzeit, Serienausnahmen, fremde Zeitzonen; Abgleich mit Outlook (Abschlusskriterium Phase 3)

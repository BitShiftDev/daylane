# Projektplan: Mail- und Kalender-App mit Tauri 2

Dec 8, 2026 · @Timo

## Ziel und Umfang

Daylane 1.0 ist ein Desktop-Client für Linux, mit dem man den Arbeitstag in einem Microsoft-365-Konto bestreiten kann: Mail, Kalender, Kontakte. Angenommen sind ein Entwickler in Teilzeit und Microsoft 365 als erster Anbieter.

| Bereich | In 1.0 | Später | Nicht geplant |
| --- | --- | --- | --- |
| Mail | Ordner, Lesen, Schreiben, Anhänge, Suche, Konversationen | Regeln (seit Dezember 2026 in Arbeit), geteilte Postfächer, Abwesenheitsnotiz | PST-Import |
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
| Combobox und Listen mit Tastatur | `@angular/aria` (seit Phase 4, Schritt 4) |
| Mail-Editor | Tiptap Core in eigener Komponente |
| HTML-Mails | DOMPurify und iframe mit `sandbox` |
| Kalenderansicht | FullCalendar mit [Angular-Adapter](https://fullcalendar.io/docs/angular) (freie Standard-Module) |
| Icons | Eigenes, selbst gezeichnetes SVG-Set als kleines Icon-Framework (siehe unten) |
| HTTP und Datenbank | `reqwest`, `sqlx` mit SQLite |
| Token-Ablage | `keyring`-Crate (Secret Service) |
| Typen zwischen Rust und TS | Von Hand gepflegt (`tauri-specta` gestrichen, siehe offene Entscheidungen) |
| Tauri-Plugins | single-instance, opener, updater |
| Benachrichtigungen | Direkt über D-Bus (`org.freedesktop.Notifications`) mit `zbus`, statt Plugin notification (seit Phase 4, Schritt 7) |

Projektstruktur: `src/app/features/{mail,calendar,contacts}` für Angular, `src-tauri/src/{auth,graph,sync,db,commands}` für Rust. Ein Trait `Provider` kapselt Graph, damit IMAP und CalDAV später danebenpassen.

**Icons**

Alle Icons sind selbst gezeichnet, es wird keine fremde Icon-Bibliothek eingebunden. Sie bilden ein kleines Framework, das die ganze UI nutzt.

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
- [x] App in Microsoft Entra registrieren (16.12.2026, eigener Tenant; die Client-ID ist vorhanden und steht lokal in `config.json`, nicht im Repository)
- [x] Projekt mit `npm create tauri-app@latest` anlegen (Angular, TypeScript)
- [x] Login-Prototyp bauen (PKCE, Keyring, Graph-Client; getestet gegen nachgebaute Server)
- [x] Login mit echtem Konto testen (16.12.2026)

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
- [x] Termine anlegen, ändern, löschen über die allgemeine Outbox `pending_op` (wirkt sofort lokal, `transactionId` gegen doppelte Termine, Ablehnung mit „Erneut versuchen“ und „Verwerfen“)
- [x] Auf Einladungen antworten (Zusagen, Mit Vorbehalt, Absagen), mit Kommentar und wahlweise ohne Antwort an den Organisator
- [x] Serien: ganze Serie oder einzelnes Vorkommen bearbeiten, löschen und beantworten; neue Serien täglich, wöchentlich, monatlich, jährlich
- [x] Erinnerungen als Benachrichtigung (mit Phase 4, Schritt 7 am 16.12.2026)
- [x] Testfälle Sommerzeit, Serienausnahmen, fremde Zeitzonen (Rust und Angular)
- [ ] Mit echtem Konto prüfen: IANA-Zeitzonen in `start`/`end` und in `Prefer: outlook.timezone`, `transactionId`, Absage an Teilnehmende beim Löschen, neue Uhrzeit einer Serie über ihre Vorlage, Datums- und Zeitfelder in WebKitGTK
- [ ] Abgleich mit Outlook (Abschlusskriterium Phase 3)

**Plan Phase 4 (11.12.2026)**

Vorab: Der Rest von Phase 3 ist erledigt (Stand oben), bis auf Erinnerungen und die Prüfung mit echtem Konto. Die allgemeine Outbox `pending_op` gibt es damit schon; Mail-Aktionen und Kontakte hängen sich an sie an (Spalte `entity`). Erinnerungen entstehen zusammen mit den Benachrichtigungen (Schritt 7). Zusammen sind es etwa 145 bis 195 Stunden, also 10 bis 13 Wochen statt 5 bis 8, vor allem wegen der Mail-Aktionen und der allgemeinen Outbox.

| Schritt | Inhalt | Stunden |
| --- | --- | --- |
| 1 Mail-Aktionen | Gelesen/Ungelesen, Kennzeichnen, Verschieben, Archivieren, Löschen über eine allgemeine Outbox `pending_op` | 20–30 |
| 2 Kontakte abgleichen | Tabellen, FTS5-Index, `contacts_delta` je Kontaktordner, Fixtures | 15–20 |
| 3 Kontakte anzeigen | Dritter Bereich mit Liste, Suche und Details, Demo-Daten, Icons | 15–20 |
| 4 Adressvorschläge | `suggest_recipients` aus Kontakten, Korrespondenten und optional `/me/people`; Empfängerfelder als Combobox | 20–25 |
| 5 Kontakte bearbeiten | Anlegen, Ändern, Löschen über `pending_op`, Formular mit Signal Forms | 15 |
| 6 Einstellungen | `settings.json` neben `config.json`, Seite mit Konto, Allgemein, Mail, Kalender, Benachrichtigungen, Hintergrund | 15–20 |
| 7 Benachrichtigungen | Neue Mails und Erinnerungen, single-instance, optional Weiterlaufen bei geschlossenem Fenster | 20–25 |
| 8 Tastenkürzel | `ShortcutService`, Übersicht mit `?`, Kürzel ähnlich Outlook | 10–15 |
| 9 Feinschliff | Dunkles Design, leere Zustände, Fokus und Orca, Test unter GNOME und KDE, Abgleich mit dem Umfang für 1.0 | 15–25 |

**Stand Phase 4 (12.12.2026)**

- [x] Schritt 1 Mail-Aktionen: Gelesen/Ungelesen (auch beim Öffnen), Kennzeichnen, Verschieben, Archivieren, Löschen (endgültig nur in „Gelöschte Elemente“, mit Rückfrage) über `pending_op` mit `entity = 'mail'`; Aktionsleiste über dem Lesebereich, abgelehnte Änderungen in der Seitenleiste, Demo-Modus
- Abweichung von den Regeln unten: Der Graph-Client schickt schon seit Phase 1 `Prefer: IdType="ImmutableId"`, eine verschobene Mail behält also ihre ID und wird lokal einfach umgehängt. Bekommt sie doch eine neue (Antwort von `move`), wird sie ersetzt und spätere Änderungen gelten der neuen ID.
- [ ] Mit echtem Konto prüfen: `move` mit unveränderlicher ID, `PATCH` mit `flag`, `DELETE` in „Gelöschte Elemente“ (landet in „Wiederherstellbare Elemente“), 404 bei fehlendem Zielordner
- [x] Mehrfachauswahl in der Liste und Tastenkürzel für die Aktionen (mit Schritt 8 am 20.12.2026)
- [x] Schritt 2 Kontakte abgleichen: Tabellen `contact_folder` und `contact`, FTS5-Index `contact_search` (mit Präfix-Index für Vorschläge), Ordnerliste vollständig je Lauf, `contacts/delta` je Ordner, Fixtures und Tests (Duplikate, Abbruch, `410`, `429`, verschobener Kontakt), Abgleich im Hintergrund alle 15 Minuten
- Abweichung: Graph nennt den Standardordner „Kontakte“ nicht unter `/me/contactFolders`. Seine ID kommt aus `/me/contacts?$top=1&$select=parentFolderId`, sonst aus `parentFolderId` der Unterordner. Ohne beides (keine Kontakte, keine Unterordner) wird nichts abgeglichen, bis der erste Kontakt da ist. Unterordner von Unterordnern holt die App nicht.
- Abweichung: Beim Kontakt-Delta heißt `null` „geleert“, ein fehlendes Feld „unverändert“; der Upsert behält nur fehlende Felder.
- [ ] Mit echtem Konto prüfen: Fehlt der Standardordner wirklich in `/me/contactFolders` (Geschäfts- und privates Konto)? Liefert `contacts/delta` vollständige Kontakte oder nur geänderte Felder, und kommt ein geleertes Feld als `null`? `@removed` beim Verschieben zwischen Ordnern, `$select` im Delta
- [x] Schritt 3 Kontakte anzeigen (13.12.2026): dritter Bereich in der Leiste mit Ordnern und Anzahl, Liste (alle oder je Ordner, Virtual Scroll), Suche über `contact_search` im gewählten Ordner, Details mit Mail, Telefon, Arbeit, Webseite, Anschriften, Geburtstag, Kategorien und Notizen; „Mail schreiben“ wechselt in die Mail. Kommandos `sync_contacts`, `contact_folders`, `contacts`, `contact_detail`; Demo-Daten und Icons (`phone`, `building`, `cake`, `globe`, `tag`)
- Abweichung: Der Bereich wechselt über einen `WorkspaceStore` statt lokal im `Workspace`, damit andere Bereiche (Kontakt → neue Mail) umschalten können.
- [ ] Mit echtem Konto prüfen: Name des Standardordners (kommt er wirklich ohne Namen?), Platzhalterjahr bei Geburtstagen ohne Jahr, Webseiten ohne Schema
- [x] Schritt 4 Adressvorschläge (13.12.2026): `suggest_recipients` aus Kontakten (`contact_search` nur über Name und Mailadressen) und Korrespondenten (Empfänger eigener, Absender empfangener Mails aus `message_search`), Rangfolge nach Kontakt und Häufigkeit, automatische Absender nur nach eigener Mail; `suggest_people` über `/me/people` hinter dem Schalter `people` in `config.json` (fragt dann `People.Read` an). An, Cc und Bcc als Combobox mit `@angular/aria`, Demo-Daten
- Abweichung: Korrespondenten stehen in keiner eigenen Tabelle; die Abfrage liest die passenden Mails aus dem Volltextindex (höchstens 1000). So bleibt nichts zu pflegen, und gelöschte Mails fallen von selbst heraus.
- Abweichung: Die Empfängerzeilen bleiben Text (`Name <Adresse>, …`) statt Chips, damit Entwürfe, Prüfung und Einfügen unverändert funktionieren. Enter ohne offene Liste sendet nicht mehr (Strg+Enter bleibt).
- [ ] Mit echtem Konto prüfen: `/me/people` mit `$search` (Geschäfts- und privates Konto), Antwort ohne `People.Read` (403?), Geschwindigkeit der Korrespondenten-Abfrage bei großem Postfach
- [x] Schritt 5 Kontakte bearbeiten (13.12.2026): Anlegen (im gewählten Ordner, sonst im Standardordner), Ändern und Löschen über `pending_op` mit `entity = 'contact'`; Formular mit Signal Forms (Name, Anzeigename, drei Mailadressen, Mobil, je zwei Nummern geschäftlich und privat, Arbeit, Webseite, zwei Anschriften, Geburtstag, Notizen); nur geänderte Felder gehen an Graph, Unbekanntes bleibt; abgelehnte Änderungen mit „Erneut versuchen“ und „Verwerfen“; Demo-Daten und Tests
- Abweichung: Graph kennt bei Kontakten keine `transactionId`. Neue Kontakte tragen stattdessen die MAPI-Eigenschaft der Outbox (`DaylaneOutboxId`) mit der ID der Änderung; nach verlorener Antwort sucht der nächste Versuch per `$filter` danach.
- Abweichung: Ist der Standardordner unbekannt, geht der Kontakt an `/me/contacts`, und die Antwort (`parentFolderId`) trägt den Standardordner nach. Auch bei bekanntem Standardordner wird dorthin über `/me/contacts` angelegt.
- [ ] Mit echtem Konto prüfen: `singleValueExtendedProperties` beim Anlegen und `$filter` darauf unter `/me/contacts` und `/me/contactFolders/{id}/contacts`, `null` zum Leeren von Texten, Anschrift mit leeren Teilen zum Leeren, Geburtstag als `T12:00:00Z` (bleibt der Tag in Outlook gleich?), `displayName` beim Ändern von Vor- und Nachname, `DELETE` landet in „Gelöschte Elemente“
- [x] Schritt 6 Einstellungen (13.12.2026): `settings.json` neben `config.json` (`src-tauri/src/settings.rs`, Kommandos `settings` und `update_settings`), Seite als vierter Bereich unten in der Leiste mit Konto, Allgemein, Mail, Kalender, Benachrichtigungen und Hintergrund; jede Änderung wirkt sofort. Bereich, Gruppierung, Kalenderansicht und ausgeblendete Kalender aus dem `localStorage` werden einmalig übernommen und dort gelöscht. Neu einstellbar: Bereich beim Start, Design, Gelesen beim Öffnen, Wochenbeginn, Beginn von Tag und Woche, Erinnerungen neuer Termine, Abrufabstand (wirkt sofort im Rust-Kern). Demo-Daten und Tests
- Abweichung: Das Design (System, hell, dunkel) ist schon dabei, weil die Farben ohnehin über `light-dark()` laufen; es setzt nur `color-scheme`. Den Feinschliff für dunkel (Mail-iframe, FullCalendar) bringt Schritt 9.
- Abweichung: Die Schalter unter „Benachrichtigungen“ werden schon gespeichert, wirken aber erst mit Schritt 7; die Seite sagt das. „Weiterlaufen bei geschlossenem Fenster“ kommt mit Schritt 7 unter „Hintergrund“ dazu (offene Entscheidung unten).
- Abweichung: Client-ID, Tenant und `people` bleiben in `config.json` und sind auf der Seite nur zu sehen. Ändern über die Oberfläche hieße die Datei schreiben, neu anmelden und Berechtigungen neu anfragen; das lohnt sich erst mit mehreren Konten.
- Abweichung: Eine unlesbare `settings.json` wird als `settings.json.bak` beiseitegelegt statt überschrieben; die App startet dann mit Vorgaben und meldet das auf der Seite.
- [ ] In der Tauri-App prüfen: `settings.json` entsteht beim ersten Start mit den Werten aus dem `localStorage` von WebKitGTK, Abrufabstand wirkt (Log), Design hell/dunkel unter GNOME und KDE
- [x] Schritt 7 Benachrichtigungen (16.12.2026): Modul `src-tauri/src/notify/` (was gemeldet wird) und `commands/notifications.rs` (ob und wohin). Neue Mails: Der Abgleich des Posteingangs merkt sich neu eingefügte Mails (`sync_messages_tracking_new`, leer bei Vollabgleich), gemeldet werden die noch ungelesenen, nur ohne Fensterfokus, bis drei einzeln, ab vier als Sammelmeldung. Erinnerungen: Takt alle 30 s über `reminder_candidates`, Tabelle `reminder_notified` (Migration 0009, Beginn im Schlüssel), verpasste der letzten 15 Minuten nachgeholt, ganztägige ab Mitternacht Ortszeit (`jiff`). Klick führt über das Ereignis `notification-opened` zur Mail (samt „gelesen beim Öffnen“), zum Posteingang oder zum Termin an seinem Tag. `tauri-plugin-single-instance`; Einstellung „Bei geschlossenem Fenster weiterlaufen“ und Kommando `quit`. Tests in Rust und Angular, Demo-Modus
- Abweichung: Kein Plugin notification und kein `notify-rust`. Das Plugin kennt unter Linux keine Klicks; `notify-rust` 4.19 bringt zbus 6 als zweite Version mit, öffnet je Meldung eine Verbindung und ruft intern `unwrap()` auf, was mit `panic = "abort"` die App beenden könnte. Stattdessen spricht `notify/desktop.rs` den Dienst mit dem vorhandenen zbus 5 an: eine Verbindung, Fähigkeiten `actions` und `body-markup` werden abgefragt, Signale `ActionInvoked`, `NotificationClosed` und `ActivationToken`.
- Abweichung: Erinnerungen werden erst als gemeldet vermerkt, dann angezeigt. Scheitert die Anzeige, fehlt eine Erinnerung, statt alle 30 Sekunden zu wiederholen.
- Abweichung: Ein Klick auf eine Erinnerung lässt ein offenes Terminformular offen (nichts Eingegebenes geht verloren); ein Mail-Entwurf schließt sich wie beim Klick in die Liste und bleibt gespeichert.
- [ ] Unter GNOME und KDE (Wayland) prüfen: Erscheinen die Meldungen mit Symbol und Zuordnung zur App (`desktop-entry` „Daylane“ passt zur `.desktop`-Datei der Pakete?), führt ein Klick zur Mail bzw. zum Termin, holt das Aktivierungstoken das Fenster wirklich nach vorn (`gtk_window_set_startup_id` vor `present`), Sammelmeldung bei vier Mails, Erinnerung nach Ruhezustand nachgeholt
- [ ] Unter GNOME und KDE prüfen: Zweiter Start holt das versteckte Fenster nach vorn (ohne Token zeigt GNOME eventuell nur „Daylane ist bereit“), Schließen mit und ohne „Weiterlaufen“, „Daylane beenden“
- [x] Schritt 8 Tastenkürzel (20.12.2026): `ShortcutService` in `src/app/shared/shortcuts/` mit dem Register `SHORTCUTS`; ein Listener am Dokument und an jedem Mail-iframe, Komponenten melden ihre Handler mit `registerShortcuts` an, der zuletzt angemeldete gewinnt (Werkzeugleiste vor Mailansicht), `false` gibt die Taste weiter. Übersicht mit `?` als Dialog, dazu ein Knopf mit neuem Icon `keyboard` in der Leiste; Knöpfe tragen `aria-keyshortcuts` und das Kürzel im Tooltip. Belegung nach Outlook im Web mit den Strg-Varianten aus Outlook für Windows (Liste in `docs/funktionen.md`). Mehrfachauswahl in der Mailliste (Strg+Klick, Umschalt+Klick, Umschalt+Pfeil, Strg+A, Esc), Aktionen gehen je Ordner gesammelt an `apply_mail_action`; der Rust-Kern nahm schon mehrere IDs an. Pfeiltasten auch in der Kontaktliste. Tests in Angular
- Abweichung: Strg+Q („gelesen“ in Outlook) ist nicht belegt, weil es unter Linux beendet; gelesen ist Q wie in Outlook im Web.
- Abweichung: Pfeiltasten, Pos1, Ende und Strg+A wirken nur mit Fokus in der Liste, sonst scrollen sie bzw. markieren Text. Durch die Mails blättert man von überall mit Strg+. und Strg+,.
- Abweichung: N und Strg+N verdrängen kein offenes Termin- oder Kontaktformular, dessen Eingaben sonst verloren wären; ein Mail-Entwurf wird ohnehin gespeichert.
- Abweichung: Antworten per Taste gilt der neuesten Mail der offenen Konversation und lädt dafür `message_detail` (für „Allen antworten“); offline ohne gespeicherten Text antwortet es nur an den Absender.
- Abweichung: Die Mailliste bleibt eine Liste von Knöpfen; gewählte Zeilen tragen für Screenreader „Ausgewählt:“. Eine Listbox mit `aria-multiselectable` (`@angular/aria` zusammen mit Virtual Scroll) gehört zur Prüfung mit Orca in Schritt 9. (Listbox erledigt mit Schritt 9, Teil 2, ohne `@angular/aria`.)
- [ ] In der Tauri-App unter GNOME und KDE prüfen: Lösen Strg+R, Strg+F, F5 oder F9 in WebKitGTK nichts Eigenes aus? Wirken die Kürzel mit Fokus im Mailtext (iframe)? Sind Strg+Alt+1, 3, 4 vom Desktop belegt? Klappt V die Ordnerauswahl auf (`showPicker`), und ändert ein Pfeil in der zugeklappten Auswahl schon den Ordner? Liest Orca `aria-keyshortcuts`?
- [x] Schritt 9 Feinschliff, Teil 1 (20.12.2026): Mailtext im dunklen Design dunkel, wenn die Mail keine eigenen Farben setzt (Farben in `style`, Stylesheet, `bgcolor`, `<font color>`, Attribute am `<body>`); Mails mit eigenen Farben bleiben hell. Ein Knopf im Mailtext zeigt eine dunkle Mail hell, nur für diese Mail. `ColorScheme` (`src/app/features/settings/color-scheme.ts`) sagt, ob die App gerade dunkel ist. Leere Zustände mit `<dl-empty-state>` (Symbol, Satz, Hinweis) je Ordnerrolle, für die Suche, ohne gewählte Mail und in den Kontakten. Fokus: `dlStep` setzt ihn in Rückfragen und gibt ihn beim Abbrechen zurück, `rescueFocus` holt ihn nach Archivieren, Löschen, Verschieben und geschlossenen Formularen in die Liste zurück (Mail, Kontakte, Kalender). Icons `sun` und `moon`, Demo-Newsletter mit eigenen Farben, Tests
- Abweichung: Keine Umkehrung der Farben fremder Mails wie in Outlook. Schon Textfarben wie `color: #1F497D` aus Outlook würden auf dunklem Grund unlesbar; lieber hell lassen als raten. Dadurch bleiben viele Geschäftsmails hell. (Überholt seit 01.01.2027: Im dunklen Design passt Daylane die Farben jeder Mail an, das Original zeigt ein Knopf, siehe [funktionen.md](../funktionen.md).)
- Abweichung: Die Attribute von `<body>` (etwa `bgcolor`) übernimmt die Anzeige weiterhin nicht, sie zählen nur für die Entscheidung hell oder dunkel.
- [x] Schritt 9 Feinschliff, Teil 2 (20.12.2026): Mailliste als Listbox mit Mehrfachauswahl (`role="listbox"`, `aria-multiselectable`, benannt über `aria-labelledby` nach der Überschrift); Zeilen sind Optionen statt Knöpfe, mit `aria-selected` (offene Zeile bzw. Mehrfachauswahl), `aria-setsize` und `aria-posinset`, „Ausgewählt:“ für Screenreader entfällt. Roving tabindex: Tab erreicht die zuletzt fokussierte bzw. offene Zeile, außerhalb des gerenderten Ausschnitts dessen erste. Neue Kürzel in der Liste: Enter öffnet, Leertaste nimmt zur Auswahl dazu (Taste `Space` im Register). „ResizeObserver loop“: Der Beobachter der Mailhöhe gehört jetzt zum Fenster des iframes. Abgleich mit dem Umfang für 1.0 (siehe unten). Tests in Angular, geprüft in der Demo
- Abweichung: Die Rollen stehen von Hand statt über `ngListbox` aus `@angular/aria`. Die Listbox kennt nur gerenderte Optionen und entfernt nach jedem Rendern Werte aus ihrer Auswahl, deren Option fehlt; mit Virtual Scroll fiele so die Mehrfachauswahl beim Blättern weg. Außerdem brächte sie eine eigene Tastaturbelegung mit, die mit `ShortcutService` konkurrierte. Die Kontaktliste bleibt eine Liste von Knöpfen (keine Mehrfachauswahl).
- Abweichung: „ResizeObserver loop completed with undelivered notifications“ kam vom `ResizeObserver` der Mailansicht. Er stammte aus dem Hauptfenster, beobachtete aber den `<body>` im iframe; änderte die neue Höhe dort die Breite (Bildlaufleiste im Lesebereich), meldete der Browser das im Hauptfenster, und `provideBrowserGlobalErrorListeners` gab es als Fehler aus. Die Meldung war harmlos. Nach der Änderung trat sie in der Demo bei rund 20 geöffneten Mails nicht mehr auf; weil sie schon vorher selten war, ist das kein Beweis.
- Abgleich mit dem Umfang für 1.0 (20.12.2026): Alles aus der Spalte „In 1.0“ ist umgesetzt: Mail (Ordner, Lesen, Schreiben, Anhänge, Suche, Konversationen), Kalender (Tag, Woche, Monat, Einladungen, Serientermine), Kontakte und Adressvorschläge, ein Microsoft-365-Konto. Aus „Sicherheit“: Mail-HTML bereinigt und im iframe ohne Skripte, eigene CSP, externe Bilder erst nach Klick, Token nur im Schlüsselbund, Datenverzeichnis `0700` und Datenbank verschlüsselt. Abweichung von „Abmelden löscht sie“: `sign_out` löscht alle Daten des Kontos in der Datenbank (`remove_account`, samt Outbox, Entwürfen und Anhängen), die verschlüsselte Datei selbst bleibt; so steht es auch in `docs/datenschutz.md`. Die 56 Kommandos stehen genau einmal in `capabilities/default.json`, keins mehr und keins weniger. Offen bis zum Abschlusskriterium von Phase 4 sind nur Prüfungen, kein Code: die Punkte „Mit echtem Konto prüfen“ der Schritte 1 bis 5, die Tests unter GNOME und KDE (Schritte 6 bis 9) und die Prüfung mit Orca.
- [ ] Mit Orca unter GNOME prüfen: Liest Orca die Mailliste als Liste mit Mehrfachauswahl, mit „ausgewählt“ und „3 von 40“? Folgt die Ansage den Pfeiltasten, auch wenn Virtual Scroll neue Zeilen rendert? Wird Umschalt+Pfeil als erweiterte Auswahl angesagt? Liest Orca `aria-keyshortcuts`, die leeren Zustände und den zurückgegebenen Fokus?
- [ ] In der Tauri-App unter GNOME und KDE prüfen: Folgt `prefers-color-scheme` in WebKitGTK dem Desktop (Design „System“), auch beim Umschalten im laufenden Betrieb? Blitzt beim Laden einer dunklen Mail Weiß auf? Liest Orca die leeren Zustände und den zurückgegebenen Fokus sinnvoll vor?

**Regeln für die Umsetzung**

- Aktionen wirken lokal sofort. Ein Delta-Upsert überschreibt keine Felder, für die noch eine Änderung aussteht.
- `move` vergibt bei Graph eine neue ID: Die Mail wird lokal im alten Ordner entfernt, der Abgleich des Zielordners bringt sie neu. Unveränderliche IDs (`Prefer: IdType="ImmutableId"`) erst bei einem ohnehin nötigen Neuabgleich.
- Endgültig löschen nur im Ordner „Gelöschte Elemente“, sonst nach „Gelöschte Elemente“ verschieben.
- Kontakte: Bei Konflikten gewinnt die letzte Änderung.
- Einstellungen liegen in `settings.json`, damit Abmelden sie nicht löscht. Werte aus `localStorage` werden einmalig übernommen.
- Benachrichtigungen für neue Mails entscheidet der Rust-Kern: nur neu eingefügte, ungelesene Mails im Posteingang, nie beim ersten Abgleich oder einem Neuabgleich, nur ohne Fensterfokus, ab vier Mails als Sammelmeldung.
- Erinnerungen: Ein Takt alle 30 s prüft `start - reminder_minutes`. Gemeldete Erinnerungen stehen in `reminder_notified`, verpasste der letzten 15 Minuten werden nachgeholt.
- Tastenkürzel ohne Strg reagieren nicht in Eingabefeldern und im Editor. Der Listener hängt auch am Mail-iframe.

**Offene Entscheidungen**

- [ ] `People.Read` (und eventuell `User.ReadBasic.All`) mit in den Antrag an die IT aufnehmen. Empfehlung: `People.Read` ja, im Code optional halten. (Im Code optional seit 13.12.2026: Schalter `people` in `config.json`.)
- [x] `tauri-specta` aus dem Stack gestrichen (12.12.2026): Die Typen zwischen Rust und TypeScript werden weiter von Hand gepflegt.
- [x] Phase 3 mit dem Schreiben von Terminen und der allgemeinen Outbox vor Phase 4 abschließen (erledigt am 11.12.2026).
- [x] Spike Klick auf Benachrichtigungen (16.12.2026): weder Plugin noch `notify-rust`, sondern eigene Anbindung an `org.freedesktop.Notifications` mit zbus 5 und der Aktion `default` (siehe Stand Schritt 7). Der Test unter GNOME und KDE steht noch aus.
- [x] Weiterlaufen bei geschlossenem Fenster (16.12.2026): Rückkehr über einen zweiten Start oder einen Klick auf eine Meldung, ohne Tray-Symbol; abschaltbar und standardmäßig aus. Ein Tray-Symbol kann später dazukommen.

**Plan Phase 5 (20.12.2026)**

Vorab: Die Pakete (`.deb`, `.rpm`, AppImage) entstehen seit 0.1.0 im Release-Workflow, mit Prüfsummen, SBOM und Herkunftsnachweis. Es fehlen die Angaben für Softwarezentren, ein Test auf frischen Systemen, Updates, Flatpak und der Betatest. Die offenen Prüfungen mit echtem Konto, unter GNOME und KDE und mit Orca aus den Phasen 2 bis 4 werden Teil des Testplans für den Betatest. Zusammen etwa 65 bis 105 Stunden, also 4 bis 7 Wochen wie geschätzt.

| Schritt | Inhalt | Stunden |
| --- | --- | --- |
| 1 Paketinhalt | AppStream-Metainfo, eigene Desktop-Datei, Lizenz, Homepage und Abschnitt in den Paketen, Prüfung in der CI und am fertigen Paket | 5–10 |
| 2 Installationstest | Release-Pakete in frischen Containern (Ubuntu 24.04, Debian 13, Fedora) installieren und starten: Xvfb, D-Bus, Schlüsselbund, bis zur Anmeldeseite; fehlende Abhängigkeiten nachtragen; AppImage ebenso | 15–20 |
| 3 Updates | Selbst-Update für das AppImage mit `tauri-plugin-updater` und signiertem `latest.json` am Release; `.deb` und `.rpm` nur Hinweis auf eine neue Version; Einstellung und Dokumentation | 15–20 |
| 4 Flatpak | Manifest mit GNOME-Runtime, Quellen offline (`flatpak-cargo-generator`, `flatpak-node-generator`), Desktop-Datei und Symbol unter der App-ID, Rechte für Secret Service und Benachrichtigungen, Einreichung bei Flathub | 15–25 |
| 5 Dokumentation | Erste Schritte für Anwender, `betrieb.md` um Updates und Flatpak, Release-Ablauf samt Metainfo | 5–10 |
| 6 Betatest | Version `0.9.0-beta.1`, Issue-Vorlagen, Protokolle für Fehlerberichte, Testplan aus den offenen Prüfungen, danach 1.0 | 10–20 |

**Stand Phase 5**

- [x] Schritt 1 Paketinhalt (20.12.2026): AppStream-Metainfo `src-tauri/linux/io.github.BitShiftDev.daylane.metainfo.xml` (englisch mit deutscher Übersetzung, Kategorien, Stichwörter, Links, Mindestbreite 900 px, Markenfarben aus `--accent`, OARS, fünf Bilder aus dem Demo-Modus am Tag `v0.1.0`, Release 0.1.0) unter `/usr/share/metainfo/` in allen drei Paketen. Eigene Desktop-Datei aus `src-tauri/linux/daylane.desktop.hbs` für `.deb`, `.rpm` und AppImage: `GenericName`, Kommentar englisch und deutsch, Kategorien `Office;Email;Calendar;ContactManagement;`, `Keywords`, `StartupWMClass`, `SingleMainWindow`, `X-GNOME-UsesNotifications`. In `tauri.conf.json` Herausgeber, Homepage, Lizenz und beim `.deb` der Abschnitt `mail`; Symbole in 32, 128, 256 und 512 px (bisher landete das große unter `hicolor/256x256@2`, das kein Symbolthema kennt). Die CI prüft Metainfo (`appstreamcli validate`), Desktop-Datei (`desktop-file-validate`) und dass der neueste Release-Eintrag zur Version passt; der Release-Workflow prüft dieselben Dateien im fertigen `.deb` und ihre Pfade im `.rpm`
- Abweichung: Die Desktop-Datei heißt weiter `Daylane.desktop`, weil Tauri den Namen aus `productName` bildet; die Metainfo verweist mit `launchable` darauf. Flathub verlangt `io.github.BitShiftDev.daylane.desktop`, das klärt Schritt 4 (offene Entscheidung unten).
- [ ] Unter GNOME und KDE prüfen: Zeigen GNOME Software und Discover das installierte `.deb` bzw. `.rpm` mit Beschreibung und Bildern? Ordnet die Shell das Fenster unter Wayland der Desktop-Datei zu (Symbol im Dock statt eines allgemeinen)?

**Offene Entscheidungen Phase 5**

- [ ] Die Suche nach Updates spricht mit GitHub, bisher redet Daylane nur mit Microsoft (README, `datenschutz.md`). Empfehlung: nur im AppImage, beim ersten Start fragen, in den Einstellungen abschaltbar, und die Dokumentation entsprechend ändern.
- [ ] Signaturschlüssel für Updates (`tauri signer generate`): Den privaten Schlüssel legt der Projektinhaber als Secret `TAURI_SIGNING_PRIVATE_KEY` bei GitHub ab, der öffentliche kommt in `tauri.conf.json`. Vor Schritt 3 nötig.
- [ ] Desktop-Datei und Fenster-ID: Für Flatpak müssen Desktop-Datei, Symbol und `desktop-entry` der Benachrichtigungen `io.github.BitShiftDev.daylane` heißen. Entweder nur im Flatpak umbenennen oder überall, dann mit `enableGTKAppId` (Wechselwirkung mit `tauri-plugin-single-instance` prüfen).
- [ ] Paketquellen für apt und dnf, damit `.deb` und `.rpm` über die Systemaktualisierung kommen: nach 1.0.

# Graph-Testdaten

Antworten im Format von Microsoft Graph (v1.0) für die Tests der Sync-Engine.
Von Hand geschrieben nach den Beispielen auf Microsoft Learn; IDs sind zur
Lesbarkeit gekürzt (echte IDs sind lange Base64-Zeichenketten).

Echte Antworten lassen sich mit dem Graph Explorer
(https://developer.microsoft.com/graph/graph-explorer) ergänzen.
Vor dem Einchecken persönliche Daten entfernen.

| Datei | Inhalt |
| --- | --- |
| `folders_initial.json` | Erstabgleich der Ordner, fünf Ordner |
| `folders_delta_1.json` | Ungelesen-Zähler des Posteingangs geändert (nur geändertes Feld), Unterordner entfernt |
| `inbox_initial_1.json` | Erstabgleich Posteingang, Seite 1 von 2 (msg-1, msg-2) |
| `inbox_initial_2.json` | Erstabgleich Posteingang, Seite 2 von 2 (msg-3) |
| `inbox_delta_1.json` | msg-1 gelesen (nur geändertes Feld), msg-2 entfernt, msg-4 neu |
| `inbox_resync.json` | Neuabgleich nach 410: nur noch msg-1 und msg-4 |
| `inbox_delta_msg4_removed.json` | msg-4 aus dem Posteingang entfernt (verschoben) |
| `archive_initial_msg4.json` | Erstabgleich Archiv mit msg-4 |
| `body_msg1_html.json` | Text von msg-1 als HTML, mit Link, Zählpixel und Skript |
| `body_msg3_text.json` | Text von msg-3 als reiner Text |
| `calendars.json` | Kalenderliste: Standardkalender, Geburtstage (eigene Farbe), Feiertage |
| `calendars_without_holidays.json` | Feiertage entfernt, Geburtstage umbenannt |
| `events_initial_1.json` | Erstabgleich Standardkalender (`calendarView/delta`), Seite 1 von 2: Besprechung mit Teilnehmenden, Vorkommen einer Serie |
| `events_initial_2.json` | Seite 2 von 2: zweites Vorkommen, ganztägiger Termin über zwei Tage |
| `events_delta_1.json` | Besprechung verschoben und zugesagt (nur geänderte Felder), Vorkommen gelöscht |
| `events_resync.json` | Neuabgleich: nur noch der ganztägige Termin |
| `birthdays_view.json` | Geburtstagskalender über `calendarView` ohne Delta, eine Seite ohne Link |
| `birthdays_view_empty.json` | Geburtstagskalender ohne Termine im Zeitraum |
| `events_dst_series.json` | Wöchentliche Serie montags 9 Uhr Berliner Zeit über die Umstellung auf Sommerzeit, Seite 1 von 2: im Winter 08:00Z, im Sommer 07:00Z |
| `events_dst_series_delta.json` | Seite 2 von 2: Ausnahme (11 Uhr statt 9 Uhr), Termin aus New York in UTC, abgesagtes Vorkommen am Tag der Umstellung |
| `event_created.json` | Antwort auf das Anlegen eines Termins (`POST /calendars/{id}/events`) in UTC |
| `event_master_berlin.json` | Serienvorlage mit Beginn und Ende in Berliner Ortszeit (`Prefer: outlook.timezone`) |
| `contact_folders.json` | Kontaktordner unter dem Standardordner `cf-default`: Kollegen, Familie (Liste ohne Delta, ohne Link) |
| `contact_folders_without_family.json` | Familie entfernt, Kollegen umbenannt |
| `contacts_initial_1.json` | Erstabgleich Standardordner (`contacts/delta`), Seite 1 von 2: Jana (vollständig, zwei Adressen, Anschrift, Geburtstag), Tom |
| `contacts_initial_2.json` | Seite 2 von 2: Dr. Renée Müller (Umlaute und Akzent für die Suche) |
| `contacts_delta_1.json` | Jana: Position geändert, Mobilnummer, private Nummern und Geschäftsanschrift geleert (`null`); Tom entfernt; Sam neu |
| `contacts_resync.json` | Neuabgleich nach 410: nur noch Sam |
| `contacts_family.json` | Ordner Familie: Oma Ilse ohne Mailadresse, mit Privatanschrift |

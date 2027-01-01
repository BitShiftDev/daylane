# Wortliste Deutsch/Englisch

Oberfläche (`src/app/texts`) und Kern (`src-tauri/src/texts`) haben eigene
Textdateien. Damit beide für dieselbe Sache dasselbe Wort nehmen, gilt diese
Liste. Fehlt ein Begriff, kommt er hier dazu, bevor er das erste Mal übersetzt wird.

Wie man Texte ergänzt, steht in [entwicklung.md](entwicklung.md#texte-und-sprachen).

## Schreibweise

- **Britisches Englisch** („organisation“, „colour“), passend zu den
  britischen Datumsangaben. Namen von Microsoft bleiben, wie Microsoft sie schreibt.
- **Anrede** wie auf Deutsch: locker und direkt, „you“ und „your“, ohne
  Ausrufezeichen. „Please“ nur, wo auch auf Deutsch „Bitte“ steht.
- **Großschreibung** wie im Satz: „New event“, nicht „New Event“. Auch Knöpfe
  und Überschriften.
- **Zeichen:** typografische Anführungszeichen “…” und Apostroph ’, Gedankenstrich
  – mit Leerzeichen. Drei Punkte stehen ohne Leerzeichen davor: „Loading…“,
  auf Deutsch „Lädt …“.
- **Kurzformen** wie „can’t“ und „you’re“ sind erwünscht.
- **Tasten:** Strg heißt Ctrl, Umschalt Shift, Entf Delete, Einfg Insert, Pos1 Home,
  Ende End, Leertaste Space. Die Namen liefert `chordLabel`.

## Bereiche und eigene Begriffe

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Zeitspur | Timeline | Oberfläche und Ansicht; im Claim „All in one lane“ |
| klassische Oberfläche | classic layout | |
| Oberfläche (Zeitspur oder klassisch) | layout | |
| Bereich | area | Mail, Kalender, Kontakte, Einstellungen |
| Seitenleiste | sidebar | |
| Angekommen | Arrived | Startansicht der Zeitspur |
| Erledigt | Done | Knopf und Zustand; Verb „mark as done“ |
| Offen, Kommt, Bisher | Open, Coming up, Earlier | auf der Seite einer Person |
| Zettel | note | eine eingeplante Mail auf der Zeitspur |
| einplanen, eingeplant | schedule, scheduled | eine Mail in eine Lücke legen |
| Lücke, freie Zeit | free slot | |
| Platz einer Mail, „liegt heute um 12:00“ | slot, “has a slot today at 12:00” | |
| Umschalter | account switcher | |
| Alle Konten | All accounts | |
| Von Menschen / Automatisch | From people / Automated | Gruppen in „Angekommen“ |
| Personen | People | in der Zeitspur |
| Kontakte | Contacts | in der klassischen Oberfläche |
| Einstellungen | Settings | |
| Tastenkürzel | keyboard shortcut | |
| Befehl, Treffer | command, result | im Suchfeld |
| Aussehen | appearance | Überschrift in den Einstellungen |
| Design (hell, dunkel) | theme (light, dark) | |
| Anzeigesprache | display language | Sprachwahl; „Deutsch“ und „English“ bleiben, wie sie sind |
| Akzent, Rahmen, Nebentext | accent, frame, secondary text | Farbrollen |
| Himmel der Zeitspur | timeline sky | |

## Konto und Anmeldung

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| anmelden, Anmeldung | sign in, sign-in | nie „log in“; Verb getrennt, Nomen mit Strich |
| abmelden | sign out | |
| erneut anmelden | sign in again | |
| Konto | account | |
| geteiltes Postfach | shared mailbox | |
| Vollzugriff, „Senden als“, „Senden im Auftrag“ | full access, “Send as”, “Send on behalf” | Rechte an einem geteilten Postfach, wie bei Microsoft |
| Zustimmung | consent | bei Microsoft, für das eigene Konto; „Microsoft needs your consent“, nicht „consent at Microsoft“ |
| Freigabe durch die IT | approval | durch Admins, für die ganze Organisation |
| deine IT | your IT department | |
| App-Registrierung, Client-ID, Tenant | app registration, client ID, tenant | wie in Microsoft Entra |
| Schlüsselbund | keyring | |

## Mail

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Mail (eine) | message | „3 messages“ |
| Mail (der Bereich) | Mail | |
| Mailliste, Lesebereich | message list, reading pane | |
| Konversation, Unterhaltung | conversation | |
| Posteingang | inbox | als Ordner „Inbox“; Namen eigener Ordner werden nie übersetzt |
| Entwürfe, Gesendete Elemente, Archiv, Junk-E-Mail (Ordner) | Drafts, Sent Items, Archive, Junk Email | Standardordner heißen in der Sprache der Oberfläche, wie in Outlook (`role_name`) |
| Postausgang | outbox | |
| Server zum Senden | outgoing server | der SMTP-Server eines IMAP-Kontos |
| als gesendet ablegen | file as sent | im Postausgang, wenn offen ist, ob eine Mail hinausging |
| Ordner, Unterordner | folder, subfolder | |
| Gelöschte Elemente | Deleted Items | Standardordner, siehe oben; in Sätzen über `trashName` |
| Eintrag (Zeile der Liste) | item | eine Mail oder Konversation, „3 items selected“ |
| Absender, Empfänger | sender, recipient | |
| Von, An, Datum | From, To, Date | Cc und Bcc bleiben |
| Entwurf | draft | |
| Anhang | attachment | |
| Betreff | subject | |
| Antworten, Allen antworten, Weiterleiten | Reply, Reply all, Forward | |
| AW:, WG: | RE:, FW: | |
| zitieren | quote | bei Microsoft setzt der Anbieter das Zitat samt Kopfzeilen, bei IMAP Daylane |
| Später senden | Send later | |
| Bedenkzeit | undo period | Zeit bis zum Senden |
| Senden und erledigen, Nur senden | Send and mark as done, Just send | |
| freie Zeiten einfügen | insert free times | als Satz in die Mail |
| Gelesen, Ungelesen (Knopf) | Read, Unread | lang: „Mark as read“ |
| gelesen, ungelesen | read, unread | |
| kennzeichnen, Kennzeichnung | flag | wie in Outlook |
| archivieren, verschieben, löschen | archive, move, delete | |
| endgültig löschen | delete permanently | |
| anhängen, einfügen (Bild) | attach, insert | |
| drucken, als PDF sichern | print, save as PDF | |
| Download-Ordner | Downloads folder | |
| Abwesenheitsnotiz | automatic reply | wie in Outlook; der Abschnitt „Abwesenheit“ heißt „Automatic replies“ |
| Signatur | signature | |
| Vorgabe (Signatur) | default | je Konto, für neue Mails und für Antworten; „Keine“ heißt „None“ |
| Signaturen verwalten | manage signatures | Eintrag im Menü „Signatur“ beim Schreiben |
| Bezugsmail | original message | worauf man antwortet oder was man weiterleitet |
| zurückholen (aus dem Postausgang) | bring back | |
| schon unterwegs | already on its way | |
| Kategorie | category | |
| Label | label | nur bei Gmail; Namen werden nie übersetzt |
| Unterlabel | sublabel | |

## Kalender

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Termin | event | |
| lokaler Kalender | local calendar | Kalender eines IMAP-Kontos, nur auf diesem Rechner |
| Besprechung (Teams) | meeting | nur mit Teams |
| ganztägig | all day | |
| mehrtägig | several days | |
| Serie | series | |
| Nur dieser Termin, Ganze Serie | Only this event, Whole series | Auswahl bei Serien |
| einzelner Termin einer Serie | occurrence | beim Zählen: „10 occurrences“ |
| Wiederholung | repeat | |
| Zeitraum | time range | |
| Zeitzone | time zone | |
| Abstand | interval | „every 2 weeks“ |
| Einladung | invitation | |
| Zusagen, Mit Vorbehalt, Absagen | Accept, Tentative, Decline | |
| zugesagt, abgesagt (eigene Antwort) | accepted, declined | |
| abgesagt (Termin) | cancelled | |
| ausstehend (Antwort) | no response, awaiting your response | |
| Teilnehmende | attendees | |
| Organisator | organiser | |
| Erinnerung | reminder | |
| Anzeigen als | show as | |
| beschäftigt, frei, mit Vorbehalt | busy, free, tentative | wie in Outlook |
| abwesend, an anderem Ort tätig | out of office, working elsewhere | wie in Outlook |
| vielleicht belegt | may be busy | wenn der Anbieter den Zustand nicht nennt |
| Zeiten der Teilnehmenden | attendees’ availability | |
| Beginn, Ende | start, end | |
| Ort | location | |
| verschieben, verlängern, kürzen | move, extend, shorten | |
| Tagesansicht, Wochenansicht, Monatsansicht | day view, week view, month view | |

## Kontakte

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Vorname, Zweiter Vorname, Nachname | first name, middle name, last name | |
| Anzeigename | display name | |
| Mobil, Geschäftlich, Privat, Weitere | Mobile, Work, Home, Other | Art einer Nummer oder Anschrift |
| Anschrift | address | |
| PLZ, Bundesland | postcode, state or county | |
| Firma, Abteilung, Position | company, department, job title | |
| Vorgesetzte/r, Assistenz | manager, assistant | |
| Mail schreiben | write message | |
| Kontaktordner | contact folder | |

## Regeln

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Regel, Mail-Regeln | rule, mail rules | |
| Bedingung, Gruppe, Ausnahme | condition, group, exception | |
| Wenn, Außer, Wann, Dann (Editor) | If, Unless, When, Then | die vier Teile einer Regel |
| zutreffen | apply | von Bedingungen und Regeln |
| Aktion | action | |
| Wartezeit | delay | im Satz „wait 7 days“ |
| Absender, Empfänger, Mailtext (als Feld) | sender, recipient, message text | im Satz mit Artikel |
| Mensch, automatisch verschickt | a person, automated | Art des Absenders |
| in den Papierkorb | move to “Deleted Items” | Name des Ordners aus der Ordnerliste (`trashName`) |
| Kategorie vergeben | add a category | |
| Vorschau | preview | |
| Verlauf | history | |
| Durchgang | run | Regeln auf vorhandene Mails anwenden |
| Aufräumen | tidy up | |
| zurückgesetzt | reverted | was „Rückgängig“ bei Regeln bewirkt hat |
| Vorschlag | suggestion | |
| angehalten | paused | Daylane hält sie an, etwa ohne Zielordner; auch „Regeln ruhen“ |
| pausiert | turned off | von Hand ausgeschaltet |
| Zielordner | target folder | |
| sichern, Sicherung (Regeln) | back up, backup | „als Datei sichern“: “back up to a file” |
| laden (aus einer Datei) | load | |
| aus einer neueren Version | comes from a newer version | |
| Kategorie oder Text zu lang | can be up to 100 characters long | Obergrenzen immer mit „up to“ |

## Allgemein

| Deutsch | Englisch | Anmerkung |
| --- | --- | --- |
| Abgleich, abgleichen | sync | |
| Abrufen | Refresh | Knopf über der Mailliste |
| Mails abrufen (im Hintergrund) | check for mail | |
| Abgleichstand, Neuabgleich | sync state, full sync | nur in technischen Fehlern |
| gedrosselt | slowed down | vom Anbieter |
| wartende Änderung | pending change | |
| abgelehnt | rejected | Änderung, die der Anbieter nicht annimmt |
| Anbieter | provider | wo das Postfach liegt; „Microsoft“ und „Outlook“ nur, wo es ohne sie nicht stimmt (Anmeldung, Zustimmung, Teams) |
| Benachrichtigung, Meldung (des Systems) | notification | in der Oberfläche selbst „message“ |
| Auswahl | selection | |
| Vorgabe | default | |
| dieser Rechner | this computer | |
| beenden | quit | |
| Rückgängig, Wiederholen | Undo, Redo | |
| Speichern | Save | |
| Tag, Uhrzeit (Felder) | Date, Time | |
| heute um 18:00, am Montag um 08:00 | today at 18:00, on Monday at 08:00 | aus `planLabel` |
| Verwerfen | Discard | |
| Abbrechen | Cancel | |
| Schließen | Close | bei Meldungen „Dismiss“ |
| Zurück, Weiter | Back, Forward | im Kalender auch für den Zeitraum davor und danach |
| Bearbeiten, Löschen | Edit, Delete | |
| Weitere anzeigen | Show more | |
| Erneut versuchen, Noch einmal | Try again | |
| fehlgeschlagen, konnte nicht | could not … | „Could not save: …“; Verbote dagegen „can’t“ |
| gibt es nicht mehr | no longer exists | |
| fehlerhaft, beschädigt | contains an error, damaged | Einstellungen, Dateien |
| Verbindung | connection | „No connection to the provider“ |
| (Ohne Titel), (Ohne Namen) | (No title), (No name) | |
| (kein Betreff) | (no subject) | |

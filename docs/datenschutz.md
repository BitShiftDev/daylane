# Datenschutz

Stand: Version 0.5.0, Dezember 2026. Diese Seite beschreibt, welche
personenbezogenen Daten Daylane verarbeitet, wo sie liegen, an wen sie gehen
und wie sie gelöscht werden. Sie dient als Grundlage für das
Verzeichnis von Verarbeitungstätigkeiten (Art. 30 DSGVO) einer Organisation,
die Daylane einsetzt, und ersetzt keine rechtliche Prüfung.

## Rollen

Daylane ist Software, die der Benutzer auf seinem eigenen Rechner betreibt.
Die Entwickler von Daylane erhalten keine Daten und sind weder
Verantwortliche noch Auftragsverarbeiter. Verantwortlich ist, wer Daylane
einsetzt, beim Einsatz in einer Organisation also diese. Der Anbieter des
Postfachs verarbeitet die Daten wie bisher: Microsoft als Auftragsverarbeiter nach
dem bestehenden Vertrag für Microsoft 365, ein anderer Mailanbieter nach dem
Vertrag, den der Benutzer oder die Organisation mit ihm hat. Daylane ändert daran
nichts.

Daylane kennt zwei Arten von Konten: Microsoft-Konten mit Mail, Kalender und
Kontakten und Mailkonten bei anderen Anbietern über IMAP und SMTP, nur mit Mail und
auf Wunsch mit einem Kalender, der den Rechner nicht verlässt.
Wo es Unterschiede gibt, steht es dabei.

## Verarbeitete Daten

| Kategorie | Beispiele | Betroffene | Herkunft | Zweck |
| --- | --- | --- | --- | --- |
| Kontodaten (Microsoft) | Name, Mailadresse, Objekt-ID jedes angemeldeten Kontos; Client-ID, Tenant und Zeitpunkt seiner Anmeldung | Benutzer | Microsoft Graph `/me`, Daylane | Anzeige, Zuordnung der Daten zum Konto, Anmeldung erneuern |
| Kontodaten (IMAP) | Mailadresse, Name für den Absender (freiwillig), Server, Ports und Benutzernamen zum Lesen und Senden; ID aus einer Prüfsumme von Adresse und Server | Benutzer | Benutzer, eingebaute Liste oder Angaben des Anbieters | Anzeige, Zuordnung der Daten zum Konto, Verbindung zum Mailserver |
| Geteilte Postfächer | Adresse, das Konto dahinter, was Daylane darin von selbst tun darf | Benutzer, Organisation | Benutzer | Mails gemeinsam genutzter Postfächer lesen und in deren Namen senden |
| Mails | Absender, Empfänger, Betreff, Text, Zeitpunkte, Kennzeichen, Ordner; bei IMAP dazu Nummern auf dem Server und Prüfsummen der Verweise zwischen Mails | Benutzer und Korrespondenten | Microsoft Graph oder Mailserver | Lesen, Schreiben, Offline-Zugriff, Suche |
| Anhänge | Dateien und Bilder im Text ausgehender Mails bis zum Senden; empfangene Anhänge nur auf Abruf | Benutzer und Korrespondenten | Benutzer bzw. Anbieter | Senden; Speichern auf ausdrücklichen Wunsch |
| Termine | Titel, Zeit, Ort, Teilnehmende und ihre Antworten, Beschreibung, Besprechungslink | Benutzer und Teilnehmende | Microsoft Graph | Kalenderanzeige, Termine bearbeiten, Erinnerungen |
| Termine im lokalen Kalender (IMAP, nur wenn eingeschaltet) | Titel, Zeit, Ort, Beschreibung | Benutzer und im Termin Genannte | Benutzer | Kalenderanzeige, Erinnerungen; bleiben lokal, der Anbieter erfährt davon nichts |
| Zeiten der Teilnehmenden | Wann Eingeladene belegt, abwesend oder unter Vorbehalt verplant sind, ohne Titel und Ort | Teilnehmende | Microsoft Graph, soweit sie es freigeben | Freie Zeiten beim Einladen; werden nicht gespeichert |
| Kontakte | Namen, Mailadressen, Telefonnummern, Anschriften, Firma, Geburtstag, Notizen | Kontakte des Benutzers | Microsoft Graph | Anzeige, Bearbeiten, Adressvorschläge |
| Personenvorschläge (optional) | Namen und Adressen häufiger Kontakte aus `/me/people` | Kontakte des Benutzers | Microsoft Graph, nur mit Schalter `people` | Adressvorschläge; werden nicht gespeichert |
| Zugangsdaten (Microsoft) | Refresh-Token, Access-Token | Benutzer | Entra ID | Zugriff auf Graph |
| Zugangsdaten (IMAP) | Passwort oder App-Passwort des Postfachs | Benutzer | Benutzer | Anmeldung an den Mailservern zum Lesen und Senden |
| Sortierung von Absendern | Mailadressen, die der Benutzer selbst zu „Von Menschen“ oder „Automatisch“ sortiert hat (nur neue Oberfläche) | Korrespondenten | Benutzer | Mails gruppieren; bleibt lokal |
| Eingeplante Mails | Verweis auf die Mail und Uhrzeit (nur neue Oberfläche) | Benutzer | Benutzer | Mail auf der Zeitspur zeigen; die Uhrzeit bleibt lokal, beim Anbieter wird die Mail gekennzeichnet |
| Mail-Regeln | Namen, Mailadressen und Texte in Bedingungen, Zielordner, Kategorien, Labels, Mails, auf die eine Regel noch wartet | Benutzer und Korrespondenten | Benutzer | Neue Mails sortieren; bleiben lokal, beim Anbieter kommt nur das Ergebnis an (Ordner, gelesen, gekennzeichnet, Kategorien, Labels) |
| Vorschläge für Mail-Regeln | Absender von Hand weggeräumter Mails, Zielordner, Zeitpunkt, ob ungelesen; Absender mit abgelehntem Vorschlag | Korrespondenten | Daylane | Regeln vorschlagen; bleibt lokal, höchstens 90 Tage, Abschalten löscht es. Abgelehnte Absender bleiben bis zum Abmelden |
| Verlauf der Mail-Regeln | Welche Regel welche Mail wann verändert hat, Ordner davor und danach, vergebene Kategorien und Labels, zutreffende Bedingungen | Benutzer und Korrespondenten | Daylane | Nachvollziehen und zurücknehmen; bleibt lokal, höchstens 90 Tage und nur solange es die Mail gibt |
| Einstellungen | Design, eigene Farben, Abrufabstand, ausgeblendete Kalender, Signaturen mit ihren Namen, Vorgaben dafür je Konto, zuletzt gezeigtes Konto oder alle | Benutzer | Benutzer | Bedienung |

Fügt jemand ein geteiltes Postfach hinzu, gelten die Zeilen zu Mails, Anhängen
und Mail-Regeln auch dafür: Auf dem Rechner liegt dann eine Kopie von Mails, die
an mehrere gerichtet sind. Kalender und Kontakte des Postfachs lädt Daylane nicht.

Bei einem IMAP-Konto entfallen Termine beim Anbieter, Zeiten der Teilnehmenden, Kontakte,
Personenvorschläge, geteilte Postfächer und Kategorien.

Besondere Kategorien (Art. 9 DSGVO) können in Mails und Terminen enthalten
sein, werden von Daylane aber nicht gesondert ausgewertet.

## Empfänger

Für Microsoft-Konten:

- **Microsoft Entra ID** (`login.microsoftonline.com`): Anmeldung und
  Token-Erneuerung.
- **Microsoft Graph** (`graph.microsoft.com`): alle Postfach-, Kalender- und
  Kontaktdaten.

Für IMAP-Konten:

- **Mailserver des Anbieters**, wie sie im Fenster zum Hinzufügen stehen: über IMAP
  alle Postfachdaten, über SMTP ausgehende Mails, an beide Adresse oder Benutzername
  und das Passwort.
- **Domain der Mailadresse**, einmal beim Hinzufügen und nur, wenn Daylane den
  Anbieter nicht kennt: Es fragt über HTTPS unter `autoconfig.<Domain>` und
  `<Domain>/.well-known/autoconfig/` nach den Servern. Die erste Anfrage enthält die
  Mailadresse. Eine zentrale Datenbank fragt Daylane nicht.

Für alle Konten:

- **Empfänger ausgehender Mails:** Mails und Anhänge gehen über den Anbieter des
  Kontos an die Adressen, die der Benutzer einträgt.
- **Absender externer Bilder:** nur wenn der Benutzer bei einer Mail
  ausdrücklich „Bilder laden“ wählt. Der Absender erfährt dann die IP-Adresse
  und den Zeitpunkt.
- **Systembrowser:** Links, die der Benutzer anklickt.

Es gibt keine weiteren Empfänger: keinen Server der Entwickler, keine
Telemetrie, keine Absturzberichte, keine Analyse- oder Werbedienste, keine
Schriftarten oder Skripte aus dem Netz. Ob Daten in Drittländer gelangen, hängt
vom Anbieter des Kontos ab: bei Microsoft gilt der Microsoft-365-Vertrag, bei einem
IMAP-Konto der Vertrag mit dessen Anbieter.

## Speicherung

Alle Daten bleiben auf dem Rechner des Benutzers, im Profil des Benutzers:

| Daten | Ort | Schutz |
| --- | --- | --- |
| Lokale Kopie (Mails, Termine, Kontakte, Outbox, Suchindex, Sortierung von Absendern, eingeplante Mails, Mail-Regeln samt Verlauf und Vorschlägen) | `~/.local/share/io.github.BitShiftDev.daylane/daylane.sqlite` | Mit SQLCipher verschlüsselt (AES-256, Schlüssel im Schlüsselbund), auch WAL- und temporäre Dateien; Ordnerrechte `0700` |
| Refresh-Token, Passwörter der IMAP-Konten und Schlüssel der Datenbank | Schlüsselbund (Secret Service) | verschlüsselt durch den Schlüsselbund, entsperrt mit der Anmeldung am Rechner |
| Access-Token | nur im Arbeitsspeicher | endet mit dem Prozess |
| Gespeicherte Anhänge, als PDF gesicherte Mails und gesicherte Mail-Regeln | Download-Ordner | wie andere Dateien des Benutzers, nicht von Daylane verschlüsselt |
| PDF einer Mail, während es entsteht | `~/.local/share/io.github.BitShiftDev.daylane/pdf` | Ordnerrechte `0700`; unverschlüsselt, danach sofort gelöscht |
| Einstellungen | `~/.config/io.github.BitShiftDev.daylane/settings.json` | Benutzerrechte, nicht verschlüsselt; enthält die Signaturen mit ihren Namen und die IDs der Konten, für die sie Vorgabe sind, das zuletzt gezeigte Konto, ob alle zusammen zu sehen waren und welche der Abwesenheitsnotiz zugestimmt haben, aber keine Inhalte aus dem Postfach |

Umfang der lokalen Kopie: Ordner und Mail-Metadaten der abgeglichenen Ordner,
nach und nach die Texte aller Mails im Posteingang und in den Gesendeten
sowie jeder geöffneten Mail; Termine von drei Monaten zurück bis zwölf Monate
voraus; alle Kontakte. Die lokale Kopie folgt dem Anbieter: Was dort gelöscht
oder verschoben wird, verschwindet beim nächsten Abgleich auch lokal.
Aufbewahrungs- und Löschrichtlinien der Organisation in Microsoft 365 wirken
dadurch auch auf die Kopie.

Termine im lokalen Kalender eines IMAP-Kontos haben keine Kopie beim Anbieter. Es gibt
sie nur in dieser Datenbank, ohne zeitliche Grenze.

Bei einem IMAP-Konto legt Daylane Entwürfe und die Kopie gesendeter Mails auf dem
Mailserver ab. Die Kopie nennt auch die Blindkopien, die verschickte Mail nicht. Gmail
legt gesendete Mails selbst ab.

## Löschung

| Anlass | Was gelöscht wird |
| --- | --- |
| Abmelden eines Kontos | Nur seine Daten, die anderer Konten bleiben: Refresh-Token bzw. Passwort im Schlüsselbund, Access-Token im Speicher, alle Daten des Kontos in der Datenbank samt Outbox, Entwürfen, Anhängen, lokalem Kalender und Mail-Regeln samt Verlauf und Vorschlägen. Als Datei gesicherte Regeln bleiben im Download-Ordner |
| Entfernen eines geteilten Postfachs, auch durch Abmelden des Kontos dahinter | Alle lokalen Daten des Postfachs samt Outbox, Entwürfen, Anhängen und Mail-Regeln; bei Microsoft bleibt es, wie es ist |
| Entzogener Zugriff auf ein geteiltes Postfach | Nichts von selbst: Die lokale Kopie bleibt, bis jemand das Postfach entfernt |
| Löschung beim Anbieter | Entsprechende lokale Mail, Termin oder Kontakt beim nächsten Abgleich |
| Ausschalten des lokalen Kalenders | Nichts: Er ist nur ausgeblendet. Endgültig löschen ihn einzelnes Löschen der Termine oder Abmelden |
| Termine außerhalb des Zeitraums | Bei Microsoft-Konten: Werden beim Verschieben des Zeitraums (Monatswechsel) entfernt |
| Deinstallation | Paket entfernen und die Ordner aus [betrieb.md](betrieb.md#speicherorte) löschen |

Nicht automatisch gelöscht werden Anhänge und PDFs, die der Benutzer selbst in
den Download-Ordner gespeichert hat, sowie `config.json` und `settings.json`,
auch nicht die Signaturen und die Vorgaben eines abgemeldeten Kontos.
Auch eine frühere Datenbank, die sich nicht öffnen ließ (`daylane-alt-…`), bleibt
verschlüsselt liegen, bis der Benutzer sie löscht.

## Betroffenenrechte

Auskunft, Berichtigung und Löschung richten sich an den Verantwortlichen und
werden beim Anbieter des Postfachs umgesetzt, etwa in Microsoft 365; Daylane
übernimmt Änderungen beim nächsten Abgleich. Die lokale Kopie eines Kontos lässt
sich jederzeit durch Abmelden vollständig löschen.

## Technische und organisatorische Maßnahmen

| Maßnahme | Umsetzung |
| --- | --- |
| Zugriffskontrolle | Microsoft-Konten: Anmeldung über Entra ID mit MFA und bedingtem Zugriff der Organisation; nur delegierte Rechte auf die Postfächer der angemeldeten Konten und auf geteilte, die jemand hinzufügt und auf die das Konto Zugriff hat. IMAP-Konten: Passwort oder App-Passwort, geprüft vom Mailserver |
| Weitergabekontrolle | Nur verschlüsselte Verbindungen mit gültigem Zertifikat: HTTPS zu Microsoft, TLS zu den Mailservern; keine Empfänger außer den oben genannten |
| Datensparsamkeit | Texte nur für neueste und geöffnete Mails, fester Zeitraum für Termine, Personenvorschläge nur mit Schalter und ohne Speicherung, keine Telemetrie |
| Schutz vor Tracking | Externe Bilder blockiert, `no-referrer` |
| Vertraulichkeit lokal | Verschlüsselte Datenbank (SQLCipher), Schlüssel, Tokens und Passwörter im Schlüsselbund, Ordnerrechte `0700` |
| Trennung | Jeder Datensatz, jede Änderung, jedes Token und jedes Passwort gehört zu genau einem Konto. „Alle Konten“ zeigt sie nur nebeneinander, mit dem Konto an jeder Zeile; an die Anbieter geht dabei nichts von einem Konto ins andere |
| Löschbarkeit | Abmelden löscht alle Daten dieses Kontos |
| Datenschutz durch Technik (Art. 25) | Datenschutzfreundliche Vorgaben: externe Bilder aus, Personenvorschläge aus, in geteilten Postfächern keine Meldungen, keine Regeln und kein „gelesen“ beim Öffnen; unter „Alle Konten“ erst nach dem Einschalten |

## Hinweise für den Einsatz in Organisationen

- Festplattenverschlüsselung auf den Rechnern empfehlen, weil gespeicherte
  Anhänge und gesicherte Mail-Regeln im Download-Ordner unverschlüsselt liegen.
- App-Registrierung auf die eigene Organisation beschränken und
  Administratorzustimmung erteilen (siehe
  [betrieb.md](betrieb.md#entra-app-registrierung)).
- Daylane im Verzeichnis von Verarbeitungstätigkeiten als weiteren Client für
  die bestehende Verarbeitung „E-Mail und Kalender (Microsoft 365)“ aufführen.
- Mailkonten über IMAP lassen sich in jeder Installation hinzufügen, auch private
  neben dem Geschäftskonto. `tenant` in `config.json` beschränkt nur Microsoft-Konten.
  Wer das nicht möchte, regelt es organisatorisch oder sperrt die Ports der
  Mailserver (siehe [betrieb.md](betrieb.md#systemvoraussetzungen)).
- Geteilte Postfächer: Wird jemandem der Zugriff entzogen, bleibt die Kopie auf
  dem Rechner, bis das Postfach dort entfernt ist. Das gehört zum Austritt und zum
  Wechsel der Abteilung.
- Benachrichtigungen mit Vorschau auf gemeinsam genutzten Bildschirmen in den
  Einstellungen abschalten.

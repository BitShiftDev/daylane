# Roadmap

Wohin sich Daylane entwickelt, in der geplanten Reihenfolge. Termine stehen hier
bewusst keine, und die Reihenfolge kann sich ändern. Was schon fertig ist, steht
im [CHANGELOG](CHANGELOG.md).

Postfächer anderer Anbieter über IMAP sind mit Version 0.5.0 dazugekommen, zunächst
nur mit Mail und einem Kalender, der auf dem Rechner bleibt.

## Geplant

- **Gmail und Google Kalender:** Anmeldung bei Google, mit Labels, Kalender und
  Kontakten. Für den Zugriff auf Gmail verlangt Google vorher eine Prüfung der App.
- **Kontotypen für Unternehmen:** Die IT legt fest, mit welchen Konten man sich auf einem
  Rechner in Daylane anmelden kann.
  - **Auswählen:** Microsoft-Konten von Arbeit oder Schule, private Microsoft-Konten,
    Google und Mailkonten über IMAP, jeweils erlaubt oder nicht.
  - **Eingrenzen:** auf Wunsch nur die eigene Organisation bei Microsoft, eigene Domains
    bei Google oder bestimmte Mailserver.
  - **Verteilen:** über eine Datei, die nur Administratoren ändern können. Einen eigenen
    Server braucht es dafür nicht.
  - Ist ein angemeldetes Konto nicht mehr erlaubt, gleicht Daylane es nicht weiter ab. Seine
    Daten bleiben auf dem Rechner, bis man es abmeldet.
- **CalDAV und CardDAV:** Kalender und Kontakte von Anbietern außerhalb von
  Microsoft und Google.
- **Alias-Adressen:** vorhandene Aliasse eines Kontos als weitere Absender nutzen, ohne
  eigenes Postfach für jede Adresse.
  - **Eintragen:** beliebig viele Adressen je Konto in den Einstellungen, jede mit eigenem
    Namen und eigener Signatur, dazu eine als Standard.
  - **Senden:** beim Schreiben die Adresse unter „Von“ wählen. Der Mailanbieter muss das
    Senden unter dem Alias erlauben.
  - **Antworten:** Daylane nimmt nach Möglichkeit die Adresse, an die die Mail ging.
  - Angelegt, weitergeleitet und abgeschaltet werden Aliasse beim Mailanbieter, nicht in
    Daylane.

## Nicht geplant

- Exchange-Server im eigenen Haus (On-Premises)
- Import von PST-Dateien
- Outlook-Add-ins

## Mitreden

Fehlt dir etwas, oder ist dir ein Punkt besonders wichtig? Schreib es in ein
[Issue](https://github.com/BitShiftDev/daylane/issues). Wie du selbst mitarbeiten
kannst, steht in [CONTRIBUTING.md](CONTRIBUTING.md).

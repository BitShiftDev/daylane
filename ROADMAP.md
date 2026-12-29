# Roadmap

Wohin sich Daylane entwickelt, in der geplanten Reihenfolge. Termine stehen hier
bewusst keine, und die Reihenfolge kann sich ändern. Was schon fertig ist, steht
im [CHANGELOG](CHANGELOG.md).

Postfächer anderer Anbieter über IMAP sind mit Version 0.5.0 dazugekommen, zunächst
nur mit Mail.

## Geplant

- **Gmail und Google Kalender:** Anmeldung bei Google, mit Labels, Kalender und
  Kontakten. Für den Zugriff auf Gmail verlangt Google vorher eine Prüfung der App.
- **CalDAV und CardDAV:** Kalender und Kontakte von Anbietern außerhalb von
  Microsoft und Google.
- **Alias-Adressen:** beliebig viele zusätzliche Mailadressen zu einem bestehenden Konto,
  ohne eigenes Postfach für jede Adresse. Die Hauptadresse bleibt privat, und Privates,
  Geschäftliches und einzelne Dienste lassen sich trennen.
  - **Anlegen:** jederzeit eine neue Adresse, etwa für Registrierungen, Einkäufe,
    Newsletter oder einen Geschäftsbereich.
  - **Empfangen:** Mails an einen Alias landen automatisch im Hauptpostfach. Daylane zeigt,
    an welche Adresse sie gingen und damit, welcher Dienst oder Kontakt sie benutzt.
  - **Senden:** beim Schreiben und Antworten einen Alias als Absender wählen. Der Empfänger
    sieht dann den Alias statt der Hauptadresse, soweit der Anbieter das zulässt.
  - **Verwalten:** alle Aliase in einer Übersicht anlegen, bearbeiten, aktivieren,
    deaktivieren und löschen. Kommt über einen Alias Spam, schaltet man nur diesen ab.
  - **Noch offen:** Daylane hat keinen eigenen Server. Anlegen, Weiterleiten und Abschalten
    muss deshalb der Mailanbieter oder ein Alias-Dienst übernehmen. Welche Daylane
    anbindet, ist noch nicht entschieden.

## Nicht geplant

- Exchange-Server im eigenen Haus (On-Premises)
- Import von PST-Dateien
- Outlook-Add-ins

## Mitreden

Fehlt dir etwas, oder ist dir ein Punkt besonders wichtig? Schreib es in ein
[Issue](https://github.com/BitShiftDev/daylane/issues). Wie du selbst mitarbeiten
kannst, steht in [CONTRIBUTING.md](CONTRIBUTING.md).

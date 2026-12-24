# Roadmap

Wohin sich Daylane entwickelt, in der geplanten Reihenfolge. Termine stehen hier
bewusst keine, und die Reihenfolge kann sich ändern. Was schon fertig ist, steht
im [CHANGELOG](CHANGELOG.md).

## In Arbeit: Englische Oberfläche

Daylane bekommt Englisch als zweite Sprache, Bereich für Bereich. Bis alles
übersetzt ist, bleibt die Sprachwahl ausgeblendet.

- [x] Anmeldung und technische Grundlage
- [x] Navigation, Konten, Einstellungen und Suche
- [x] Mail und Abwesenheitsnotiz
- [ ] Kalender, Kontakte und Zeitspur
- [ ] Mail-Regeln
- [ ] Fehlermeldungen und Benachrichtigungen
- [ ] Sprachwahl in den Einstellungen, README auf Englisch

## Danach: Postfächer über IMAP

Bisher spricht Daylane nur mit Microsoft 365. Als zweiter Weg kommen IMAP und SMTP
dazu, damit auch Postfächer anderer Anbieter in Zeitspur, Suche und „Alle Konten“
stehen.

- [ ] Kern für weitere Anbieter vorbereiten
- [ ] Konto einrichten, Mails lesen, verschieben und kennzeichnen
- [ ] Schreiben, Antworten und Senden

IMAP-Konten bringen zunächst nur Mail mit, keinen Kalender und keine Kontakte.

## Später

- **Gmail und Google Kalender:** Anmeldung bei Google, mit Labels, Kalender und
  Kontakten. Für den Zugriff auf Gmail verlangt Google vorher eine Prüfung der App.
- **CalDAV und CardDAV:** Kalender und Kontakte von Anbietern außerhalb von
  Microsoft und Google.

## Nicht geplant

- Exchange-Server im eigenen Haus (On-Premises)
- Import von PST-Dateien
- Outlook-Add-ins

## Mitreden

Fehlt dir etwas, oder ist dir ein Punkt besonders wichtig? Schreib es in ein
[Issue](https://github.com/BitShiftDev/daylane/issues). Wie du selbst mitarbeiten
kannst, steht in [CONTRIBUTING.md](CONTRIBUTING.md).

# Änderungen

Format nach [Keep a Changelog](https://keepachangelog.com/de/1.1.0/),
Versionen nach [Semantic Versioning](https://semver.org/lang/de/).

## [Unveröffentlicht]

Beim ersten Start erweitert Daylane die lokale Datenbank. Danach lässt sie sich
mit 0.5.0 nicht mehr öffnen. Die Anmeldung und alle Daten bleiben.

### Hinzugefügt

- Lokaler Kalender für Mailkonten über IMAP: Unter Einstellungen → Konten einschalten,
  dann gibt es den Bereich Kalender auch dort, mit Serien, Erinnerungen und Suche. Die
  Termine liegen nur auf diesem Rechner; einladen lässt sich daraus niemand. Ausschalten
  blendet den Kalender nur aus, Abmelden löscht ihn, und Daylane warnt davor
- Mehrere Signaturen: Unter Einstellungen → Mail beliebig viele anlegen, jede mit einem
  Namen. Für jedes Konto gibt es eine Vorgabe für neue Mails und eine für Antworten und
  Weiterleitungen, und beim Schreiben wechselt das Menü „Signatur“ sie für diese eine Mail.
  Eigener Text bleibt dabei immer stehen, auch eine von Hand geänderte Signatur. Vorhandene
  Signaturen bleiben und stehen unter denselben Mails wie bisher

### Geändert

- Die Titelleiste des Fensters hat Farbe und Schrift der App, in hell, dunkel und mit
  eigenen Farben, statt der grauen des Desktops
- Die Anmeldeseite zeigt Tagesspur und Dayli auch, wenn die klassische Oberfläche gewählt ist
- Im dunklen Design erscheinen alle Mails dunkel, auch solche mit eigenen Farben, die
  bisher auf Weiß standen. Daylane passt ihre Farben an und achtet auf lesbare Schrift;
  Bilder und kräftige Farben bleiben. Der Knopf oben rechts im Mailtext steht jetzt an
  jeder Mail und zeigt das Original. Antworten, Weiterleiten und Drucken ändern sich nicht

### Behoben

- Standardordner wie „Entwürfe“ und „Gelöschte Elemente“ heißen in der Sprache der
  Oberfläche, auch wenn das Postfach sie anders nennt, etwa „Drafts“ und „Trash“. Auf dem
  Server bleiben die Namen, wie sie sind
- Anmeldeseite: In großen Fenstern klafft keine Lücke mehr zwischen der Anmeldung bei
  Microsoft und „Kein Microsoft-Konto?“, und die Karte „Kontakte“ ist unten nicht mehr
  abgeschnitten
- „Erledigt“ nimmt einer eingeplanten Mail ihren Platz im Tag und die Kennzeichnung auch
  dann, wenn sie anderswo schon archiviert wurde
- Mails, die einen eigenen dunklen Stil mitbringen, sind auf einem dunkel eingestellten
  System lesbar. Bisher konnte dort weiße Schrift auf weißem Grund stehen
- Drucken und PDF: Newsletter stehen in ihrer breiten Fassung auf dem Blatt, mit Spalten
  nebeneinander, statt in der für das Handy
- Wechselt man beim Schreiben unter „Von“ das Konto, steht gleich dessen Signatur im Text.
  Bisher blieb die alte zu sehen und konnte so auch hinausgehen. Eigener Text und
  Schreibmarke bleiben, wo sie sind, und Strg+Z holt die alte Signatur zurück. Das gilt auch,
  wenn sich die Signatur oder die Vorgabe in den Einstellungen geändert hat, während die Mail
  offen war
- „Senden“ direkt nach einem Wechsel unter „Von“ wartet, bis das neue Konto übernommen
  ist. Bisher konnte die Mail noch vom alten hinausgehen
- Liegt in einer Unterhaltung ein angefangener Entwurf, gehen „Antworten“, „Allen antworten“
  und „Weiterleiten“ an die neueste Mail darüber. Bisher galten sie dem Entwurf und
  zitierten den eigenen angefangenen Text

## [0.5.0] – 2026-12-26

Daylane zeigt jetzt auch Postfächer anderer Anbieter: Über IMAP und SMTP kommen GMX,
WEB.DE, Gmail, iCloud, der eigene Webhoster und andere neben die Microsoft-Konten.

Beim ersten Start erweitert Daylane die lokale Datenbank. Danach lässt sie sich
mit 0.4.0 nicht mehr öffnen. Die Anmeldung und alle Daten bleiben.

### Hinzugefügt

- Mailkonten über IMAP: „Anderes Mailkonto“ auf der Anmeldeseite oder unter
  Einstellungen → Konten. Sie stehen in Zeitspur, klassischer Oberfläche, Suche und „Alle
  Konten“ und gehen auch als einziges Konto, ohne Microsoft und ohne Client-ID
- Bei verbreiteten Anbietern kennt Daylane die Server, sonst fragt es unter der Domain
  der Adresse danach, oder man trägt sie von Hand ein. Verlangt ein Anbieter vorher ein
  App-Passwort oder eine Einstellung, sagt das Fenster es und verlinkt die Anleitung
- In diesen Postfächern gibt es Unterhaltungen, Anhänge, Verschieben, Archivieren,
  Löschen, Ordner, Regeln, Einplanen und die Suche auf dem Server, dazu Schreiben,
  Antworten, Weiterleiten und Entwürfe, die auch auf dem Handy weitergehen. Kalender,
  Kontakte, Kategorien und Abwesenheitsnotiz fehlen dort und sind ausgeblendet
- Bricht die Verbindung beim Senden ab und ist unklar, ob die Mail hinausging, fragt der
  Postausgang nach, statt sie von selbst noch einmal zu senden
- Das Passwort steht nur im Schlüsselbund und geht nur verschlüsselt an die Server des
  Anbieters. Ohne TLS oder mit ungültigem Zertifikat verbindet sich Daylane nicht

### Geändert

- Hinweise und Fehlermeldungen sprechen vom „Anbieter“ statt von Microsoft oder Outlook,
  wo es nicht um die Anmeldung, die Zustimmung oder Teams geht. Bestehende Konten laufen
  ohne neue Anmeldung weiter
- In großen Postfächern erscheinen die Mailliste und geöffnete Unterhaltungen schneller

### Behoben

- Wer während einer Suche eine Mail verschiebt, löscht oder als gelesen markiert, sieht sie
  danach nicht mehr im alten Stand
- Ein ohne Internet verworfener Entwurf verschwindet auch beim Anbieter, sobald die
  Verbindung wieder da ist

## [0.4.0] – 2026-12-25

Daylane gibt es jetzt auch auf Englisch, und mit Dayli zieht ein Maskottchen ein.
Wer Daylane schon nutzt, bleibt bei Deutsch, bis er eine andere Sprache wählt.

Die lokale Datenbank bleibt, wie sie ist; Anmeldung und Daten bleiben erhalten.

### Hinzugefügt

- Englische Oberfläche: Unter Einstellungen → Allgemein stehen „Wie das System“,
  „Deutsch“ und „English“ zur Wahl. Sie gilt für alle Konten, auch für
  Fehlermeldungen und Benachrichtigungen, und wirkt ohne Neustart. Neue
  Installationen folgen der Sprache des Systems; ist sie nicht dabei, gilt Englisch
- Die Sprache lässt sich schon auf der Anmeldeseite wählen, oben rechts. Danach geht
  es dort weiter; Eingaben zur eigenen App-Registrierung und der Hinweis auf eine
  gescheiterte Anmeldung bleiben stehen
- Auf Englisch richten sich Datum und Uhrzeit nach der Region des Systems, wenn es
  selbst auf Englisch steht, sonst gilt die britische Form mit 24 Stunden.
  Antworten und Weiterleitungen beginnen dort mit „RE:“ und „FW:“
- Das README gibt es auf Englisch und Deutsch
- Dayli, das Maskottchen, steht jetzt in leeren Bereichen von Mail und Kontakten: bei
  einer Suche ohne Treffer, in leeren Ordnern, beim ersten Abruf und wenn sich Mails nicht
  lesen lassen. In der Zeitspur feiert sie groß, wenn alles erledigt ist oder seinen Platz
  hat, und winkt in der Einführung. Auf der Anmeldeseite winkt sie von der Tagesspur und
  wartet statt des Kreisels mit auf Microsoft. Ihre Bewegung endet nach ein paar Sekunden,
  außer beim Warten
- Wer Dayli nicht sehen möchte, schaltet sie unter Einstellungen → Allgemein mit „Dayli
  anzeigen“ aus. Dann stehen in leeren Bereichen Symbole und beim Warten auf Microsoft
  der Kreisel

### Geändert

- Felder für Datum und Uhrzeit zeigen die Schreibweise der gewählten Sprache statt
  der des Systems
- Ist die Datei mit den Einstellungen beschädigt, behält Daylane die Sprache daraus,
  soweit sie sich noch lesen lässt. Stammt sie erkennbar aus einer früheren Version,
  bleibt es bei Deutsch; lässt sich gar nichts erkennen, gilt die Sprache des Systems

### Behoben

- Solange der erste Abruf läuft, steht in der Mailliste „Mails werden abgerufen …“ statt
  „Keine Mails im Posteingang“. Ebenso heißt es „Noch keine Treffer“, bis auch die Suche
  beim Anbieter fertig ist
- „Alles erledigt“ springt bei jedem weiteren Abruf nicht mehr kurz auf „Mails werden
  abgerufen …“ um. Beides, „Alles erledigt“ und „Alles hat seinen Platz“, erscheint
  erst, wenn der erste Abruf für alle gezeigten Konten fertig ist
- Ein Klick auf eine Benachrichtigung öffnet jetzt zuverlässig die Mail oder den
  Termin. Bisher ging er manchmal verloren, wenn der Desktop die Meldung im selben
  Moment schloss
- Die Beschreibung verschachtelter Mail-Regeln setzt jetzt immer Klammern, wo „und“
  und „oder“ zusammentreffen. Enthielt eine Gruppe nur eine weitere Gruppe, fehlten
  sie, und der Satz las sich anders, als die Regel wirkt
- In der Tagesansicht der Zeitspur sind Terminformular und Details auch im
  kleinsten Fenster ganz lesbar. Bisher blieb ihnen dort nur ein schmaler Streifen
  neben Monatsübersicht und Kalenderliste
- Die Seite zur Einrichtung ohne Client-ID ragt im kleinsten Fenster nicht mehr
  rechts hinaus, und das Formular mit offenem „Später senden“ rollt, statt den Text
  zu überdecken
- Der Hinweis auf eine beiseitegelegte Datenbank ist auf der Anmeldeseite im
  kleinsten Fenster oben nicht mehr abgeschnitten
- Ein Apostroph in senkrecht stehenden Titeln der Zeitspur reißt keine Lücke mehr

## [0.3.1] – 2026-12-24

Eigene Farben, ein Farbmuster für beide Oberflächen und Auswahlfelder, die auch
im installierten Paket zum Rest von Daylane passen.

Die lokale Datenbank bleibt, wie sie ist; Anmeldung und Daten bleiben erhalten.

### Hinzugefügt

- Eigene Farben: In den Einstellungen unter „Farben“ bekommt jede Farbrolle ein
  Feld mit Farbwähler und Hex-Eingabe, getrennt für hell und dunkel. Sie gelten in
  der Zeitspur und in der klassischen Oberfläche, lassen sich einzeln oder zusammen
  zurücksetzen, und Daylane warnt vor schlecht lesbarer Schrift

### Geändert

- Abgelehnte und wartende Änderungen sehen bei Mail, Kalender und Kontakten
  jetzt gleich aus. Scheitert „Erneut versuchen“ oder „Verwerfen“, steht der
  Grund direkt darunter, auch im Kalender
- Die klassische Oberfläche nutzt dieselben Farben wie die Zeitspur, also
  Violett statt Blau, auch auf der Anmeldeseite. Dunkel angezeigte Mails haben
  jetzt denselben Hintergrund wie der Rest des Fensters
- Mails ohne eigene Farben nutzen auch im hellen Design Hintergrund, Schrift und
  Linkfarbe der App

### Behoben

- Aufgeklappte Auswahlfelder sehen jetzt aus wie der Rest von Daylane, auch
  dunkel und mit eigenen Farben. Bisher zeichnete das System die Liste: im
  dunklen Design weiß, wenn der Desktop hell war
- Platzhalter in Eingabefeldern, das Namensfeld für neue Ordner und das Kürzel
  auf der Marke eines Kontos sind besser zu lesen

## [0.3.0] – 2026-12-23

Mehrere Konten und geteilte Postfächer, einzeln oder zusammen in einem
Posteingang, Teams-Besprechungen, Abwesenheitsnotiz und ein Senden, das sich
zurücknehmen lässt.

Beim ersten Start erweitert Daylane die lokale Datenbank. Danach lässt sie sich
mit 0.2.0 nicht mehr öffnen. Die Anmeldung und alle Daten bleiben.

### Hinzugefügt

- Mehrere Konten: In den Einstellungen unter „Konten“ kommen weitere dazu, privat
  oder aus beliebig vielen Organisationen, und jedes lässt sich einzeln
  abmelden. Oben im Fenster schaltet man um; Mail, Kalender, Kontakte und Regeln
  zeigen das gewählte Konto. Abgerufen, gesendet und erinnert wird für alle, und
  Benachrichtigungen nennen das Konto. Was schon da ist, bleibt beim ersten
- „Alle Konten“ im Umschalter: ein gemeinsamer Posteingang, alle Kalender in
  einer Zeitspur, Suche und Personen über alles, mit einer Marke je Konto. Freie
  Lücken und Teilnehmerzeiten rechnen immer die Termine aller eigenen Konten ein.
  Geteilte Postfächer kommen dazu, wenn man es bei ihnen einschaltet
- Neue Mails: Mit mehreren Konten steht der Absender dabei und lässt sich
  wechseln. Antworten kommen immer von dem Konto, in dem die Mail liegt
- Geteilte Postfächer: In den Einstellungen unter „Konten“ über die Adresse
  hinzufügen, danach stehen sie im selben Umschalter. Lesen, ablegen, antworten
  und senden geht im Namen des Postfachs, Kalender und Kontakte bleiben die des
  Kontos. Von selbst ändert und meldet Daylane dort nichts, bis man es
  einschaltet. Beim ersten Mal fragt Microsoft nach zwei weiteren Berechtigungen
  (`Mail.ReadWrite.Shared`, `Mail.Send.Shared`)
- Verlangt eine Organisation die Freigabe durch einen Administrator, erklärt
  Daylane das und nennt den Link für die IT. Schreibt sie eine eigene
  App-Registrierung vor, trägt man deren Client-ID beim Anmelden ein
- Signatur unter neuen Mails und Antworten, für jedes Konto eine eigene, in den
  Einstellungen unter „Mail“
- „Rückgängig“ nach dem Senden: Eine Mail wartet zehn Sekunden (einstellbar),
  bevor sie hinausgeht
- „Später senden“ zu einem festen Zeitpunkt, solange Daylane dann läuft; sonst
  geht die Mail beim nächsten Start hinaus
- Bilder und Bildschirmfotos direkt in den Mailtext einfügen
- Abwesenheitsnotiz lesen, einschalten und ausschalten, ohne Outlook zu öffnen: in
  den Einstellungen unter „Abwesenheit“ oder über das Suchfeld, auf Wunsch mit
  Zeitraum und eigenem Text für Absender von außerhalb. Solange sie an ist, steht
  das über den Mails. Beim ersten Mal fragt Microsoft nach einer weiteren
  Berechtigung (`MailboxSettings.ReadWrite`); die Anmeldung bleibt, wie sie ist
- „Rückgängig“ nach dem Verwerfen einer geschriebenen Mail, samt Anhängen
- Adressvorschläge bei den Teilnehmenden eines Termins, wie beim Schreiben von
  Mails
- Mailordner anlegen, umbenennen und löschen, über „…“ an jedem Ordner. Gelöschte
  Ordner kommen in „Gelöschte Elemente“ und lassen sich zurückholen. Vorher steht
  da, welche Mail-Regeln dorthin verschieben; sie halten an, statt neue Mails in
  den gelöschten Ordner zu legen
- Mails drucken (Strg+P) oder als PDF im Download-Ordner sichern, etwa für
  Rechnungen und Belege
- Ordner mit mehr als 2000 Mails laden ältere beim Scrollen nach
- Termine als Teams-Besprechung anlegen oder nachträglich dazu machen
- Zeiten der Teilnehmenden: Beim Einladen steht im Terminformular, wer dann Zeit
  hat, mit dem Tag als Balken und Vorschlägen, wann es allen passt. Dafür ist
  keine weitere Berechtigung nötig; mit privaten Microsoft-Konten geht es nicht
- Feinere Serien: Abstand (etwa alle zwei Wochen), mehrere Wochentage und ein
  Ende nach einer festen Anzahl von Terminen

### Geändert

- Eigenes Logo als App-Symbol und auf der Anmeldeseite
- Passt der Schlüssel nicht mehr zur lokalen Datenbank, legt Daylane die alte
  Datei beiseite, statt sie zu löschen, und sagt auf der Anmeldeseite, wo sie
  liegt
- Klassischer Kalender: Ganztägige und kurze Termine und alle in der
  Monatsansicht sind 24 statt 20 Pixel hoch, zu lange Titel in Zeilen enden
  mit „…“
- Einstellungen in Gruppen statt einer langen Liste: Die Leiste öffnet je einen
  Abschnitt, darin steht Zusammengehöriges unter einer eigenen Überschrift
- Meldet sich beim erneuten Anmelden ein anderes Konto an, ersetzt es das alte
  nicht mehr: Daylane ändert nichts und fragt nach
- Bringt eine neue Version eine andere eingebaute Client-ID mit, bleibt man
  angemeldet

### Behoben

- Ein Klick in die leere Fläche unter dem Mailtext setzt die Schreibmarke auch
  in der Zeitspur
- In den Einstellungen ließ sich über das Ende hinaus in eine leere Fläche
  rollen
- Mail-Regeln mit Tastatur und Screenreader: Der Fokus geht nicht mehr verloren,
  nach dem Speichern springt er zur ersten Lücke, Vorschläge und Ergebnisse
  werden angesagt, Knöpfe haben eindeutige Namen, und die Pfeile für die
  Reihenfolge sind groß genug
- Klassische Oberfläche im schmalen Fenster: Nach dem Archivieren, Löschen oder
  Verschieben einer offenen Mail bleibt der Fokus im Lesebereich
- Klassische Oberfläche: Der Pfeil zum Zuklappen von Ordnern ist leichter zu
  treffen
- Zeitspur: Der sichtbare Text von Terminen auf der Spur stimmt mit dem Namen für
  Screenreader und Sprachsteuerung überein, auch bei Terminen über Mitternacht
  und bei den Tagen der Woche
- Zeitspur: Die Jetzt-Linie läuft nicht mehr durch Titel, die neben einem kurzen
  Termin stehen
- Eine zweite Aktion an einer Mail geht nicht mehr verloren, während die erste
  gerade zum Anbieter geht
- „Verwerfen“ bei einer nicht ausgeführten Änderung an Mail oder Kontakt lässt
  ohne Verbindung keinen falschen Stand mehr zurück: Die Änderung bleibt stehen,
  bis der Stand beim Anbieter gelesen ist
- Termin- und Kontaktformular fragen nach, bevor Eingaben verloren gehen; ein
  Wechsel des Bereichs behält sie
- Lässt sich ein Entwurf nicht speichern, bleibt die Mail offen und sagt es,
  statt mit dem Text zu verschwinden
- Bilder, die an einer Mail hängen und in ihrem Text stehen, etwa Logos,
  erscheinen im Text; andere als eingebettet markierte Dateien stehen bei den
  Anhängen
- Große Anhänge brechen beim Speichern nicht mehr nach 60 Sekunden ab
- Anhänge mit sehr langem Namen lassen sich speichern und behalten ihre Endung
- Mails mit sehr vielen Anhängen zeigen alle
- Abmelden wartet nicht mehr auf einen laufenden Abgleich
- Eine geänderte Beschreibung lässt die Einwahl einer Online-Besprechung stehen
- Terminformular in niedrigen Fenstern: Das Textfeld verdeckt „Speichern“ nicht
  mehr

## [0.2.0] – 2026-12-22

Neue Oberfläche „Zeitspur“ als Vorgabe, eine aufgefrischte klassische
Oberfläche und Mail-Regeln.

Beim ersten Start erweitert Daylane die lokale Datenbank. Danach lässt sie sich
mit 0.1.0 nicht mehr öffnen.

### Hinzugefügt

- Neue Oberfläche „Zeitspur“, ab jetzt die Vorgabe: Kopfzeile mit Datum
  und Bereichen, neue Farben und Schrift
- Zeitspur im Kalender der neuen Oberfläche: Der Tag liegt waagerecht über die
  ganze Breite, die Woche stapelt sieben Spuren; mit Jetzt-Linie, ganztägigen
  und gleichzeitigen Terminen, Anlegen durch Aufziehen
- „Angekommen“ in der neuen Oberfläche: unerledigte Mails, getrennt nach
  Menschen und automatischen Absendern, unter dem heutigen Tag; mit
  „Erledigt“, „Rückgängig“, Mehrfachauswahl und „Senden und erledigen“
- Mails einplanen in der neuen Oberfläche: Beim Lesen stehen freie Lücken aus
  dem Kalender bereit; ein Klick, eine Zifferntaste oder Ziehen auf die
  Zeitspur gibt der Mail einen Platz im Tag. „Freie Zeiten einfügen“ schreibt
  zwei Vorschläge in die Antwort
- Ein Suchfeld für alles in der neuen Oberfläche (Strg+K): Mails, Ordner,
  Personen und Befehle
- Ordneransicht in der neuen Oberfläche, mit „Rückgängig“ und Aktionen auf
  Suchtreffer aus mehreren Ordnern
- Personen in der neuen Oberfläche: Ein Klick auf einen Namen zeigt, was offen
  ist, was kommt und was war, daneben den Kontakt zum Bearbeiten
- Monat in der neuen Oberfläche: jeder Tag mit einer kleinen Zeitspur
- Kurze Einführung beim ersten Öffnen der Zeitspur
- Die klassische Oberfläche bleibt und lässt sich unter Einstellungen →
  Allgemein wählen
- Klassische Oberfläche aufgefrischt: Schrift wie in der Zeitspur, ruhigere
  Farben, weniger Linien. Spaltenbreiten lassen sich ziehen, die Seitenleiste
  mit Strg+B ausblenden; in schmalen Fenstern wechseln sich Liste und Mail ab,
  sodass nichts mehr abgeschnitten ist
- Mail in der klassischen Oberfläche: eine einzige Aktionsleiste mit Seltenem
  unter „Mehr“, Liste nach Heute, Gestern und Älter mit Initialen und
  Schnellaktionen, „Rückgängig“ (Z) nach jeder Aktion außer dem endgültigen
  Löschen, Mails lassen sich in Ordner ziehen
- Kalender in der klassischen Oberfläche: Der Titel steht vor der Uhrzeit, auch
  kurze Termine bleiben lesbar. Eigene Termine lassen sich mit der Maus
  verschieben und verlängern, mit „Rückgängig“ (Z); sind andere eingeladen oder
  gehört der Termin zu einer Serie, fragt Daylane vorher nach
- Kontakte in der klassischen Oberfläche zeigen die nächsten gemeinsamen
  Termine und die letzten Mails; ein Klick öffnet sie
- Das Suchfeld für alles (Strg+K) auch in der klassischen Oberfläche, dazu eine
  Lupe in der Leiste. Personen ohne Kontakt führen dort zu ihren Mails
- Mail-Regeln unter Einstellungen → Regeln: Neue Mails im Posteingang werden
  verschoben, archiviert, in den Papierkorb gelegt, als gelesen markiert oder
  gekennzeichnet, nach Absender, Empfänger, Betreff, Anhang, Wichtigkeit und
  Art der Zustellung (An, Cc), mit Ausnahmen und fester Reihenfolge. Vor dem Speichern steht da,
  auf welche vorhandenen Mails eine Regel zutrifft
- Mail-Regeln nachvollziehen: In jeder sortierten Mail steht, welche Regel es
  war und warum, dazu ein Verlauf in den Einstellungen, beides mit „Rückgängig“
- Vorhandene Mails mit Regeln aufräumen, nach einer Vorschau, mit Fortschritt,
  „Abbrechen“ und „Rückgängig“ für den ganzen Durchgang
- Genauere Mail-Regeln: verschachtelte Gruppen, Suche im Mailtext, „in meinen
  Kontakten“ und „Mensch oder automatisch“, Kategorien vergeben und Regeln, die
  erst nach einigen Tagen greifen, etwa gelesene Newsletter nach 7 Tagen
  archivieren
- Regel aus einer Mail: „Regel aus dieser Mail“ öffnet den Editor mit
  ausgefülltem Absender und passendem Ordner; Domain, Betreff und Anhang kommen
  mit einem Klick dazu
- Vorschläge für Regeln, wenn man Mails eines Absenders mehrmals gleich
  wegräumt; sie entstehen nur auf dem Gerät und lassen sich abschalten
- Mail-Regeln als Datei sichern und laden, auch direkt vor dem Abmelden
- Kategorien stehen in den Maillisten und in der offenen Mail
- Tastenkürzel nach Outlook im Web (mit Strg-Varianten aus Outlook für
  Windows) für Mail, Kalender, Kontakte und den Wechsel der Bereiche;
  Übersicht mit `?` oder über das Tastatur-Symbol in der Leiste
- Mehrfachauswahl in der Mailliste mit Strg+Klick, Umschalt+Klick,
  Umschalt+Pfeil und Strg+A; Archivieren, Löschen, Verschieben, Gelesen und
  Kennzeichnen wirken auf alle gewählten Zeilen
- Pfeiltasten, Pos1 und Ende in der Mail- und Kontaktliste
- Mailtext im dunklen Design dunkel, wenn die Mail keine eigenen Farben
  setzt; ein Knopf zeigt ihn hell
- Leere Listen und Bereiche mit Symbol, Satz und Hinweis, je nach Ordner
  bzw. Suche
- In der Mailliste öffnet Enter die Zeile mit dem Fokus, die Leertaste nimmt
  sie zur Auswahl dazu oder heraus
- Pakete bringen AppStream-Metadaten mit (Beschreibung, Bilder, Links), damit
  GNOME Software und Discover Daylane anzeigen; die Desktop-Datei hat
  Stichwörter, einen allgemeinen Namen und passende Kategorien

### Geändert

- Ohne eigene Wahl startet Daylane mit der Zeitspur, auch nach einem Update
- Einstellungen übersichtlicher: jede mit ihrem Hinweis in einer Zeile, der
  sichtbare Abschnitt ist in der Leiste hervorgehoben, Client-ID und
  Dateipfade stehen eingeklappt unter „Technische Angaben“
- Termine in der klassischen Oberfläche mit mehr Kontrast; abgesagte und
  abgelehnte sind grau statt durchscheinend
- Monatsübersicht im Kalender per Pfeiltasten; Tab braucht dort nur noch einen
  Halt statt eines je Tag
- Anmeldung und Einstellungen in den Farben und Maßen der Zeitspur
- Zeitspur für Screenreader mit Hauptbereich und Überschrift; mehr Kontrast im
  Monat
- Rückfragen bekommen den Fokus, Abbrechen gibt ihn an den Auslöser zurück
- Nach Archivieren, Löschen, Verschieben und dem Schließen eines Formulars
  bleibt der Fokus in der Liste statt auf der Seite verloren zu gehen
- Die Mailliste ist für Screenreader eine Listbox mit Mehrfachauswahl:
  Zeilen melden „ausgewählt“ und ihre Position, Tab erreicht nur eine Zeile

### Behoben

- In den Paketen fehlten die meisten Stile der Oberfläche, auch in 0.1.0: Die
  Sicherheitsregeln des Fensters (CSP) sperrten sie aus. In der Entwicklung war
  das nicht zu sehen
- Der Kalender der klassischen Oberfläche blieb in den Paketen leer
- „ResizeObserver loop completed with undelivered notifications“ erschien
  beim Öffnen einer Mail gelegentlich als Fehler in der Konsole

## [0.1.0] – 2026-12-17

Erste Version: Mail, Kalender und Kontakte eines Microsoft-365-Kontos mit
Offline-Kopie, Outbox, Suche, Benachrichtigungen und Einstellungen.

### Hinzugefügt

- Lokale Datenbank mit SQLCipher verschlüsselt (AES-256); der Schlüssel liegt
  im Schlüsselbund. Eine bestehende unverschlüsselte Datenbank wird beim
  ersten Start übernommen.
- Dokumentation: Architektur, Betrieb, Sicherheitskonzept, Datenschutz,
  Entwicklung, `SECURITY.md`, `CONTRIBUTING.md`
- Sicherheitsprüfung in der CI: CodeQL, `cargo audit`, `cargo deny`,
  `npm audit`, gitleaks, Dependency Review, SBOM (CycloneDX)
- Releases mit SHA256-Prüfsummen, SBOM und Herkunftsnachweis

### Geändert

- README auf Überblick gekürzt, Funktionsbeschreibung nach
  `docs/funktionen.md`, Projektplan und Mockup nach `docs/planung/`
- Alle GitHub Actions auf Commit-SHA gepinnt

[Unveröffentlicht]: https://github.com/BitShiftDev/daylane/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/BitShiftDev/daylane/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/BitShiftDev/daylane/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/BitShiftDev/daylane/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/BitShiftDev/daylane/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/BitShiftDev/daylane/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/BitShiftDev/daylane/releases/tag/v0.1.0

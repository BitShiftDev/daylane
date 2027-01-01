# Funktionen im Detail

Diese Seite beschreibt, wie Daylane abruft, anzeigt, schreibt und mit
dem Anbieter abgleicht. Wo Graph steht, geht es um Microsoft-Konten; was bei
Postfächern anderer Anbieter anders ist, steht unter
[Mailkonten über IMAP](#mailkonten-über-imap). Einrichtung und Betrieb stehen in
[betrieb.md](betrieb.md), der Aufbau in [architektur.md](architektur.md).
Pfade in Backticks beziehen sich auf das Repository.

## Abruf und Anzeige

Solange die App läuft, fragt sie Ordner, Posteingang und gesendete Elemente
jede Minute ab; neue Mails erscheinen ohne Klick. Nach jedem Abruf holt Daylane
im Posteingang die nächsten 50 Texte vorab und in den Gesendeten die nächsten
20, die neuesten zuerst, bis alle gespeichert sind. Sie sind dann offline lesbar
und zu finden. Texte aus anderen Ordnern werden beim Öffnen geholt und ebenfalls
gespeichert. Mails, die sich vorab nicht lesen lassen, versucht Daylane erst
beim Öffnen oder nach einem Neustart wieder.

Die Mailliste fasst Mails nach Konversation zusammen (`conversationId` von
Graph); der Knopf neben dem Ordnernamen schaltet auf einzelne Mails um. Eine
Zeile steht für die neueste Mail der Konversation im Ordner und zählt alle
Mails der Konversation aus den abgeglichenen Ordnern, ohne Gelöschte und Junk
(außer man sieht gerade einen dieser Ordner an). Der Lesebereich zeigt den
Verlauf, älteste Mail oben; aufgeklappt sind die neueste und die ungelesenen,
ihre Texte werden erst beim Aufklappen geladen.

Ein Ordner zeigt zuerst die neuesten 2000 Zeilen aus der lokalen Datenbank und
lädt beim Scrollen je 2000 ältere dazu, in der Zeitspur mit „Weitere anzeigen“
(`MailStore.loadMore`).

## Mehrere Konten

Daylane hält beliebig viele Konten nebeneinander: Microsoft-Konten, private und
solche aus verschiedenen Organisationen, und [Mailkonten über
IMAP](#mailkonten-über-imap) (`src/app/features/account/`, im Kern
`src-tauri/src/accounts/`).

- **Hinzufügen und abmelden:** unter Einstellungen → Konten. Eine weitere
  Anmeldung ändert an den vorhandenen Konten nichts. Abmelden entfernt nur das
  gewählte Konto samt seinen lokalen Daten.
- **Umschalten:** Ab zwei Konten steht oben im Fenster (klassisch oben in der
  Leiste) das gezeigte Konto; ein Klick öffnet die Auswahl mit der Zahl
  ungelesener Mails. Über das Suchfeld geht es mit „Konto … zeigen“. Mail,
  Kalender, Kontakte, Regeln und Abwesenheitsnotiz gehören zum gezeigten Konto.
  Daylane merkt sich, welches zuletzt zu sehen war.
- **Im Hintergrund** laufen alle Konten: Abrufen, Senden, Regeln, Erinnerungen
  und Benachrichtigungen. Ein Punkt am Umschalter sagt, dass es in einem anderen
  Ungelesenes gibt oder seine Anmeldung abgelaufen ist.
- **Schreiben:** Eine neue Mail beginnt mit dem gezeigten Konto; „Von“ wechselt
  es. Ein gespeicherter Entwurf zieht samt Anhängen um, und statt der
  bisherigen [Signatur](#signaturen) steht dann die Vorgabe des neuen Kontos da.
  Antworten und Weiterleitungen kommen immer von dem Konto, in dem die Mail
  liegt. Ein offenes Formular behält sein Konto, auch wenn man umschaltet.
- **Abgelaufene Anmeldung:** steht beim betroffenen Konto; nur dieses meldet man
  erneut an. Meldet sich dabei ein anderes an, ändert Daylane nichts und fragt,
  ob es als weiteres dazukommen soll.
- **Freigabe durch die IT:** Lässt eine Organisation Daylane nicht ohne
  Administrator zu, zeigt Daylane die Schritte und den Link für die IT. Bricht
  man Microsofts Seite dazu ab, meldet sie nur „abgelehnt“; die Hilfe steht dann
  eingeklappt dabei.
- **Eigene App-Registrierung:** Client-ID und Tenant lassen sich beim Anmelden
  je Konto eintragen, außer `config.json` gibt die Client-ID vor (siehe
  [betrieb.md](betrieb.md#freigabe-durch-die-it)).

### Alle Konten zusammen

Ab zwei Konten steht im Umschalter oben „Alle Konten“, im Suchfeld „Alle Konten
zeigen“. Daylane merkt sich auch diese Wahl.

- **Was zusammen steht:** „Angekommen“ und der Posteingang, die Zeitspur und der
  Kalender, die Suche und die Personen. Eine kleine Marke mit den Anfangsbuchstaben
  sagt an jeder Zeile, zu welchem Konto sie gehört.
- **Was je Konto bleibt:** Ordner, Regeln und Einstellungen. Unter „Ordner“ stehen
  die Konten; ein Klick zeigt nur dieses. Vorschläge für Regeln gibt es nur,
  solange ein einzelnes Konto zu sehen ist.
- **Aktionen** treffen immer das Konto der Mail, auch bei einer Auswahl über
  mehrere: „Erledigt“ und Archivieren legen jede in den Ordner ihres eigenen
  Kontos, „Rückgängig“ holt alle zurück. In einen Ordner verschieben geht nur,
  wenn alle gewählten Mails in einem Konto liegen.
- **Doppeltes bleibt doppelt:** Dieselbe Mail oder Einladung in zwei Konten steht
  zweimal da, denn eine Antwort geht von genau einem aus.
- **Neuer Termin:** Der Kalender im Formular ist nach Konten gruppiert und
  bestimmt, von welchem Konto Einladungen ausgehen.
- **Belegt ist belegt:** Freie Lücken und die eigene Zeile bei den Zeiten der
  Teilnehmenden rechnen Termine aus allen eigenen Konten ein, auch wenn nur eines
  zu sehen ist. Titel aus einem Konto, das gerade nicht zu sehen ist, erscheinen
  dabei nicht.
- **Geteilte Postfächer** stehen erst dabei, wenn man es beim Postfach einschaltet
  (Einstellungen → Konten).

## Mailkonten über IMAP

Postfächer bei anderen Anbietern stehen neben den Microsoft-Konten, in Zeitspur und
klassischer Oberfläche, Suche und „Alle Konten“ (im Kern `src-tauri/src/imap/` und
`smtp/`). Auch als einziges Konto geht das.

- **Hinzufügen:** „Anderes Mailkonto“ auf der Anmeldeseite oder unter Einstellungen →
  Konten. Nach der Adresse sucht Daylane die Server; findet es sie nicht, trägt man sie
  von Hand ein. Es probiert das Passwort an beiden Servern aus, bevor es sich etwas
  merkt. Was der Anbieter vorher verlangt, sagt das Fenster, siehe
  [betrieb.md](betrieb.md#mailkonten-über-imap).
- **Was es kann:** Lesen, Unterhaltungen, Anhänge, Verschieben, Archivieren, Löschen,
  Kennzeichnen, Ordner verwalten, Schreiben, Antworten, Weiterleiten, Entwürfe,
  „Später senden“, Einplanen, Regeln und Suche.
- **Lokaler Kalender:** Einen Kalender beim Anbieter gibt es nicht, auf Wunsch aber
  einen nur auf diesem Rechner, siehe [unten](#lokaler-kalender).
- **Was fehlt:** Kontakte, Kategorien, Abwesenheitsnotiz und geteilte
  Postfächer. Daylane blendet sie aus, statt sie leer zu zeigen. Einladungen erscheinen
  als Anhang. Adressvorschläge kommen aus den Mails dieses Kontos.
- **Passwort abgelaufen:** Lehnt der Server es ab, steht „Anmeldung abgelaufen“ beim
  Konto, und „Erneut anmelden“ fragt nach dem neuen. Wartende Änderungen bleiben.
- **Neue Mails** kommen mit dem eingestellten Abstand der Abrufe, nicht sofort.
- **Unterhaltungen** bildet Daylane aus den Verweisen in den Mails. Gleicher Betreff
  allein reicht nicht.
- **Suche beim Anbieter** geht Ordner für Ordner und dauert deshalb länger; je Ordner
  zählen die neuesten 50 Treffer.
- **Unklar, ob eine Mail hinausging:** Bricht die Verbindung genau beim Abschließen ab
  und liegt die Mail nicht in „Gesendet“, fragt der Postausgang nach. Von selbst sendet
  Daylane sie nicht noch einmal.
- **Gmail:** Labels erscheinen als Ordner, „Alle Nachrichten“ ist ausgeblendet und dient
  als Archiv.

Wie Abgleich, Senden und Entwürfe im Einzelnen ablaufen, steht in
[architektur.md](architektur.md#datenflüsse) unter „IMAP“.

### Lokaler Kalender

Der Schalter „Lokaler Kalender“ steht unter Einstellungen → Konten bei jedem Konto über
IMAP und ist anfangs aus. Eingeschaltet erscheint der Bereich [Kalender](#kalender), auch
wenn es das einzige Konto ist, und unter „Alle Konten“ stehen seine Termine neben den
übrigen (im Kern `src-tauri/src/local_calendar/`).

- **Nur auf diesem Rechner:** Andere Geräte sehen die Termine nicht, und beim Anbieter
  liegt keine Kopie. Wer den Datenordner oder den Schlüsselbund verliert, verliert auch sie.
- **Was es kann:** Termine anlegen, ändern, verschieben und löschen, Serien, einzelne
  Termine einer Serie, Erinnerungen und Suche. Änderungen gelten sofort, auch offline.
- **Was fehlt:** Einladungen, Zeiten der Teilnehmenden und Teams-Besprechungen. Das
  Formular zeigt diese Felder nicht.
- **Serien** stehen für die letzten und die nächsten fünf Jahre im Kalender, einzelne
  Termine immer. Die Uhrzeit einer ganzen Serie lässt sich ändern, aber nicht über
  Mitternacht hinweg.
- **Ausschalten** blendet den Kalender nur aus; nach dem Einschalten ist alles wieder da.
- **Abmelden** löscht die Termine endgültig, auch die eines ausgeschalteten Kalenders. Die
  Rückfrage sagt es.

## Geteilte Postfächer

Postfächer wie `info@…`, auf die ein Geschäfts- oder Schulkonto Vollzugriff hat,
stehen neben den Konten im selben Umschalter, mit eckigem statt rundem Zeichen
(`src/app/features/account/`, im Kern `commands/mailboxes.rs`).

- **Hinzufügen:** unter Einstellungen → Konten beim Konto, das darauf zugreifen
  darf, über die Adresse. Beim ersten Mal fragt Microsoft im Browser nach zwei
  weiteren Berechtigungen; danach prüft Daylane den Zugriff. Fehlt er, kommt das
  Postfach nicht dazu. Mit privaten Konten gibt es das nicht.
- **Nur Mail:** Ordner, Lesen, Suchen, Ablegen, Schreiben und Regeln wie im
  eigenen Postfach. Kalender, Kontakte und Abwesenheitsnotiz bleiben die des
  Kontos, über das es läuft; auch Adressvorschläge kommen aus dessen Kontakten.
- **Senden:** Neue Mails, Antworten und Weiterleitungen gehen im Namen des
  Postfachs hinaus. „Von“ bietet es neben den Konten an, und es hat eigene
  Vorgaben für die [Signatur](#signaturen); beim Schreiben stehen dieselben zur
  Wahl wie überall. Ohne das Recht dazu bleibt die Mail im Postausgang stehen und
  sagt, was fehlt.
- **Nichts von selbst:** Andere sehen, was darin passiert. Deshalb sind „Neue
  Mails melden“, „Beim Öffnen als gelesen markieren“ und „Regeln anwenden“ je
  Postfach erst einmal aus, ebenso „Unter „Alle Konten“ mit anzeigen“. Auch das Einplanen auf der Zeitspur kennzeichnet
  die Mail dort nicht.
- **Zugriff entzogen:** steht beim Postfach. Was schon geladen ist, bleibt
  lesbar; Daylane versucht es höchstens alle 15 Minuten wieder, oder sofort mit
  „Erneut versuchen“. Wartende Änderungen bleiben stehen.
- **Entfernen** löscht nur die lokalen Daten des Postfachs. Wer das Konto
  dahinter abmeldet, entfernt seine geteilten Postfächer mit.

## Schreiben und Senden

„Neue Mail“, „Antworten“, „Allen antworten“ und „Weiterleiten“ öffnen das
Formular im Lesebereich; der Text entsteht im Editor (Tiptap, nur einfache
Formatierungen, Bilder, Links nur mit `http`, `https` und `mailto`). Strg+Enter
sendet.

### Signaturen

Unter Einstellungen → Mail lassen sich beliebig viele Signaturen anlegen, jede mit
einem Namen. Sie gehören keinem Konto; eine lässt sich für mehrere verwenden
(`src/app/features/settings/signature-section.ts`).

- **Vorgaben:** Jedes Konto und jedes geteilte Postfach hat eine für neue Mails und
  eine für Antworten und Weiterleitungen, jeweils auch „Keine“. Die Einstellungen
  zeigen die des gewählten Kontos. Die allererste Signatur wird dort gleich beide
  Vorgaben, weitere ändern keine; ein neues Konto beginnt mit „Keine“.
- **Löschen** fragt nach und nennt die Konten, bei denen die Signatur Vorgabe ist.
  Dort gilt danach „Keine“.
- **In der Mail** steht die Vorgabe unter dem Text, bei Antworten und
  Weiterleitungen über dem Zitat. Sie gehört dort zum Text und lässt sich ändern oder
  löschen. Steht nur sie im Formular, gilt es als leer und wird nicht als Entwurf
  gespeichert. Schon gespeicherte Entwürfe bleiben, wie sie sind. Bilder kann sie
  nicht enthalten.
- **Beim Schreiben wählen:** Das Menü „Signatur“ rechts über dem Mailtext zeigt alle
  Signaturen mit Text und „Keine“, markiert die gewählte und führt zu den
  Einstellungen (`src/app/features/mail/signature-menu.ts`). Es steht bei neuen Mails,
  Antworten, Weiterleitungen und fortgesetzten Entwürfen, sobald es eine Signatur gibt.
  Die Wahl gilt nur für diese Mail. Die neue tritt an die Stelle der alten, ein P.S.
  darunter bleibt. Steht keine da, kommt sie ans Ende des eigenen Texts. Strg+Z nimmt
  die Wahl zurück.
- **Eigener Text bleibt:** Eine von Hand geänderte Signatur gilt als eigener Text. Sie
  bleibt stehen, im Menü ist dann keine markiert, und eine gewählte kommt ans Ende.
  Auch ein eigener Satz, der einer Signatur gleicht, bleibt. Daylane merkt sich dafür im
  Editor, welche Absätze es eingesetzt hat (`signature-mark.ts`), auch wenn sich die
  Signatur in den Einstellungen inzwischen ändert. Im HTML der Mail steht davon nichts;
  in einem fortgesetzten Entwurf erkennt Daylane sie deshalb nur, wenn sie am Ende des
  Texts steht und einer gespeicherten genau gleicht.
- **Anderer Absender:** Wählt man unter „Von“ ein anderes Konto, tritt dessen Vorgabe
  an die Stelle der Signatur, auch einer selbst gewählten. So geht keine aus Versehen
  vom falschen Absender hinaus. Haben beide Konten dieselbe Vorgabe, bleibt die Wahl.
  Eine geänderte oder gelöschte Signatur bleibt, wie sie ist, ebenso „Keine“, und
  Strg+Z nimmt den Tausch zurück.
- **Aus 0.5.0** übernimmt Daylane die Signaturen beim ersten Start samt den passenden
  Vorgaben (`legacy-signatures.ts`). Gibt es mehrere, heißen sie wie die Adresse ihres
  Kontos.

### Bedenkzeit und später senden

Nach „Senden“ wartet die Mail zehn Sekunden (einstellbar: sofort, 5, 10, 20
oder 30). So lange steht unten „… wird gleich gesendet“, und „Rückgängig“ (Z)
öffnet sie wieder im Formular, samt Anhängen. Kommt danach eine andere Aktion,
gilt Z zuerst ihr. Nach „Senden und erledigen“ holt Z zuerst die Antwort
zurück, dann die erledigte Mail.

„Später senden“ schlägt heute 18 Uhr, morgen 8 Uhr und Montag 8 Uhr vor und
nimmt jede andere Zeit. Bis dahin steht die Mail im Postausgang, mit „Jetzt
senden“ und „Bearbeiten“.

Beides ist eine Mail in der Outbox, deren erster Versuch in der Zukunft liegt
(`next_attempt_at`); `send_scheduled` in `src-tauri/src/background/send_later.rs`
wartet darauf. Exchange weiß davon nichts, deshalb muss Daylane zu dieser Zeit
laufen. Was bei geschlossener App fällig wurde, geht beim nächsten Start
hinaus. Beendet man Daylane in der Bedenkzeit, verschwindet das Fenster, und
die Mail geht vorher noch hinaus (höchstens 20 Sekunden; ohne Netz bleibt sie
in der Outbox).

### Adressvorschläge

An, Cc und Bcc sowie die Teilnehmenden im Terminformular sind Comboboxen (`@angular/aria`): Zum Empfänger am Cursor
erscheinen nach 120 ms bis zu acht Vorschläge. Pfeiltasten wählen, Enter oder
ein Klick setzt `Name <Adresse>, ` an die Stelle des Getippten, Escape
schließt die Liste. Enter allein sendet nie. Adressen, die schon in der Zeile
stehen, werden nicht noch einmal vorgeschlagen. Das Symbol zeigt die
Herkunft: Kontakt, aus den eigenen Mails oder vom Anbieter.

`suggest_recipients` (`src-tauri/src/commands/recipients.rs`) arbeitet nur
mit der lokalen Datenbank und geht offline:

- **Kontakte:** `contact_search` nur über Namen und Mailadressen, je
  Mailadresse ein Vorschlag; passt nur eine Adresse eines Kontakts, nur sie.
- **Korrespondenten:** aus den neuesten 1000 Mails, deren Absender oder
  Empfänger im Index `message_search` passen. Bei eigenen Mails (Absender ist
  das Konto) zählen An und Cc, bei empfangenen der Absender; Entwürfe zählen
  nicht. Absender wie `noreply@…` oder `mailer-daemon@…` kommen nur, wenn man
  ihnen selbst geschrieben hat. Eigens gespeichert wird nichts.
- **Passt:** Jedes getippte Wort beginnt ein Wort aus Name oder Adresse, ohne
  Rücksicht auf Großschreibung und Akzente; der Anfang der ganzen Adresse
  (`a.berger@fi`) passt auch.
- **Reihenfolge:** Kontakt 20 Punkte, jede eigene Mail an die Adresse 10,
  jede empfangene 1 (je höchstens 20 Mails), bei Gleichstand die neuere
  Mail, dann der Name.

`suggest_people` fragt `/me/people?$search=` (zehn Personen) und nur mit dem
Schalter `people` (siehe [betrieb.md](betrieb.md#konfiguration)). Die Oberfläche hängt diese
Vorschläge 350 ms nach der letzten Eingabe hinter die lokalen; offline oder
ohne Berechtigung bleibt es bei den lokalen.

### Entwürfe

Was man im Formular tippt, wird 1,5 Sekunden nach der letzten Eingabe lokal
als Entwurf gespeichert, ebenso beim Schließen (×) und wenn ein anderes
Formular oder eine Mail das Formular verdrängt. Scheitert das Speichern beim
Schließen, bleibt das Formular mit einer Meldung offen; eine verdrängte Mail
bietet „Wieder öffnen“ an. Beim Wechsel des Bereichs bleibt eine angefangene
Mail offen.

„Verwerfen“ löscht den Entwurf, auch beim Anbieter, aber erst, wenn
„Rückgängig“ verschwindet: mit der nächsten Mail-Aktion, dem Öffnen einer Mail,
dem Schließen der Meldung oder dem nächsten Start (die ID merkt sich bis dahin
der `localStorage`). „Rückgängig“ (Z) öffnet die Mail wieder samt Anhängen und
allem noch nicht Gespeicherten.

Ein Entwurf ist eine Mail in der Outbox mit
Status `draft`: Der Abruf im Hintergrund legt ihn beim Anbieter als Entwurf ab
und aktualisiert ihn nach jeder Änderung (`revision` gegen
`uploaded_revision`), verschickt ihn aber erst nach „Senden“. Halb getippte
Adressen bleiben lokal erhalten und gehen erst mit, wenn sie gültig sind.

Der Ordner „Entwürfe“ zeigt zuerst die lokalen Entwürfe, dann die beim
Anbieter; ein schon hochgeladener steht nur einmal da. Ein Klick öffnet den
Entwurf im Formular. Ein in einem anderen Programm angefangener wird dabei beim
Anbieter geholt und als lokaler übernommen; sein Text kommt ganz in den
Editor, der nur einfache Formatierungen kennt, und Anhänge, die schon am
Entwurf hängen, gehen beim Senden mit. Bei Microsoft bleiben sie bis dahin
dort und stehen nur als Hinweis im Formular, bei IMAP lassen sie sich hier
auch entfernen. Ändert, sendet oder löscht ein anderes Programm bei IMAP einen
Entwurf, den Daylane schon gespeichert hat, zeigt der Ordner danach nur noch,
was auf dem Server liegt; hier noch nicht gespeicherte Änderungen bleiben. Was im Postausgang wartet, steht nicht
unter „Entwürfe“, auch wenn es beim Anbieter noch einer ist.

### Anhänge

„Datei anhängen“ oder Dateien auf das Formular ziehen. Die Datei kommt roh
(ohne JSON) über IPC in den Rust-Kern und liegt bis zum Senden als BLOB in der
Tabelle `outbox_attachment`; Abmelden löscht sie mit allem anderen. Bei
Microsoft gehen die Anhänge vor dem Senden an den Entwurf beim Anbieter: unter 3 MB in einem
Aufruf, größere in Teilen von 3,75 MB über eine Upload-Sitzung (höchstens
150 MB je Datei). Die Upload-Adresse liegt außerhalb von Graph und bekommt
kein Token. Ging die Antwort auf einen Upload verloren, ordnet der nächste
Versuch den schon angekommenen Anhang über seinen Namen zu, statt ihn doppelt
anzuhängen. Entfernte Anhänge werden beim Anbieter gelöscht.

### Bilder im Text

Ein Bildschirmfoto lässt sich aus der Zwischenablage in den Text einfügen, eine
Bilddatei darauf ziehen oder mit „Bild einfügen“ wählen (PNG, JPEG, GIF, WebP
bis 10 MB; anderes wird angehängt). Im HTML steht nur `cid:…`; das Bild selbst
ist ein Anhang mit dieser Content-ID (`outbox_attachment.content_id`) und geht
mit `isInline` an Graph. Ein Bild, das nicht mehr im Text steht, wird nicht
gesendet, bleibt aber bis dahin lokal, damit „Rückgängig“ im Editor es
zurückholt. Breiter als 720 Pixel zeigt die Mail kein Bild.

Aus eingefügtem HTML übernimmt der Editor nur Bilder, die in der Zwischenablage
selbst liegen. Bilder aus dem Netz lässt er weg, denn sie zu laden, verriete
die Adresse. WebKitGTK meldet ein Bildschirmfoto nicht als Datei, sondern fügt
`<img src="blob:…">` ein; `takePastedImages` in `inline-image.ts` fängt das ab.

Anhänge empfangener Mails stehen über dem Text, ohne die Bilder, die der Text
selbst zeigt. Die Liste und der Inhalt kommen beim Anbieter (offline nicht
verfügbar). Graph meldet eine Mail, an der nur eingebettete Dateien hängen, als
Mail ohne Anhänge; deshalb fragt jede geöffnete Mail nach der Liste.
„Speichern“ legt die Datei im Download-Ordner ab, ohne Vorhandenes zu
überschreiben; angehängte Mails werden `.eml`. Danach lässt sie sich im
Dateimanager zeigen. „Öffnen“ mit dem Standardprogramm gibt es nur für
Dokumente, Bilder, Text und Ähnliches, nicht für Skripte, `.desktop`-Dateien
oder Programme.

### Outbox

Senden legt die Mail zuerst lokal in die Outbox (Tabelle `outbox`). Von dort
geht sie im Hintergrund an Graph, nach der Bedenkzeit oder zum gewählten
Zeitpunkt und danach mit jedem Abruf, bis der Anbieter sie angenommen hat (`src-tauri/src/sync/outbox.rs`).
Bei einem Microsoft-Konto geht das in Schritten (`src-tauri/src/graph/drafts.rs`):

1. Entwurf anlegen: neue Mails mit `POST /me/messages`, Antworten und
   Weiterleitungen mit `createReply`, `createReplyAll` bzw. `createForward`.
   So setzt Exchange Zitat, Verweise und bei Weiterleitungen die Anhänge.
   Ein schon gespeicherter Entwurf wird weiterverwendet.
2. Den eigenen Text über das Zitat setzen und den Entwurf vollständig
   schreiben (Betreff, Empfänger, Text). Jeder Entwurf trägt eine eigene
   MAPI-Eigenschaft mit der Outbox-ID.
3. Anhänge hochladen bzw. entfernte löschen (siehe oben).
4. Senden mit `POST /me/messages/{id}/send`.

Jeder Schritt wird gespeichert. Geht eine Antwort verloren (offline, App
beendet), findet der nächste Versuch den Entwurf über die Markierung wieder,
statt einen zweiten anzulegen oder doppelt zu senden. Ohne Verbindung wartet
die Mail mit wachsendem Abstand (30 s bis 30 min), bei `429` so lange wie
`Retry-After` sagt. Lehnt Graph die Mail ab (4xx), steht sie im Postausgang
der Seitenleiste mit der Meldung, bis man sie erneut versucht oder verwirft.

Ein IMAP-Konto sendet über SMTP, legt die Kopie selbst in „Gesendete Elemente“ und löscht danach
den Entwurf. Was dabei passiert, wenn die Verbindung abbricht, steht in
[architektur.md](architektur.md#datenflüsse) unter „IMAP“.

## Mail-Aktionen

Über dem Lesebereich stehen in einer Leiste Antworten, Archivieren und
Löschen; unter „Mehr“ Allen antworten, Weiterleiten, Verschieben (danach die
Zielordner), Als gelesen/ungelesen markieren und Kennzeichnen. Antworten gilt
der neuesten Mail der Konversation, ältere aufgeklappte haben eigene Knöpfe.
Eine ungelesene Konversation gilt beim Öffnen als gelesen.

- **Rückgängig:** Nach jeder Aktion außer dem endgültigen Löschen steht unten
  „Rückgängig“ (Z), bis man es schließt, eine andere Mail öffnet oder die
  nächste Aktion ausführt. War die Mail offen, öffnet sie sich wieder
  (`src/app/features/classic/mail-desk.ts`).
- **Liste:** Abschnitte Heute, Gestern und Älter, außer in Suchtreffern und
  Entwürfen, die nicht nach Datum sortiert sind. Unter dem Mauszeiger zeigt
  eine Zeile Kennzeichnen, Archivieren und Löschen. Ohne offene Mail gelten
  die Kürzel dafür der Zeile mit dem Fokus.
- **Ziehen:** Eine Zeile oder die ganze Mehrfachauswahl lässt sich auf einen
  Ordner ziehen; Ordner, die nicht infrage kommen, sind dabei blass. Ablegen
  auf „Archiv“ archiviert, auf „Gelöschte Elemente“ löscht (nicht endgültig).

- **Mehrfachauswahl:** Strg+Klick (oder die Leertaste) nimmt eine Zeile
  dazu oder heraus, Umschalt+Klick (oder Umschalt+Pfeil) wählt alle bis zur
  angeklickten,
  Strg+A in der Liste alle; Esc hebt die Auswahl auf. Der Lesebereich zeigt
  dann nur die Zahl und die Aktionen. Sie gehen je Ordner gesammelt an
  `apply_mail_action` (Suchtreffer können in mehreren liegen), Entwürfe sind
  ausgenommen. Gelesen gilt, wenn eine Zeile ungelesen ist, Kennzeichnung
  entfernen nur, wenn alle gekennzeichnet sind. Liegt eine Zeile in
  „Gelöschte Elemente“, fragt Löschen vorher. Danach öffnet sich die erste
  übrige Zeile nach der obersten gewählten. Bleibt bei Strg+Klick nur eine
  Zeile übrig, öffnet sie sich.

- **Konversationen:** In der gruppierten Liste gilt eine Aktion der
  Konversation, gesehen aus dem gewählten Ordner: Gelesen und
  „Kennzeichnung entfernen“ für alle ihre Mails, Ungelesen und Kennzeichnen
  nur für die neueste, Verschieben, Archivieren und Löschen für ihre Mails
  in diesem Ordner (die eigene Antwort bleibt in „Gesendete Elemente“). In
  der ungruppierten Liste und in Suchtreffern gilt sie der einzelnen Mail
  (`src-tauri/src/sync/mail_ops.rs`).
- **Löschen** verschiebt nach „Gelöschte Elemente“; nur dort wird nach
  einer Rückfrage endgültig gelöscht. Archivieren gibt es nur, wenn das
  Postfach einen Archivordner hat.
- **Allgemeine Outbox:** Jede Aktion wirkt sofort lokal, samt den Zählern
  der Ordner, und wartet je Mail in `pending_op` (Spalte `entity` =
  `mail`), bis Graph sie angenommen hat: `PATCH` für Gelesen und
  Kennzeichnung, `move` für Verschieben, `DELETE` nur in „Gelöschte
  Elemente“. Eine noch nicht gesendete Änderung derselben Art an derselben
  Mail wird ersetzt statt ergänzt: zweimal umschalten ergibt einen Aufruf,
  zweimal verschieben nur den zum letzten Ziel. Danach gilt die Mail so, wie
  Graph sie zurückgibt; bekommt sie beim Verschieben doch eine neue ID,
  gelten spätere Änderungen der neuen. Gibt es sie nicht mehr, verschwindet
  sie auch lokal.
- **Abgleich:** Solange an einer Mail eine Änderung aussteht, überschreibt
  der Abgleich „gelesen“ bzw. die Kennzeichnung nicht, eine verschobene oder
  gelöschte Mail gar nicht; die übrigen Felder kommen wie gewohnt. Ein
  Vollabgleich entfernt keine Mail, die gerade erst lokal in den Ordner
  verschoben wurde. Dasselbe gilt für Treffer der Suche beim Anbieter.
- Offline warten Aktionen wie Termine (30 s bis 30 min, bei `429` laut
  `Retry-After`) und werden mit jedem Abruf vor dem Abgleich verschickt.
  Lehnt Graph eine ab, steht sie unter den Ordnern (ohne Seitenleiste und in
  der Zeitspur über der Liste) mit „Erneut versuchen“ und „Verwerfen“; spätere Änderungen an derselben Mail
  warten. Verwerfen holt die Mail beim Anbieter neu, damit lokal wieder
  sein Stand gilt; ohne Verbindung bleibt die Änderung stehen.

### Ordner verwalten

Das Menü „…“ an einer Zeile der Ordnerliste (auch per Rechtsklick) legt
Unterordner an, benennt um und löscht; „Neuer Ordner …“ darunter legt einen auf
oberster Ebene an. Das gilt in beiden Oberflächen.

- **Direkt beim Anbieter:** Anders als Mail-Aktionen warten diese Änderungen
  nicht in der Outbox, denn ob ein Name frei ist, weiß nur Graph
  (`src-tauri/src/sync/folder_ops.rs`). Ohne Verbindung bleibt alles, wie es ist,
  und das Fenster sagt warum.
- **Standardordner** wie Posteingang und Archiv lassen sich weder umbenennen
  noch löschen, auch nicht zusammen mit einem Ordner darüber. Sie heißen in der
  [Sprache](#sprache) der Oberfläche, auch wenn das Postfach sie anders nennt
  („Trash“ etwa steht als „Gelöschte Elemente“ da). Auf dem Server ändert sich
  nichts, und eigene Ordner behalten ihren Namen.
- **Löschen** verschiebt den Ordner samt Inhalt nach „Gelöschte Elemente“. Ist der
  Name dort vergeben, bekommt er eine Zahl dahinter. „Rückgängig“ bringt ihn an
  seinen Platz und zu seinem Namen zurück, „Wiederherstellen“ später auf die
  oberste Ebene.
- **Endgültig löschen** geht nur in „Gelöschte Elemente“ und nach einer Rückfrage.
  Solange eine verschobene Mail noch auf Graph wartet, geschieht nichts: Sie
  könnte dort noch in dem Ordner liegen und ginge mit ihm verloren.
- **Regeln:** Sie merken sich die ID des Zielordners und laufen nach dem
  Umbenennen weiter. Vor dem Löschen nennt das Fenster alle eingeschalteten
  Regeln, die in den Ordner oder einen darunter verschieben. Sie halten danach
  an, bis sie einen anderen Ordner haben oder der gelöschte zurück ist.
- Mails in gelöschten Ordnern zählen wie die direkt in „Gelöschte Elemente“: Sie
  fehlen in Konversationen und bei Personen. Als Ziel zum Verschieben stehen
  diese Ordner nicht zur Wahl.

## Abwesenheitsnotiz

Die Einstellungen zeigen unter „Abwesenheit“ die automatische Antwort des
Postfachs (`features/auto-reply/`, im Kern `commands/auto_reply.rs`). Das Suchfeld
(Strg+K) führt mit „Abwesenheitsnotiz“ dorthin.

- **Zustimmung:** Graph verlangt dafür `MailboxSettings.ReadWrite`. Die Anmeldung
  fragt das nicht an. Erst „Im Browser zustimmen“ öffnet Microsofts Seite, für das
  angemeldete Konto; ein anderes Konto lehnt Daylane ab. Fehlt die Zustimmung
  oder wird sie widerrufen, läuft alles andere weiter, denn die Notiz benutzt
  ein eigenes Access-Token (`auth::MailboxSettingsTokens`).
- **Einstellen:** an oder aus, auf Wunsch mit Beginn und Ende, dazu, wer außerhalb
  der Organisation eine Antwort bekommt (alle, nur Kontakte, niemand) und ob
  dafür ein anderer Text gilt. Anders als die übrigen Einstellungen gilt das erst mit
  „Speichern“. Ungespeicherte Eingaben überstehen einen Wechsel des Bereichs.
- **Verschicken** erledigt Microsoft, auch wenn Daylane nicht läuft. Deshalb gibt
  es keine lokale Kopie und keine Outbox: Ohne Verbindung meldet das Speichern
  einen Fehler.
- **Hinweis:** Solange die Notiz an ist, steht das über den Mails, mit
  „Ausschalten“ und „Ändern …“. Dafür fragt Daylane beim Start und jede Stunde
  nach, aber nur, wenn das Konto schon zugestimmt hat.
- Ein in Outlook gestalteter Text behält seine Farben und Schriften, bis jemand
  ihn in Daylane ändert; der Editor kennt nur seine eigenen Formate.

## Mail-Regeln

![Liste der Mail-Regeln in den Einstellungen](screenshots/rules.png)

Regeln sortieren neue Mails im Posteingang von selbst. Man legt sie in den
Einstellungen unter „Regeln“ an, für beide Oberflächen gemeinsam
(`src/app/features/rules/`). Sie laufen in Daylane, nicht bei Microsoft:

- **Nur solange Daylane läuft**, nach jedem Abgleich des Posteingangs und vor
  den Benachrichtigungen. Was bei geschlossener App ankam, holt der nächste
  Start nach. Eine weggeräumte oder als gelesen markierte Mail meldet sich
  nicht.
- **Outlook-Regeln** laufen beim Eintreffen, also vorher. Was sie
  wegsortieren, sehen die Regeln von Daylane nicht.
- **Bedingungen:** Absender, Empfänger (An oder Cc), Betreff, Mailtext, Anhang,
  Wichtigkeit, wie die eigene Adresse in der Mail steht (An, nur Cc, gar
  nicht), ob der Absender in den Kontakten steht und ob ein Mensch oder ein
  Automat schreibt. Es müssen alle oder mindestens eine zutreffen, dazu kommen
  Ausnahmen. Texte vergleichen ohne Groß- und Kleinschreibung mit „enthält“,
  „ist genau“, „beginnt mit“, „endet mit“ oder, bei Adressen, der Domain samt
  Subdomains; bei mehreren Texten genügt einer. Als eigene Adresse gilt die
  des Kontos, Aliase kennt Daylane nicht.
- **Gruppen** fassen Bedingungen zusammen („alles“, „mindestens eins“ oder
  „nichts davon trifft zu“), bis zu drei Ebenen tief.
- **Mailtext:** Verglichen wird mit „enthält“, auch im zitierten Verlauf. Den
  Text einer neuen Mail holt Daylane nur, wenn die übrigen Bedingungen nicht
  schon entscheiden.
- **Kontakte und Absender:** In den Kontakten steht, wessen Adresse im lokalen
  Stand vorkommt; bis der zum ersten Mal geladen ist, ruht die Regel. „Mensch
  oder automatisch“ entscheidet wie „Angekommen“ (`src-tauri/src/senders.rs`),
  auch nach dem Umsortieren eines Absenders.
- **Aktionen:** verschieben, archivieren, in „Gelöschte Elemente“, als gelesen
  markieren, kennzeichnen, Kategorien vergeben. Vorhandene Kategorien bleiben.
  Eine neue erscheint in Outlook eventuell ohne Farbe, denn die Farbliste
  bräuchte eine weitere Berechtigung; Daylane leitet die Farbe aus dem Namen
  ab. Endgültig löschen oder weiterleiten kann keine
  Regel.
- **Zeitversetzt:** Auf Wunsch greift eine Regel erst 1 bis 365 Tage nach dem
  Eintreffen, auch nur bei gelesenen Mails, etwa für Newsletter. Sie gilt für
  Mails, die nach dem Anlegen ankommen und dann noch im Posteingang liegen
  (`rule_wait`); gekennzeichnete und eingeplante bleiben liegen. Andere Regeln
  aufhalten kann sie nicht. Bei geschlossener App holt der nächste Start es nach.
- **Reihenfolge:** Die Regeln gelten von oben nach unten, jede passende trägt
  bei. Verschoben wird höchstens einmal: Die erste Regel gewinnt, spätere
  dürfen noch markieren und kennzeichnen. „Danach keine weiteren Regeln“ beendet
  den Durchlauf, auch ohne andere Aktion, etwa damit Mails einer Person liegen
  bleiben.
- **Vorschau:** Der Editor zeigt beim Tippen, auf welche Mails im Posteingang
  die Bedingungen zutreffen und welche frühere Regel zuvorkäme. Vorschau und
  Lauf nutzen dieselbe Auswertung (`src-tauri/src/rules.rs`).
- **Fehlt der Zielordner** oder liegt er unter „Gelöschte Elemente“, ist die Regel angehalten, und die Einstellungen
  sagen warum. Eine Mail, auf die sie zutrifft, bleibt im Posteingang, damit
  keine spätere Regel sie wegräumt.
- **Was als neu gilt:** Eine Mail, die Daylane noch nicht kannte und die nicht
  älter ist als der Stand des letzten Abgleichs (`account.rules_since`, mit
  einer Stunde Spielraum). Der erste Abgleich, ein Neuabgleich nach `410` und
  alte Mails, die jemand in den Posteingang zurücklegt, lösen deshalb nichts
  aus. Neue Mails werden in derselben Transaktion vorgemerkt, in der sie
  gespeichert werden (`rule_pending`), damit ein abgebrochener Abgleich keine
  verliert.
- Die Aktionen gehen über die allgemeine Outbox wie von Hand ausgelöste
  (`src-tauri/src/sync/rules.rs`). Jede Mail wird einmal sortiert; wer sie
  zurücklegt, findet sie dort wieder.
- **Nachvollziehen:** In einer sortierten Mail steht, welche Regel sie woher
  verschoben, markiert oder gekennzeichnet hat und welche Bedingung zutraf,
  mit „Rückgängig“ (`rule-note.ts`). Der Verlauf in den Einstellungen zeigt
  dasselbe für alle Mails, auch je Regel. Das Protokoll (`rule_log`) entsteht
  in derselben Transaktion wie die Änderung und bleibt 90 Tage oder bis es die
  Mail nicht mehr gibt.
- **„Rückgängig“** nimmt nur zurück, was seitdem niemand verändert hat. Liegt
  die Mail inzwischen in einem anderen Ordner, bleibt sie, wie sie ist. Die
  Regel greift danach nicht von selbst wieder zu.
- **Vorhandene Mails aufräumen:** eine Regel, auch eine pausierte, oder alle
  aktiven auf einen Ordner anwenden. Vorher steht da, welche Mails sich wie
  ändern würden. Eingeplante Mails bleiben liegen; Entwürfe, Gesendetes, Junk
  und Gelöschtes lassen sich nicht aufräumen. Andere Ordner als der
  Posteingang werden dafür zuerst abgeglichen. Fehlt für eine Bedingung der
  Text mancher Mails, sagt die Vorschau das; „Texte laden und prüfen“ holt sie
  mit Fortschritt.
- Ein Durchgang läuft in Päckchen von 50 Mails, die erst beim Anbieter sein
  müssen, bevor das nächste beginnt (`src-tauri/src/background/rule_jobs.rs`).
  Er lässt sich abbrechen und als Ganzes zurücknehmen, wartet offline oder bei
  Drosselung und endet mit dem Beenden der App; was noch nicht an der Reihe
  war, bleibt unverändert.
- **Regel aus einer Mail:** „Regel aus dieser Mail“ (klassisch unter „Mehr“, in
  der Zeitspur bei den Aktionen) öffnet den Editor über der Mail, mit dem
  Absender als Bedingung. Als Ziel steht der eigene Ordner da, in dem die Mail
  liegt oder in dem lokal die meisten Mails dieses Absenders liegen. Domain,
  Betreff ohne wechselnde Zahlen und Anhang lassen sich mit einem Klick
  ergänzen. Nach dem Speichern kann man die Regel gleich auf vorhandene Mails
  anwenden.
- **Vorschläge:** Wer Mails eines Absenders dreimal hintereinander von Hand aus
  dem Posteingang in denselben Ordner verschiebt, bekommt dafür eine Regel
  angeboten. Archiv und Papierkorb zählen erst nach fünfmal, nur ungelesen und
  nur bei automatischen Absendern. Eine Aktion zählt je Absender einmal,
  „Rückgängig“ nimmt sie zurück (`src-tauri/src/sync/rule_habits.rs`). Es
  steht höchstens ein Vorschlag da, keiner für Absender, die schon eine
  verschiebende Regel nennt, und nach „Nein, danke“ nie wieder einer für diesen
  Absender. Abschalten löscht, was sich Daylane dafür gemerkt hat
  (`rule_filing`).
- **Sichern und laden:** „Als Datei sichern“ schreibt alle Regeln als
  `Daylane-Regeln.json` (auf Englisch `Daylane rules.json`) in den
  Download-Ordner, unverschlüsselt. Geladen wird jede solche Datei, egal in
  welcher Sprache sie entstand. Zielordner
  stehen darin mit ihrem Pfad (`src-tauri/src/rule_file.rs`). Beim Laden zeigt
  Daylane erst, was die Regeln tun und welche es schon gibt; für fehlende Ordner
  wählt man einen anderen. Geladene Regeln kommen ans Ende.
- Regeln liegen in der verschlüsselten Datenbank (`mail_rule`), Bedingungen als
  JSON mit Version. Abmelden löscht sie; die Rückfrage bietet an, sie vorher zu
  sichern.

## Kalender

Die Leiste links schaltet zwischen Mail und Kalender um; die App merkt sich
den Bereich. Der Kalender zeigt Tag, Woche oder Monat (FullCalendar), links
einen Monatsüberblick und die Kalender des Kontos zum Ein- und Ausblenden,
rechts die Details des gewählten Termins: Zeit, Ort, Serie, eigene Antwort,
Teilnehmende mit ihren Antworten, Räume, Erinnerung, Besprechungslink und
Beschreibung (abgesichert wie Mail-HTML).

### Termine schreiben

![Terminformular mit den Zeiten der Teilnehmenden und Vorschlägen](screenshots/attendees.png)

„Neuer Termin“ oder ein im Raster aufgezogener Zeitraum öffnet rechts das
Formular: Titel, Kalender, Beginn und Ende (ganztägig oder mit Uhrzeit),
Wiederholung, Ort, Teams-Besprechung, Teilnehmende (erforderlich und optional), Anzeigen als,
Erinnerung, Privat und Beschreibung (Editor wie bei Mails). Ändert sich der
Beginn, wandert das Ende mit. Eigene Termine lassen sich bearbeiten und
löschen; bei Serien fragt die App, ob die Änderung für diesen Termin oder
die ganze Serie gilt. Auf Einladungen anderer antwortet man mit Zusagen,
Mit Vorbehalt oder Absagen, mit Kommentar und wahlweise ohne Antwort an den
Organisator. Schließt sich das Formular mit ungespeicherten Eingaben (Esc,
Abbrechen, Klick auf einen anderen Termin), fragt die App nach; ein Wechsel
des Bereichs behält die Eingaben. Für Kontakte gilt dasselbe.

- **Ziehen (klassische Oberfläche):** Eigene Termine lassen sich im Raster
  verschieben, auch zwischen „Ganztägig“ und einer Uhrzeit, und an der
  Unterkante verlängern oder kürzen, in Schritten von 15 Minuten. Sind andere
  eingeladen oder Räume gebucht, fragt die App vorher und speichert erst nach
  der Zusage; bei Serien fragt sie, ob nur dieser Termin oder die ganze Serie
  gemeint ist. An einem anderen Tag betrifft es immer nur diesen Termin. Ohne
  Eingeladene steht danach „Rückgängig“ (Z) bereit, außer nach dem Ändern
  einer ganzen Serie (`src/app/features/classic/event-desk.ts`). Neben einem
  offenen „Termin bearbeiten“ ruht das Ziehen. Per Tastatur ändert man die
  Zeit über „Bearbeiten“.
- **Zeitzonen:** Beginn und Ende gehen als Ortszeit samt IANA-Zone der App
  (`Europe/Berlin`) an Graph, damit Serien bei der Zeitumstellung auf ihrer
  Uhrzeit bleiben. Die UTC-Zeiten für die lokale Kopie rechnet die
  Oberfläche aus (`src/app/features/calendar/calendar-time.ts`). Eine
  Uhrzeit, die es am Tag der Umstellung nicht gibt (2:30 Uhr), rückt nach
  hinten; eine doppelte gilt beim ersten Mal.
- **Neue Serien:** täglich, wöchentlich, monatlich oder jährlich, im Abstand von
  1 bis 99, wöchentlich auch an mehreren Wochentagen. Der Wochentag des ersten
  Termins gehört immer dazu, weil Graph die Serie mit ihm beginnt; Wochen zählen
  ab Montag. Eine Serie endet nie, an einem Tag oder nach 1 bis 999 Terminen.
- **Teams-Besprechung:** Der Schalter erscheint in Kalendern, für die Graph Teams
  als Anbieter nennt (`allowedOnlineMeetingProviders`), und braucht keine weitere
  Berechtigung. Den Link zum Beitreten legt Microsoft beim Speichern an. Bei
  Serien gilt der Schalter für die ganze Serie, und zurücknehmen lässt er sich
  über Graph nicht. Die Einwahl steht im Text des Termins; ohne sie wäre er keine
  Online-Besprechung mehr. Das Formular zeigt deshalb nur den eigenen Text, und
  vor dem Ändern liest der Kern den Text beim Anbieter und hängt die Einwahl
  wieder an (`src-tauri/src/meeting.rs`).
- **Zeiten der Teilnehmenden:** Sobald jemand eingeladen ist, fragt das Formular
  mit `POST /me/calendar/getSchedule`, wer wann belegt ist, das eigene Konto
  eingeschlossen. `Calendars.ReadWrite` reicht dafür. Je Person zeigt eine Zeile
  den Tag als Balken; passt die Zeit nicht allen, stehen bis zu drei andere
  darunter (werktags zwischen 8 und 18 Uhr in der eigenen Zeitzone, in den
  nächsten acht Tagen, Vorbehalte gelten als belegt). Arbeitszeiten und
  Zeitzonen der anderen berücksichtigen sie nicht. Geprüft wird bei Serien nur
  der eine Termin, und beim Ändern zählt der Termin selbst nicht mit. In der
  eigenen Zeile zählen auch Termine aus den anderen eigenen Konten; die liest
  Daylane lokal, Microsoft erfährt davon nichts. Was andere
  nicht freigeben, etwa außerhalb der Organisation, steht als „Zeiten nicht
  sichtbar“ da und nie als frei. Es geht nur online und nicht mit privaten
  Microsoft-Konten; speichern lässt sich der Termin trotzdem. Der Kern
  (`src-tauri/src/commands/availability.rs`) gibt nur Zeiten und Status weiter,
  keine Titel und Orte, und speichert nichts.
- **Serien ändern:** Ein geändertes Vorkommen wird beim Anbieter zur Ausnahme. Für
  die ganze Serie lassen sich Titel, Ort, Teilnehmende usw. sowie Uhrzeit
  und Dauer ändern, nicht der Tag und nicht die Wiederholung: Der Kern holt Beginn und Ende der
  Serienvorlage in der Zone der App und verschiebt sie. Vorkommen rechnet
  die App nicht selbst aus; bis der Abgleich sie bringt, sind lokal alle um
  dieselbe Zeit verschoben.
- **Allgemeine Outbox:** Jede Änderung wirkt sofort lokal und wartet in der
  Tabelle `pending_op`, bis Graph sie angenommen hat
  (`src-tauri/src/sync/pending.rs`), in der Reihenfolge, in der sie entstand.
  Neue Termine tragen lokal `local:<ID>`; Graph bekommt die ID als
  `transactionId`, sodass ein wiederholter Versuch nach verlorener Antwort
  keinen zweiten Termin anlegt. Ändern vor dem ersten Versuch fließt ins
  Anlegen ein, Löschen vor dem ersten Versuch braucht gar keinen Aufruf.
  Solange eine Änderung aussteht, überschreibt der Abgleich den Termin
  nicht. Offline warten Änderungen wie Mails (30 s bis 30 min, bei `429`
  laut `Retry-After`); lehnt Graph eine ab, steht sie über dem Kalender mit
  „Erneut versuchen“ und „Verwerfen“, und spätere Änderungen am selben Termin
  warten. Verwerfen gleicht den Kalender danach vollständig neu ab.
- Nur Kalender mit Schreibrecht nehmen neue Termine; Termine anderer lassen
  sich nur beantworten. An Erinnerungen meldet sich Daylane mit einer
  Benachrichtigung (siehe „Benachrichtigungen“).

Abgeglichen wird ein fester Zeitraum: vom Ersten des Monats drei Monate
zurück bis zum Ende der nächsten zwölf Monate (`src-tauri/src/sync/calendar.rs`).
Mit dem Monatswechsel verschiebt er sich. Graph löst Serien darin zu
einzelnen Vorkommen auf; nur für den [lokalen Kalender](#lokaler-kalender) rechnet die
App Wiederholungen selbst aus.
Zeiten kommen in UTC (`Prefer: outlook.timezone="UTC"`) und werden in der
Zeitzone des Systems angezeigt; ganztägige Termine bleiben auf ihren Tagen.

- **Standardkalender:** `calendarView/delta`. Der Delta-Link gilt nur für den
  Zeitraum, mit dem der Abgleich begann, und wird je Zeitraum gespeichert
  (`events:<Kalender>:<Monat>`). Verschiebt sich der Zeitraum, beginnt ein
  Vollabgleich, der alles außerhalb entfernt. Abgefragt wird jede Minute.
- **Weitere Kalender** (Geburtstage, Feiertage, abonnierte): Graph v1.0 kennt
  für sie kein Delta. Sie werden über `calendarView` vollständig geholt, im
  Hintergrund höchstens alle 15 Minuten, und bei „Abgleichen“ sofort. Ein
  freigegebener Kalender ohne Zugriff (403/404) hält die übrigen nicht auf.
- **Kalenderliste:** ebenfalls ohne Delta, vollständig im selben Takt.
  Verschwundene Kalender werden samt Terminen entfernt.

## Kontakte

Der Kontaktbereich (drittes Symbol in der Leiste) zeigt links die
Kontaktordner mit Anzahl, daneben die Liste (alle Kontakte oder die eines
Ordners) und rechts die Details: Mailadressen, Telefonnummern, Arbeit,
Webseite, Anschriften, Geburtstag, Kategorien und Notizen. Ein Klick auf eine
Mailadresse oder „Mail schreiben“ öffnet eine neue Mail an den Kontakt.
Daneben, bei wenig Platz darunter, stehen die nächsten gemeinsamen Termine und
die letzten Mails, je Konversation eine Zeile (`person_history`, über alle
Mailadressen des Kontakts); ein Klick öffnet sie in ihrem Bereich. Termine
ausgeblendeter Kalender fehlen.
Alles kommt aus der lokalen Datenbank und geht auch offline.

Beim Öffnen des Bereichs und über „Abgleichen“ wird sofort abgeglichen
(`sync_contacts`), im Hintergrund höchstens alle 15 Minuten, der erste eine
Minute nach dem Start (`src-tauri/src/sync/contacts.rs`).

- **Kontaktordner:** Graph nennt unter `/me/contactFolders` nur die Ordner im
  Standardordner „Kontakte“, nicht ihn selbst. Seine ID ergibt sich aus
  einem Kontakt darin (`/me/contacts?$top=1`), sonst aus dem übergeordneten
  Ordner der genannten. Die Liste kommt bei jedem Lauf vollständig;
  verschwundene Ordner werden samt Kontakten und Sync-Stand entfernt.
- **Kontakte:** `contactFolders/{id}/contacts/delta` je Ordner, Delta-Link
  unter `contacts:<Ordner>`. Bei `410` beginnt ein Neuabgleich, bei `429`
  gilt `Retry-After`. Anders als bei Mails unterscheidet der Parser ein
  fehlendes Feld (bleibt) von `null` (beim Anbieter geleert), damit
  gelöschte Telefonnummern oder Anschriften auch lokal verschwinden.
- **Suche:** Volltextindex `contact_search` (FTS5 mit Präfix-Index für
  Adressvorschläge) über Namen, Mailadressen, Firma, Abteilung, Position und
  Telefonnummern; Umlaute und Akzente zählen nicht (`Renee` findet `Renée`).
  Das Suchfeld über der Liste sucht 200 ms nach der letzten Eingabe im
  gewählten Ordner, jedes Wort auch als Wortanfang. Anschriften und Notizen
  stehen nicht im Index.
- **Name:** Anzeigename, sonst Vor-, zweiter und Nachname, „Speichern
  unter“, Firma oder die erste Mailadresse. Den Standardordner liefert Graph
  ohne Namen; die App nennt ihn „Kontakte“. Ein Geburtstag mit Jahr vor 1800
  gilt als „ohne Jahr“ (Outlook speichert dafür etwa 1604).

### Kontakte bearbeiten

„Neuer Kontakt“ (im gewählten Ordner, sonst im Standardordner) und
„Bearbeiten“ öffnen rechts das Formular: Name mit Titel und Anzeigename,
bis zu drei Mailadressen, Mobil, je zwei Nummern geschäftlich und privat
(mehr nimmt Exchange nicht), Firma, Abteilung, Position, Webseite, eine
geschäftliche und eine private Anschrift, Geburtstag und Notizen. Ein leerer
Anzeigename ergibt sich aus Vor-, zweitem und Nachnamen, sonst aus Firma
oder Mailadresse; entspricht er beim Bearbeiten schon dem Namen, folgt er
ihm weiter. Was das Formular nicht kennt (Spitzname, Kategorien, Büro,
weitere Anschrift usw.), bleibt beim Anbieter unverändert. „Löschen“ fragt
nach; der Kontakt landet beim Anbieter in „Gelöschte Elemente“.

- **Nur Änderungen:** Der Kern vergleicht die Eingabe mit dem gespeicherten
  Kontakt (`src-tauri/src/commands/contacts.rs`) und schickt nur geänderte
  Felder; geleerte gehen als `null`, geleerte Anschriften mit leeren Teilen.
  Eine Mailadresse behält ihren Namen, außer er war der alte Anzeigename.
- **Allgemeine Outbox:** Wie bei Terminen und Mail-Aktionen wirkt jede
  Änderung sofort lokal und wartet in `pending_op` (`entity` = `contact`),
  bis Graph sie angenommen hat (`src-tauri/src/sync/contact_ops.rs`). Neue
  Kontakte tragen lokal `local:<ID>`; Auswahl und Formular folgen ihnen zur
  ID beim Anbieter. Ändern vor dem ersten Versuch fließt ins Anlegen bzw. in
  die noch wartende Änderung ein, Löschen eines noch nicht angelegten
  Kontakts braucht keinen Aufruf.
- **Keine doppelten Kontakte:** Graph kennt bei Kontakten keine
  `transactionId`. Jeder neue Kontakt trägt deshalb dieselbe MAPI-Eigenschaft
  wie die Entwürfe der Outbox mit der ID der Änderung; ging die Antwort
  verloren, findet der nächste Versuch ihn darüber wieder.
- **Abgleich:** Solange eine Änderung aussteht, überschreibt der Abgleich
  den Kontakt nicht, und ein Vollabgleich entfernt keinen neuen Kontakt, den
  der Anbieter noch nicht kennt. Danach gilt der Kontakt, wie Graph ihn
  zurückgibt (bei Konflikten gewinnt die letzte Änderung); gibt es ihn
  nicht mehr (404), verschwindet er auch lokal.
- Ist der Standardordner noch unbekannt (Konto ohne Kontakte und
  Unterordner), geht der erste Kontakt an `/me/contacts`; seine Antwort
  verrät die ID des Standardordners.
- Offline warten Änderungen (30 s bis 30 min, bei `429` laut `Retry-After`);
  lehnt Graph eine ab, steht sie über der Liste mit „Erneut versuchen“ und
  „Verwerfen“. Verwerfen holt den Kontakt beim Anbieter neu;
  ohne Verbindung bleibt die Änderung stehen.

## Einstellungen

Das Regler-Symbol öffnet die Einstellungen: in der Zeitspur oben rechts, in der
klassischen Oberfläche in der Leiste links. Zu sehen ist immer ein Abschnitt,
die Leiste daneben wechselt zwischen ihnen. Jede Änderung
wirkt sofort; gespeichert wird in
`~/.config/io.github.BitShiftDev.daylane/settings.json` neben `config.json`,
damit Abmelden sie nicht löscht (`src-tauri/src/settings.rs`).

| Abschnitt | Was sich einstellen lässt |
| --- | --- |
| Konten | [Angemeldete Konten](#mehrere-konten), jedes einzeln abmelden (mit Rückfrage) oder erneut anmelden, weitere hinzufügen, auch mit eigener App-Registrierung oder [über IMAP](#mailkonten-über-imap); [geteilte Postfächer](#geteilte-postfächer) hinzufügen, entfernen und einstellen, was Daylane darin von selbst tut; [lokaler Kalender](#lokaler-kalender) eines IMAP-Kontos; eingeklappt unter „Technische Angaben“: Client-ID, Tenant, Vorschläge vom Anbieter und die Pfade der beiden Dateien |
| Allgemein | [Sprache](#sprache), Oberfläche (Zeitspur oder klassisch), Design (wie im System, hell, dunkel), [Dayli](#dayli) anzeigen, Bereich beim Start (zuletzt genutzter, Mail, Kalender, Kontakte) |
| Farben | [Eigene Farben](#eigene-farben) je Farbrolle, getrennt für hell und dunkel |
| Mail | Nach Konversationen gruppieren, ungelesene Mails beim Öffnen als gelesen markieren (geteilte Postfächer haben dafür einen eigenen Schalter), Bedenkzeit nach „Senden“, [Signaturen](#signaturen) und die Vorgaben des gezeigten Kontos; welche in einer Mail steht, lässt sich beim Schreiben wechseln |
| Abwesenheit | [Abwesenheitsnotiz](#abwesenheitsnotiz); liegt bei Microsoft, nicht in `settings.json` |
| Regeln | [Mail-Regeln](#mail-regeln) anlegen, ordnen, pausieren und löschen, Verlauf, vorhandene Mails aufräumen, sichern und laden; liegen in der Datenbank, nicht in `settings.json`. Dazu, ob Daylane Regeln vorschlägt |
| Kalender | Erster Tag der Woche, ab wann Tag und Woche gezeigt werden, Erinnerung neuer Termine und ganztägiger Termine |
| Benachrichtigungen | Neue Mails (aus geteilten Postfächern nur, wenn es dort eingeschaltet ist), Erinnerungen an Termine |
| Hintergrund | Abstand der Abrufe (eine Minute bis eine Stunde), bei geschlossenem Fenster weiterlaufen, Daylane beenden |

Daneben stehen in der Datei, was die Oberfläche sich merkt: zuletzt
genutzter Bereich, zuletzt gezeigtes Konto (`lastAccount`) und ob alle zusammen zu sehen waren
(`allAccounts`), Ansicht des Kalenders, ausgeblendete Kalender, ob die
Einführung weggeklickt ist, welche Konten der Abwesenheitsnotiz zugestimmt haben
(`autoReplyAccounts`) und die Spalten der klassischen Oberfläche
(`classic`: Breiten und ob die Seitenleiste ausgeblendet ist).

- Fehlende Felder bekommen ihre Vorgabe, unbekannte werden ignoriert, Werte
  außerhalb ihres Bereichs rückt der Kern zurecht (etwa Abrufe höchstens
  einmal pro Minute). Ist die Datei nicht lesbar, legt der Kern sie als
  `settings.json.bak` beiseite, beginnt mit Vorgaben und sagt das auf der
  Seite. Nur die [Sprache](#sprache) übernimmt er, soweit sie sich noch erkennen
  lässt.
- Gibt es noch keine Datei, übernimmt die Oberfläche einmalig, was sie sich
  bisher im `localStorage` gemerkt hat (Bereich, Gruppierung, Ansicht,
  ausgeblendete Kalender), speichert es und löscht die alten Schlüssel.
- Ein geänderter Abrufabstand gilt sofort: Die Wartezeit beginnt mit dem
  neuen Abstand von vorn.

![Zeitspur und offene Mails im dunklen Design](screenshots/mail-dark.png)

### Sprache

Daylane spricht Deutsch und Englisch. Zur Wahl stehen „Wie das System“, „Deutsch“
und „English“, unter Einstellungen → Allgemein und schon auf der Anmeldeseite oben
rechts. Die Wahl gilt für alle Konten auf dem Rechner, auch für Fehlermeldungen
und Benachrichtigungen, und steht als `general.language` in `settings.json`
(`system`, `de` oder `en`).

- **Neue Installationen** folgen dem System. Ist dessen Sprache nicht dabei, gilt
  Englisch.
- **Vorhandene Installationen** bleiben bei Deutsch, solange die Datei keine
  Sprache nennt. Das gilt auch, wenn sie beschädigt ist, aber noch erkennbar aus der
  Zeit vor der Sprachwahl stammt.
- **Nichts zu erkennen:** Ist die Datei leer, ganz am Anfang abgeschnitten oder ohne
  Leserechte, gilt die Sprache des Systems. Ob vorher Deutsch galt, weiß dann niemand
  mehr, und die Sprache seines Systems versteht jeder.
- **Wechseln:** Daylane speichert die Wahl, lädt die Oberfläche neu und öffnet
  wieder die Einstellungen. Abrufe und Anmeldungen laufen dabei weiter. Vorher fragt
  es nach, wenn ein Termin, ein Kontakt, eine Regel, die Abwesenheitsnotiz oder eine
  Mail noch nicht gespeichert ist, auch in einem anderen Bereich oder Konto. Eine
  offene Mail, die gespeichert ist, liegt danach bei den Entwürfen. Wartet im Browser
  gerade eine Anmeldung oder Zustimmung, lässt sich die Sprache erst danach wechseln.
- **Auf der Anmeldeseite** geht es nach dem Wechsel dort weiter. Eingaben unter „Mit
  eigener App-Registrierung anmelden“ bleiben stehen, ebenso der Hinweis, warum die
  letzte Anmeldung nicht durchging. Lässt sich die Wahl nicht speichern, steht der
  Grund darunter.
- **Datum und Uhrzeit** folgen auf Englisch der Region des Systems, wenn es selbst
  auf Englisch steht, sonst der britischen Form mit 24 Stunden. Das gilt auch in den
  Feldern für Datum und Uhrzeit.
- **Nicht übersetzt** wird, was aus dem Postfach kommt: Ordnernamen, Kategorien,
  eigene Namen von Regeln und Meldungen von Microsoft. Gespeicherte Fehler, etwa im
  Postausgang, behalten ihre Sprache bis zum nächsten Versuch. Druckdialog und
  Hinweise des Browsers an Pflichtfeldern folgen dem System.

### Dayli

![„Angekommen“ ohne offene Mails, darunter feiert Dayli](screenshots/arrived-empty.png)

Dayli, das [Maskottchen](maskottchen/README.md), steht dort, wo Daylane gerade nichts
anderes zu zeigen hat: in leeren Bereichen von Mail, Kontakten und Personen, in der
Einführung und auf der Anmeldeseite. Beim Lesen, Schreiben und Planen bleibt sie weg.

- **Schmuck:** Was sie zeigt, sagt der Text daneben; Screenreader übergehen sie.
- **Bewegung** endet nach vier Sekunden, nur beim Warten läuft sie weiter. Bittet das
  System um weniger Bewegung, steht sie still.
- **Ausschalten:** „Dayli anzeigen“ unter Einstellungen → Allgemein (`showMascot`), ab
  Werk an. Ausgeschaltet stehen in leeren Bereichen Symbole, und beim Warten auf
  Microsoft dreht sich ein Kreisel. Einführung und Tagesspur kommen dann ohne Bild
  aus. Die Wahl gilt sofort, für alle Konten und auch nach dem Abmelden.

### Eigene Farben

Unter „Farben“ bekommt jede Farbrolle ein Feld mit Farbwähler und Hex-Eingabe
(`#35245c`, auch ohne `#` oder kurz als `#abc`). Beide Oberflächen nutzen
dieselben Farben. Zuerst stehen die Hauptfarben da, der Rest unter
„Weitere Farben“.

- Hell und dunkel sind getrennt. Ein kleines Beispiel zeigt auch die Farben des
  Designs, das gerade nicht zu sehen ist.
- Der Farbwähler wirkt schon beim Ausprobieren, gespeichert wird die fertige Wahl.
- Jede Farbe lässt sich einzeln auf die Vorgabe zurücksetzen, ein Design auch im
  Ganzen, mit „Rückgängig“.
- Hat eine Schrift weniger als 4,5 : 1 Kontrast zu ihrer Fläche, warnt Daylane und
  bietet die Vorgabe für das Paar an. Die Warnung selbst steht immer in den
  Vorgaben, damit sie lesbar bleibt.
- Neue Rollen lassen sich nicht anlegen. Fest bleiben Kalenderfarben aus Outlook,
  der Himmel der Zeitspur, die Markenfläche der Anmeldeseite, im hellen
  Design Mails mit eigenen Farben und der Druck.

In `settings.json` stehen nur Abweichungen, etwa
`"colors": {"light": {"accent": "#0a6b52"}, "dark": {}}`. Der Kern verwirft
alles, was nicht `#rrggbb` ist.
- Client-ID, Tenant und `people` bleiben in `config.json` (siehe
  [betrieb.md](betrieb.md#konfiguration)); die Seite zeigt sie nur an.

### Titelleiste

Die Titelleiste zeichnet Daylane selbst (`src/app/features/window/title-bar.ts`), die des
Desktops ist aus (`decorations` in `tauri.conf.json`). Sie hat den Grund der Ansicht
darunter: `--bg` in der Zeitspur, `--ground` in der klassischen Oberfläche. Auf der
Anmeldeseite ist sie durchsichtig. Eigene Farben gelten dort also auch.

- **Bedienung:** Ziehen bewegt das Fenster, ein Doppelklick maximiert es, Ziehen am Rand
  ändert die Größe. Die Knöpfe stehen rechts, unabhängig von der Einstellung des Desktops.
  Schließen wirkt wie unter [Benachrichtigungen](#benachrichtigungen) („Weiterlaufen“)
  beschrieben.
- **Dialoge:** Auch wenn einer offen ist, lässt sich das Fenster bewegen und schließen.
- **Rahmen:** Eine Linie in `--line` trennt das Fenster von denen darunter. Maximiert
  entfällt sie.
- **Höhe:** `--title-bar` in `src/styles.css`. Popups, deren Höhe sich nach dem Fenster
  richtet, ziehen sie ab. Die Demo im Browser hat keine Titelleiste, dort ist sie 0.

### Klassische Oberfläche

![Kalenderwoche in der klassischen Oberfläche mit Seitenleiste und Monatsübersicht](screenshots/classic-calendar.png)

Leiste, Seitenleiste, Liste und Lesebereich stehen nebeneinander; den
gemeinsamen Aufbau von Mail, Kalender und Kontakten bestimmt
`src/app/features/classic/`.

- **Breiten:** Der Zwischenraum rechts neben einer Spalte ist der Griff. Ziehen
  oder ←/→ ändert die Breite, Pos1 und Ende gehen bis zur Grenze, ein
  Doppelklick stellt die Vorgabe her. Gespeichert wird beim Loslassen.
- **Seitenleiste:** Der oberste Knopf der Leiste oder Strg+B blendet sie aus.
  „Neu“ steht dann im Kopf der Liste bzw. des Kalenders, Postausgang und
  offene Änderungen über der Mailliste. Im Editor bleibt Strg+B „Fett“.
- **Enges Fenster:** Bleiben neben der Liste weniger als 480 Pixel, zeigt der
  Bereich entweder die Liste oder die Mail bzw. den Kontakt, mit einem Knopf
  zurück. Die Pfeiltasten bewegen dann nur den Fokus, Enter öffnet. Eine
  angefangene Mail bleibt offen und ist über der Liste erreichbar. Im Kalender
  liegen die Details über dem Raster.

- **Suchfeld:** Strg+K oder die Lupe in der Leiste öffnen das
  [Suchfeld für alles](#suchfeld-für-alles) als Dialog (`quick-find.ts`); Esc,
  Strg+K oder ein Klick daneben schließen ihn. Die Suchfelder über Mail- und
  Kontaktliste bleiben. Ein Kontakt öffnet sich in den Kontakten; wer keiner
  ist, führt zu allen Mails mit seiner Adresse. Im engen Fenster kommt die
  passende Spalte nach vorn (`onArrival` in `classic-navigator.ts`).

### Oberfläche „Zeitspur“

![Der Tag als Zeitspur, darunter die offenen Mails](screenshots/mail.png)

Daylane hat zwei Oberflächen: die Zeitspur und die klassische. Beide bleiben,
zeigen dieselben Daten und lassen sich unter „Allgemein“ jederzeit umschalten.
Ohne eigene Wahl gilt die Zeitspur, auch nach einem Update von 0.1.0; steht in
`settings.json` schon `"layout": "classic"`, bleibt es dabei. Die Zeitspur bringt eine Kopfzeile mit
Datum, Bereichen und einem Suchfeld für alles statt der Leiste links, eine
eigene Schrift, im Kalender die Zeitspur für Tag, Woche und Monat, in der Mail
„Angekommen“, Ordner und das Einplanen von Mails und statt der Kontakte die
Personen. Die Farben sind in beiden dieselben.

**Einstieg** (`lane-intro.ts`): Über „Angekommen“ steht beim ersten Mal in drei
Sätzen, wie die Zeitspur funktioniert, mit einem Knopf zurück zur klassischen
Oberfläche. Dayli winkt daneben. „Verstanden“ blendet den Einstieg dauerhaft aus
(`introSeen`).

**Suchfeld** (`lane-finder.ts`): das [Suchfeld für alles](#suchfeld-für-alles)
steht in der Kopfzeile. Auch `/` und Strg+E springen dorthin. Aktionen wirken auf
Treffer aus mehreren Ordnern zugleich.

**Zeitspur** (`src/app/features/lane/`): Der Tag liegt waagerecht über die ganze
Breite, gefärbt von Morgen bis Abend; die Woche stapelt sieben solche Spuren,
ein Klick auf den Tag öffnet ihn. Details und Formular sind die des klassischen
Kalenders und stehen am Tag unter der Spur, in Woche und Monat daneben.

- **Ausschnitt:** ab der eingestellten Stunde („Tag und Woche zeigen ab“) bis 19 Uhr,
  erweitert um frühere und spätere Termine und um die aktuelle Uhrzeit. In der
  Woche gilt er für alle Tage gemeinsam. Von einem Termin über Mitternacht
  zählt dafür nur sein Beginn bzw. sein Ende.
- **Gleichzeitige Termine** stehen untereinander, die Spur wächst mit. Bei
  Terminen bis 30 Minuten steht der Titel rechts neben dem Block, wenn dort
  frei ist, sonst senkrecht darin; der ganze Titel steht immer im Tooltip.
- **Ganztägig** heißt auch: ein mehrtägiger Termin mit Uhrzeit an den Tagen, die
  er ganz ausfüllt.
- **Aussehen:** Volle Blöcke belegen Zeit. Offene Einladungen (gestrichelt), als
  „frei“ eingetragene und abgesagte Termine haben hellen Grund und einen Rand.
  Kalenderfarben werden so weit abgedunkelt oder aufgehellt, bis die Schrift
  einen Kontrast von 4,5 : 1 hat (`lane-colors.ts`).
- **Anlegen:** einen freien Zeitraum mit der Maus aufziehen (Viertelstunden) oder
  „Neuer Termin“ bzw. `N`. Ein einfacher Klick legt nichts an. Alle Termine sind
  Knöpfe in zeitlicher Reihenfolge und mit Tab erreichbar.

**Monat** (`lane-month.ts`): Jeder Tag trägt oben eine schmale Spur von Morgen
bis Abend mit seinen Terminen, darunter stehen bis zu drei Termine und
eingeplante Mails; „+n weitere“ und die Zahl des Tages öffnen den Tag.

**Angekommen** ersetzt im Bereich Mail Ordnerleiste, Liste und Lesebereich.
Oben liegt der heutige Tag als flache Zeitspur (ein Klick auf einen Termin
öffnet ihn im Kalender), darunter stehen die Mails aus dem Posteingang, die
weder erledigt noch eingeplant sind. „Ordner“ öffnet die Ordneransicht.

- **Beginn:** Beim ersten Öffnen reicht die Ansicht sieben Tage zurück. Dieser
  Zeitpunkt bleibt danach fest, damit nichts Unerledigtes von selbst
  verschwindet; Älteres steht im Posteingang (`account.arrived_since`).
- **Alles erledigt:** Ist nichts mehr offen oder hat alles seinen Platz auf der
  Zeitspur, feiert [Dayli](#dayli), aber erst, wenn der Abruf für alle gezeigten
  Konten geklappt hat.
- **Zwei Gruppen:** „Von Menschen“ groß links, „Automatisch“ klein rechts. Es
  entscheidet eine Regel anhand der Absenderadresse (`src-tauri/src/senders.rs`). Der
  Pfeil an der Zeile oder „Absender zu …“ sortiert einen Absender um, auch für
  künftige Mails (Tabelle `sender_group`, nur lokal).
- **Erledigt** (`E`) archiviert. Ohne Archivordner fragt Daylane einmal nach
  einem Zielordner und merkt ihn sich (`account.done_folder_id`).
- **Rückgängig** (`Z`) nimmt die letzte Aktion zurück, bis die nächste folgt oder
  eine Mail geöffnet wird. Zurückgesetzt werden genau die Mails, die sich
  geändert hatten. Ein Versand lässt sich nur in der
  [Bedenkzeit](#bedenkzeit-und-später-senden) zurücknehmen.
- **Lesen:** Eine geöffnete Mail nimmt den Platz beider Gruppen ein, die Antwort
  steht unter dem Verlauf. „Senden und erledigen“ (Strg+Enter) räumt die
  beantwortete Mail gleich weg, „Nur senden“ lässt sie liegen. Nach „Erledigt“
  geht es zurück zur Liste, Esc schließt die Mail.
- **Mehrere auswählen:** Kästchen, Strg- oder Umschalt+Klick, Leertaste und
  Umschalt+Pfeil, auch über beide Gruppen hinweg. Ohne offene Mail und ohne
  Auswahl gelten die Kürzel der Zeile mit dem Fokus.

**Ordner** (`lane-folder.ts`): links alle Ordner, rechts der Inhalt des gewählten
in Schritten von 100 Zeilen; „Angekommen“ führt zurück. Lesen, Auswählen,
Kürzel und „Rückgängig“ sind dieselben wie in „Angekommen“. In „Gelöschte
Elemente“ löscht Entf endgültig, deshalb erst nach einer Rückfrage und ohne
„Rückgängig“. Entwürfe öffnen sich zum Weiterschreiben. Einplanen lassen sich
nur Mails aus dem Posteingang.

**Mails einplanen:** Eine Mail bekommt einen Platz im Tag, verschwindet aus
„Angekommen“ und hängt als Zettel unter den Terminen, im Kalender auch in Tag
und Woche (dort als Symbol). Ein Klick auf den Zettel öffnet sie.

- **Lücken:** Neben der offenen Mail stehen bis zu vier Vorschläge, höchstens drei
  für heute, zwischen 8 und 18 Uhr („Heute, 12:00, nach „Kundentermin“, 1 Std.
  frei“). Klick oder `1` bis `4` legt die Mail dorthin, „Andere Zeit“ nimmt jede
  spätere Uhrzeit. Betrachtet werden acht Tage ohne Wochenenden; belegt sind
  Termine der eingeblendeten Kalender aus allen eigenen Konten, außer abgesagten, abgelehnten und als
  „frei“ oder „arbeitet an anderem Ort“ eingetragenen. Ein ganztägiger Termin,
  der als belegt gilt, sperrt seinen Tag. Eingeplante Mails belegen eine
  Viertelstunde (`free-slots.ts`).
- **Ziehen:** Zeilen aus „Angekommen“ lassen sich auf die Spur ziehen, Zettel auf
  eine andere Zeit oder in der Woche auf einen anderen Tag, in Viertelstunden
  und nicht vor jetzt.
- **Zurück:** „Rückgängig“ (`Z`) oder „Zurück zu „Angekommen““. Von selbst kommt
  eine Mail zurück, wenn ihr Tag vorbei ist oder in der Konversation etwas
  Neues ankommt.
- **Speichern:** Die Uhrzeit liegt nur lokal (Tabelle `mail_plan`). Beim Anbieter
  wird die Mail gekennzeichnet, damit man sie auch in Outlook wiederfindet.
  Archivieren, Löschen, Verschieben und Zurücklegen nehmen Platz und
  Kennzeichnung wieder weg; eine von Hand gesetzte Kennzeichnung bleibt.
- **Freie Zeiten einfügen** schreibt in eine Antwort bis zu zwei freie Zeiten mit
  Datum, je mindestens 30 Minuten lang und frühestens in einer Stunde.

![Mails und Termine mit einer Person](screenshots/people.png)

**Personen** ersetzt den Bereich Kontakte: ein Verzeichnis zum Filtern und je
Person eine Seite. Auch ein Klick auf einen Namen in einer Mail öffnet sie;
„Zurück“ oder Esc führt dorthin zurück, wo man war.

- **Offen:** Konversationen mit der Person, die im Posteingang noch unerledigt
  oder eingeplant sind. **Kommt:** gemeinsame Termine. **Bisher:** alles andere,
  das Neueste zuerst (`person-sections.ts`).
- Als gemeinsam gilt eine Mail von oder an die Person und ein Termin, zu dem sie
  einlädt oder eingeladen ist, über jede ihrer Adressen. Der Kern liest das aus
  der lokalen Datenbank (`person_history`); beim Anbieter fragt er nichts ab
  und speichert nichts dazu.
- **Kontakt:** Daten, Bearbeiten und Löschen stehen rechts daneben. Wer noch
  kein Kontakt ist, lässt sich mit Name und Adresse aus der Mail anlegen.

Für alle Teile gilt:

- Schriftgröße und Formen stehen in `src/lane-theme.css` und gelten nur mit
  `data-layout="lane"` an der Seite. Die Farben sind in beiden Oberflächen
  gleich und stehen als [Farbrollen](entwicklung.md#farben) in `src/colors.css`.
- Die Schrift Schibsted Grotesk (SIL Open Font License 1.1) liegt unter
  `src/assets/fonts/` und wird mitgeliefert, nicht aus dem Netz geladen. Google Sans
  (gleiche Lizenz) liegt daneben, nur für den Anmeldeknopf von Google.

## Benachrichtigungen

Meldungen zeigt der Rust-Kern direkt über `org.freedesktop.Notifications` auf
dem Sitzungsbus (`src-tauri/src/notify/`), ohne Notification-Plugin: Nur so
kommt ein Klick auf die Meldung zurück. Ein Klick holt das Fenster nach vorn
und öffnet die Mail, den Posteingang oder den Termin. Mit mehreren Konten nennt
jede Meldung ihres, und der Klick schaltet dorthin um. Das Aktivierungstoken des
Servers geht an GTK, damit Wayland das Fenster nach vorn lässt. Fehlt der
Dienst, bleiben Meldungen stumm, und die Konsole sagt das einmal.

- **Neue Mails:** Nur Mails, die ein Abgleich neu in den Posteingang
  eingefügt hat und die dann noch ungelesen sind, nie beim ersten Abgleich
  oder einem Neuabgleich nach `410`. Nur ohne Fensterfokus (also auch bei
  verstecktem oder minimiertem Fenster). Bis drei Mails je eine Meldung mit
  Absender, Betreff und Vorschau, ab vier eine Sammelmeldung („5 neue Mails,
  von Anna, Ben, Carla und 2 weiteren“). Texte aus Mails werden maskiert,
  falls der Server Markup kennt.
- **Erinnerungen:** Ein Takt alle 30 Sekunden sieht in der Datenbank nach
  Terminen mit fälliger Erinnerung (`start - reminder_minutes`), auch offline.
  Verpasste der letzten 15 Minuten werden nachgeholt, ältere nicht. Ganztägige
  Termine zählen ab Mitternacht in der Zeitzone des Systems. Abgesagte und
  selbst abgelehnte Termine erinnern nicht. Gemeldete stehen in
  `reminder_notified`, mit dem Beginn im Schlüssel: Ein verschobener Termin
  erinnert neu. Die Meldung sagt, wann es losgeht („Beginnt in 15 Minuten ·
  10:00–10:30“) und wo. Auf Englisch folgen Uhrzeit und Datum der Region des
  Systems, wie in der Oberfläche.
- **Ein Fenster:** Ein zweiter Start (`tauri-plugin-single-instance`) holt nur
  das laufende Fenster nach vorn.
- **Weiterlaufen:** Mit „Bei geschlossenem Fenster weiterlaufen“ versteckt
  Schließen das Fenster nur; Abruf, Meldungen und Erinnerungen laufen weiter.
  Zurück kommt es über einen zweiten Start oder einen Klick auf eine Meldung,
  beendet wird über „Daylane beenden“ in den Einstellungen. Ein Symbol im
  Infobereich gibt es nicht (GNOME zeigt solche nur mit Erweiterung).

## Suche

Das Suchfeld über der Mailliste (in der Zeitspur „Alle Mails mit …“ im
gemeinsamen Suchfeld) sucht in allen Ordnern, 300 ms nach der
letzten Eingabe. Zuerst lokal: Ein Volltextindex (SQLite FTS5, Tabelle
`message_search`) enthält Betreff, Absender, Empfänger, Vorschau und den Text
aller gespeicherten Mails; jedes Wort muss vorkommen, auch als Wortanfang,
Umlaute und Akzente zählen nicht (`Kramer` findet `Krämer`). Trigger halten den
Index bei jedem Abgleich aktuell. Gleichzeitig fragt die Suche den Anbieter
(`$search`, bis zu 50 Treffer), der das ganze Postfach samt aller Texte kennt.
Seine Treffer werden gespeichert und mit den lokalen zusammengeführt. Offline
bleibt es bei den lokalen Treffern, und die Liste sagt das. Jeder Treffer
zeigt seinen Ordner; Escape oder ein Ordnerwechsel beendet die Suche.

### Suchfeld für alles

![Suchfeld über der klassischen Oberfläche mit Ordnern, Personen und Mails](screenshots/classic-search.png)

Strg+K öffnet in beiden Oberflächen dasselbe Suchfeld
(`src/app/features/finder/`). Es findet Ordner, Befehle, Personen und Mails; ohne
Eingabe zeigt es alle Befehle und Ordner. ↑/↓ wählen, Enter öffnet, Esc verwirft
die Eingabe und führt zurück. Wohin ein Treffer führt, legt jede Oberfläche
selbst fest (`FinderTargets`).

- Beim Tippen sucht es nur lokal, 150 ms nach der letzten Eingabe: Mails im
  Volltextindex, Personen wie bei den Adressvorschlägen.
- „Alle Mails mit „…““ zeigt alle Treffer und fragt auch den Anbieter. Jeder
  Treffer nennt seinen Ordner; Esc oder „Suche beenden“ schließt sie.
- Eine Mail öffnet sich in ihrem Ordner. Reicht dessen geladene Liste nicht so
  weit zurück, öffnet sie sich als Treffer.

## Tastenkürzel

`?` oder das Tastatur-Symbol unten in der Leiste zeigt alle Kürzel, die des
offenen Bereichs gleich nach „Allgemein“. Die Belegung folgt Outlook im Web,
dazu die Strg-Varianten aus Outlook für Windows:

| Bereich | Kürzel |
| --- | --- |
| Allgemein | Strg+1 bis Strg+4 Mail, Kalender, Kontakte bzw. Personen, Einstellungen, Strg+K Suchfeld für alles |
| Mail | N/Strg+N neu, R/Strg+R antworten, Umschalt+R/Strg+Umschalt+R allen antworten, Umschalt+F/Strg+F weiterleiten, Q gelesen, U/Strg+U ungelesen, Einfg kennzeichnen, E archivieren, Entf löschen, V verschieben, Strg+P drucken, Strg+. und Strg+, nächste und vorige Mail, Esc Auswahl aufheben (Zeitspur: auch zurück zur Liste), Z rückgängig, 1 bis 4 auf einen Vorschlag legen (nur Zeitspur), / oder Strg+E suchen, F9 abrufen |
| Mailliste (Fokus in der Liste) | ↑/↓, Pos1, Ende; mit Umschalt die Auswahl erweitern; Enter öffnen; Leertaste zur Auswahl dazu oder heraus; Strg+A alle |
| Kalender | N/Strg+N neuer Termin, T heute, D, W, M bzw. Strg+Alt+1, 3, 4 Tag, Woche, Monat, ←/→ oder Bild ↑/↓ blättern (in der Monatsübersicht: Tag bzw. Monat wechseln), Esc Details schließen, Z Verschieben rückgängig (nur klassisch), F9 abgleichen |
| Kontakte | N/Strg+N neu, ↑/↓ in der Liste, / oder Strg+E suchen, Esc Seite der Person schließen (nur Zeitspur), F9 abgleichen |

- **Wo sie wirken:** Ohne Strg (und außer F-Tasten) nicht in Eingabefeldern,
  Auswahllisten und im Editor; dort gehören Buchstaben und Pfeile dem Text.
  Was ein Feld selbst behandelt (Enter in den Vorschlägen, Esc in der Suche),
  bleibt dort. Strg+Q ist nicht belegt, weil es unter Linux beendet.
- **Aufbau:** `ShortcutService` (`src/app/shared/shortcuts/`) hört am
  Dokument und an jedem Mail-iframe (nach einem Klick in den Text liegt der
  Fokus dort). Das Register `SHORTCUTS` nennt Tasten und Beschriftung; die
  Komponenten melden mit `registerShortcuts` an, was sie gerade können, und
  der zuletzt angemeldete Handler gewinnt (Werkzeugleiste vor Mailansicht).
  Gibt er `false` zurück, bleibt die Taste beim nächsten bzw. beim Browser.
  Knöpfe mit Kürzel tragen es in `aria-keyshortcuts` und im Tooltip.
- **Vorsicht:** Antworten per Taste gilt der neuesten Mail der Konversation
  und nur, solange kein Formular offen ist. N verdrängt kein offenes
  Termin- oder Kontaktformular. Esc schließt ein Formular nur aus dem
  Formular heraus.

## Anzeige von Mails

Mail-HTML ist fremder Inhalt und wird dreifach abgesichert:

- DOMPurify entfernt Skripte, Ereignis-Attribute, Formulare, Frames und
  alles, was nachlädt (`src/app/features/mail/mail-html.ts`).
- Angezeigt wird in einem iframe mit `sandbox="allow-same-origin"`, also ohne
  Skripte, Formulare, Popups und Navigation. `allow-same-origin` dient nur dazu,
  Klicks auf Links abzufangen.
- Das Mail-Dokument hat eine eigene Content Security Policy
  (`default-src 'none'`). Externe Bilder lädt es erst nach Klick auf
  „Bilder laden“, und nur über https.
- Bilder, die an der Mail hängen (`cid:`), holt der Kern beim Anbieter
  (`message_inline_images`, höchstens 10 MB je Bild) und setzt sie als
  `data:`-Adresse ein; der Absender erfährt davon nichts.

Links öffnet das Kommando `open_link` im Systembrowser, aber nur für `http`,
`https` und `mailto`.

Mails ohne eigene Farben erscheinen in den Farben der App, reiner Text immer.
Setzt eine Mail selbst Text- oder Hintergrundfarben (im `style`, in einem
Stylesheet, über `bgcolor`, `<font color>` oder Attribute am `<body>`), steht sie
im hellen Design auf Weiß, denn ihre Farben wären auf anderem Grund oft
unlesbar. Bringt sie einen eigenen dunklen Stil mit (`prefers-color-scheme`,
`light-dark()`, `color-scheme`), gilt trotzdem ihre helle Fassung, egal wie System
und Daylane eingestellt sind, auch beim Drucken
(`src/app/features/mail/mail-light.ts`).

Im dunklen Design erscheint jede Mail dunkel, auch die Beschreibung eines Termins.
Eigene Farben passt Daylane dafür an (`src/app/features/mail/mail-dark.ts`, die
Rechnung in `mail-dark-colors.ts`):

| In der Mail | Im dunklen Design |
| --- | --- |
| Weißer Hintergrund | Grund der App |
| Andere helle Hintergründe | gleicher Farbton, dunkel; je grauer, desto weiter vom Grund der App entfernt |
| Dunkle und kräftige Hintergründe, etwa ein farbiger Kopf oder Knopf | bleiben |
| Schwarze und graue Schrift | Schrift der App, graue etwas gedämpfter |
| Farbige Schrift | gleicher Farbton, heller |
| Links ohne eigene Farbe | Akzent der App |
| Schrift, die auf ihrem Grund schon lesbar ist | bleibt |
| Helle Rahmen | dunkler; schwarze werden grau, damit man sie noch sieht |
| Bilder, Hintergrundbilder und Verläufe | bleiben, samt der Schrift darauf |

- Jede Schrift hat danach mindestens 4,5 : 1 Kontrast zu der Fläche, auf der sie
  steht. Auf einer kräftigen Fläche kann Schrift deshalb dunkel werden, wenn sie
  dort schon im Original schlecht zu lesen war, etwa Weiß auf hellem Grün.
- Was im Original nicht zu sehen ist, bleibt versteckt, etwa die Vorschauzeile
  vieler Newsletter in Weiß auf Weiß.
- Ist ein Hintergrundbild blockiert, zählt die Farbe darunter.
- Der Knopf oben rechts im Mailtext („Mailtext hell anzeigen“) zeigt das
  unveränderte Original auf Weiß, etwa wenn ein dunkles Logo verschwindet. Er gilt
  nur für diese Mail; die nächste beginnt wieder dunkel.
- Geändert wird nur die Anzeige. Antworten, Weiterleiten, Drucken und PDF nehmen
  die Mail, wie sie kam.

### Drucken und als PDF sichern

„Drucken“ öffnet den Druckdialog des Systems, „PDF“ sichert die Mail ohne
Rückfrage im Download-Ordner, etwa als `2026-12-08 Rechnung Dezember.pdf`. In der
klassischen Oberfläche steht beides für die neueste Mail unter „Mehr“, sonst über
der Mail. Gedruckt wird immer eine Mail, nicht der ganze Verlauf.

- Auf dem Blatt stehen Betreff, Absender, Empfänger, Datum und die Namen der
  Anhänge, darunter die Mail, immer hell (`src/app/features/mail/mail-print.ts`).
  Die Anhänge selbst sind nicht dabei.
- Die Mail wird bereinigt wie für die Anzeige. Ihre Stile gelten nur für sie und
  können den Kopf nicht verändern oder verdecken. Externe Bilder stehen nur auf
  dem Blatt, wenn sie für diese Mail schon geladen sind.
- Der Kern druckt aus einer unsichtbaren WebView ohne Skripte, die keinen Links
  folgt (`src-tauri/src/print.rs`). Laden Bilder länger als 20 Sekunden, druckt er
  ohne sie. Das PDF entsteht im Datenordner und kommt von dort in den
  Download-Ordner.
- Die WebView ist so breit wie die nutzbare Fläche auf A4 (680 Pixel). Newsletter mit
  eigenen Regeln für schmale Bildschirme stehen damit in der breiten Fassung auf dem Blatt.
- Offline geht das für jede Mail, deren Text schon geladen ist.

## Bedienung mit Tastatur und Screenreader

- Rückfragen und Zwischenschritte (endgültig löschen, Kontakt oder Termin
  löschen, „Nur diesen Termin oder die Serie?“, Antwort auf eine Einladung,
  Abmelden) bekommen beim Öffnen den Fokus; Abbrechen gibt ihn an den
  auslösenden Knopf zurück (Direktive `dlStep` in
  `src/app/shared/step-focus.ts`).
- Verschwindet das Element mit dem Fokus, etwa nach Archivieren, Löschen,
  Verschieben oder dem Schließen eines Formulars, kehrt der Fokus in die
  Liste zurück: auf die gewählte Mail bzw. den gewählten Kontakt, im
  Kalender auf den gewählten Termin oder dorthin, von wo aus geöffnet wurde.
  Ist nichts mehr gewählt, steht er auf der Überschrift der Liste bzw. des
  Zeitraums (`rescueFocus` in `src/app/shared/focus-rescue.ts`).
- Die Mailliste ist eine Listbox mit Mehrfachauswahl (`role="listbox"`,
  `aria-multiselectable`, benannt nach dem Ordner bzw. der Suche). Jede Zeile
  ist eine Option mit `aria-selected`: ausgewählt ist die offene Zeile oder,
  bei mehreren, die Mehrfachauswahl. Weil Virtual Scroll nur den sichtbaren
  Ausschnitt rendert, sagen `aria-setsize` und `aria-posinset`, die wievielte
  von wie vielen eine Zeile ist. Tab erreicht genau eine Zeile, die zuletzt
  fokussierte bzw. offene; liegt sie außerhalb des gerenderten Ausschnitts,
  dessen erste. Die Rollen stehen von Hand: `ngListbox` aus `@angular/aria`
  kennt nur gerenderte Optionen und nähme Zeilen aus der Auswahl, sobald
  Virtual Scroll sie aus dem DOM nimmt.
- Leere Listen und Bereiche sagen, was fehlt und was man tun kann
  (`<dl-empty-state>`), etwa „Keine Mails im Posteingang“ oder „Keine
  Treffer“ mit einem Hinweis zur Suche.

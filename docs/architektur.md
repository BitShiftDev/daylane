# Architektur

Daylane ist eine Desktop-App aus zwei Teilen: einer Angular-Oberfläche in
einer WebView (WebKitGTK) und einem Rust-Kern (Tauri 2). Nur der Rust-Kern
spricht mit dem Netz, der Datenbank und dem Schlüsselbund. Die Oberfläche
erreicht ihn ausschließlich über benannte IPC-Kommandos. Einen eigenen Server
gibt es nicht.

## Überblick

```mermaid
flowchart LR
  subgraph Rechner des Benutzers
    subgraph App[Daylane-Prozess]
      UI[Angular-Oberfläche<br/>WebView, CSP, keine Netzrechte]
      Core[Rust-Kern<br/>commands · background · accounts<br/>sync · provider · graph · google<br/>auth · imap · smtp · db · notify]
      UI -- IPC-Kommandos<br/>nur freigegebene --> Core
      Core -- Ereignisse --> UI
    end
    DB[(SQLCipher<br/>daylane.sqlite, verschlüsselt)]
    KR[Schlüsselbund<br/>Secret Service]
    NT[Benachrichtigungsdienst<br/>D-Bus]
    BR[Systembrowser]
    LB[Loopback 127.0.0.1/::1<br/>nur während der Anmeldung]
    Core --> DB
    Core --> KR
    Core --> NT
    Core -- öffnet Anmeldeseite --> BR
    BR -- Redirect mit Code --> LB --> Core
  end
  subgraph Mailanbieter
    MAIL[Mailserver<br/>IMAP, SMTP]
    AUTO[Domain der Adresse<br/>autoconfig, nur beim Hinzufügen]
  end
  subgraph Microsoft
    ENTRA[Entra ID<br/>login.microsoftonline.com]
    GRAPH[Microsoft Graph<br/>graph.microsoft.com]
  end
  subgraph Google[Google, nur wenn eingerichtet]
    GAUTH[Anmeldung<br/>accounts.google.com, oauth2.googleapis.com]
    GINFO[Profil<br/>openidconnect.googleapis.com]
  end
  BR -- Anmeldung, MFA --> ENTRA
  BR -- Anmeldung --> GAUTH
  Core -- Token-Tausch, HTTPS --> ENTRA
  Core -- REST, HTTPS, Bearer-Token --> GRAPH
  Core -- Token-Tausch, HTTPS --> GAUTH
  Core -- HTTPS, Bearer-Token --> GINFO
  Core -- TLS, Passwort --> MAIL
  Core -- HTTPS --> AUTO
```

## Komponenten

| Komponente | Ort im Code | Aufgabe |
| --- | --- | --- |
| Oberfläche | `src/app/features/{mail,calendar,contacts,account,settings,workspace,lane,classic,rules}` | Darstellung, Formulare, Editor (Tiptap), Kalender (FullCalendar). Hält keine Tokens und ruft kein Netz auf. |
| Mail-Anzeige | `src/app/features/mail/mail-html.ts`, `mail-body.ts` | Bereinigt fremdes HTML (DOMPurify) und zeigt es in einem iframe ohne Skripte; im dunklen Design umgefärbt (`mail-dark.ts`) |
| IPC-Kommandos | `src-tauri/src/commands/`, freigegeben in `src-tauri/capabilities/default.json` | Einzige Schnittstelle zwischen Oberfläche und Kern; prüft Eingaben und reicht weiter |
| Zustand und Konten | `src-tauri/src/app_state.rs`, `src-tauri/src/accounts/` | Führt die angemeldeten Konten samt Sitzung, Sperren und Fähigkeiten |
| Hintergrundabruf | `src-tauri/src/background/` | Wann abgeglichen, gesendet und gemeldet wird, je Konto |
| Anbieter | `src-tauri/src/provider/` | Schnittstelle für Mail, Kalender, Kontakte und Abwesenheitsnotiz; Fehlerarten und Fähigkeiten, ohne HTTP |
| Anmeldung | `src-tauri/src/auth/` | OAuth 2.0 mit PKCE, Loopback-Empfänger, Token-Erneuerung, Schlüsselbund |
| Graph-Client | `src-tauri/src/graph/` | Anbieter Microsoft: HTTP-Aufrufe an Graph, Parser, Wiederholung bei `429`/Offline; übersetzt Statuscodes in die Fehlerarten von `provider` |
| Google-Client | `src-tauri/src/google/` | Anbieter Google: Sitzung, Profil und die Mails von Gmail samt Texten, Anhängen, Suche und Änderungen an Mails und Labels; speichert auch Entwürfe und sendet |
| IMAP-Postfächer | `src-tauri/src/imap/` | Verschlüsselte Verbindung zu Mailservern; liest, sucht, verschiebt und löscht Mails, verwaltet Ordner, legt gesendete Mails und Entwürfe ab |
| Eigene Mails | `src-tauri/src/compose/` | Baut aus einem Eintrag der Outbox eine fertige Mail nach MIME, mit Zitat, Verweisen und Anhängen der Bezugsmail; liest Entwürfe aus dem Postfach für den Editor |
| Senden über SMTP | `src-tauri/src/smtp/` | Verschlüsselte Verbindung zum Server, über den ein IMAP-Konto sendet; übergibt ihm fertige Mails |
| Serversuche | `src-tauri/src/mail_servers/` | Findet zu einer Mailadresse die Server zum Lesen (IMAP) und Senden (SMTP): eingebaute Liste, dann die Angaben unter der Domain des Anbieters |
| Abgleich | `src-tauri/src/sync/` | Delta-Abgleich von Mails, Kalendern, Kontakten; Outbox für eigene Änderungen; wendet Mail-Regeln auf neue Mails an |
| Lokaler Kalender | `src-tauri/src/local_calendar/` | Kalender eines IMAP-Kontos ohne Anbieter: speichert Termine und rechnet Serien aus |
| Mail-Regeln | `src-tauri/src/rules.rs` | Bedingungen und Aktionen, reine Auswertung ohne Datenbank und Netz |
| Regeln als Datei | `src-tauri/src/rule_file.rs` | Format zum Sichern und Laden, Ordner als Pfad |
| Absender | `src-tauri/src/senders.rs` | Mensch oder automatisch, anhand der Adresse; für „Angekommen“ und Mail-Regeln |
| Datenbank | `src-tauri/src/db/`, `src-tauri/migrations/` | SQLCipher (verschlüsseltes SQLite) mit WAL, Volltextindex (FTS5), Migrationen beim Start |
| Benachrichtigungen | `src-tauri/src/notify/` | Neue Mails und Terminerinnerungen über D-Bus |
| Drucken | `src/app/features/mail/mail-print.ts`, `src-tauri/src/print.rs` | Baut das Dokument zu einer Mail und druckt es mit WebKitGTK auf Papier oder als PDF |
| Texte und Sprache | `src/app/texts/`, `src-tauri/src/texts/`, `src-tauri/src/language.rs` | Alle Texte je Sprache; der Kern bestimmt die Sprache, die Oberfläche fragt ihn vor dem Laden der App |
| Einstellungen | `src-tauri/src/settings.rs`, `src-tauri/src/auth/config.rs` | `settings.json` und `config.json` |

## Datenflüsse

**Anmeldung.** Der Kern öffnet einen Empfänger auf `127.0.0.1` (und `::1`)
mit zufälligem Port, erzeugt `state` und PKCE-Verifier und öffnet die
Anmeldeseite von Entra im Systembrowser. Benutzer melden sich dort an, samt
MFA und bedingtem Zugriff. Entra leitet mit einem Code auf den Empfänger
zurück; nur eine Anfrage mit passendem `state` wird angenommen. Der Kern
tauscht den Code mit dem Verifier gegen Tokens. Das Refresh-Token kommt in
den Schlüsselbund, das Access-Token bleibt im Speicher. Der Empfänger
schließt danach, spätestens nach fünf Minuten.

Diesen Ablauf teilen sich Microsoft und Google. Was je Anbieter anders ist, liegt hinter
`auth::AuthProvider`: Adressen, Client-ID, Berechtigungen, Profil und was ein Fehler
bedeutet. Google bekommt als Rückleitung `127.0.0.1` statt `localhost` und auf Wunsch ein
Client-Secret, das Google bei Desktop-Apps selbst nicht als geheim behandelt. Alle
Berechtigungen fragt Daylane dort auf einmal ab. Welche davon erteilt sind, steht am Konto;
ohne Gmail kommt keines zustande.

Beide sind unabhängig voneinander eingerichtet: Fehlt die Client-ID des einen, geht der
andere trotzdem. Was möglich ist, sagt `auth_status` der Oberfläche (`configured`,
`googleConfigured` und je ein Grund, warum es nicht geht). Ohne Einrichtung ist von Google
nichts zu sehen. Bei wem sich jemand anmeldet, steht in `SignInRequest.provider`; danach
richten sich die Texte beim Warten und nach einem Fehler. Hilfe zur Freigabe durch die IT
gibt es nur bei Microsoft. Eine Sperre durch die Organisation zeigt Google womöglich nur auf
der eigenen Seite. Daylane wartet dann, bis jemand abbricht oder die Zeit um ist.

Ein IMAP-Konto meldet sich mit Adresse und Passwort an, in einem Fenster der App
(`features/account/mail-sign-in.ts`). Der Kern probiert das Passwort an beiden Servern aus,
dem zum Lesen und dem zum Senden, bevor er sich etwas merkt; danach steht es nur im
Schlüsselbund, unter der ID des Kontos. Die Server kennt er bei verbreiteten Anbietern selbst. Sonst fragt er über HTTPS unter der
Domain der Adresse (`autoconfig.…` und `/.well-known/autoconfig/…`), nirgends sonst: Eine
zentrale Datenbank erführe die Domain jedes Kontos. Findet sich nichts, trägt man sie von
Hand ein. Lehnt der Server das Passwort später ab, gilt die Anmeldung als abgelaufen, und
dasselbe Fenster fragt nach dem neuen. Wie jemand als Absender heißt, weiß ein Mailserver
nicht; danach fragt das Fenster beim Hinzufügen (`account.display_name`).

**Konten.** Der Kern führt jedes angemeldete Konto für sich: eigene
Sitzung, eigener Abgleich, eigene Sperren (`src-tauri/src/accounts/`). Ist eines
offline oder seine Anmeldung abgelaufen, laufen die anderen weiter. Ein „aktives
Konto“ kennt er nicht. Jedes Kommando zu Postfachdaten nennt in `accountId` sein
Konto, jedes Ereignis und jede Benachrichtigung ebenso; so trifft eine Aktion
nie das falsche, auch wenn die Oberfläche inzwischen ein anderes zeigt. Welches
sie zeigt, steht in `SessionStore`, und `onAccountEvent` überhört Ereignisse
der übrigen. Für alle auf einmal hören nur der Umschalter (Ungelesenes,
abgelaufene Anmeldungen: `AccountOverview`) und der Klick auf eine
Benachrichtigung (`onAnyAccountEvent`). Beim Umschalten entstehen die Ansichten
neu. Was je Konto stehen bleiben muss, etwa Fehler und angefangene Formulare,
liegt in `PerAccount` (`features/account/per-account.ts`).

**Alle Konten.** Die gemeinsame Ansicht ist eine Sache der Oberfläche:
`SessionStore.joint` sagt, ob sie gilt, `shownIds`, welche Konten zu sehen sind.
Kalender, Kontakte und Suche fragen den Kern je Konto und legen die Antworten
zusammen (`loadOwned`). Das liest nur lokal, ein Konto ohne Verbindung hält die
anderen also nicht auf. Nur den
Posteingang mischt der Kern (`commands/joint.rs`), weil die neuesten Mails aller
Konten nur gemeinsam sortiert und begrenzt stimmen. Die IDs vom Anbieter sind
nur je Konto eindeutig. Deshalb tragen `MessageSummary` und die gemischten
Listen das Konto mit, und Kalender, Termine und Kontakte haben in der
Oberfläche Schlüssel aus Konto und ID (`ownedKey`); vor jedem Kommando löst
`resolve` sie wieder auf. Welche Zeiten belegt sind, rechnet `CalendarStore.occupying`
immer aus allen eigenen Konten.

Eine weitere Anmeldung löscht nichts. Meldet sich beim Erneuern ein anderes
Konto an als erwartet, verwirft der Kern dessen Tokens und meldet
`otherAccount`. Zu jedem Konto merkt er sich Client-ID und Tenant und ob jemand
sie selbst eingetragen hat (`account.own_registration`).

**Anbieter.** Abgleich, Outbox und Kommandos kennen nur die Schnittstellen aus
`provider`. Welcher Anbieter hinter einem Konto steht, sagt `account.provider`;
das ist `microsoft`, `google` oder `imap`, und die Oberfläche bekommt es als `provider`.
Der Zustand des Kontos (`AccountState`) wählt danach Anmeldung und Client (`AccountClient`) aus, sonst niemand. Was ein Anbieter nicht
hat, etwa IMAP Kontakte, meldet er über `Capabilities`; die Oberfläche blendet es
dann aus. Als Absender bietet sie nur Konten an, die senden können (`Capabilities::sends`,
`SessionStore.senders`); das sind zurzeit alle. Zum Senden und zum Speichern eines Entwurfs bekommt der Anbieter die vollständige Mail (`OutgoingMail`); wie sie
hinausgeht, weiß nur er. Bei Microsoft und Google geht das in Schritten über einen Entwurf
(`graph/drafts.rs`, `google/sending.rs`), bei IMAP über SMTP. HTTP-Status und Graph-Codes
bleiben in `graph` und `auth`; nach außen gibt es nur `ProviderError`.

**IMAP.** Die Antworten eines Mailservers liest `imap-proto`, Verbindung und Befehle
liegen in `imap`. Eine fertige Bibliothek wie `async-imap` verschluckt abgelehnte
Befehle und verliert die Verbindung an der ersten Antwort, die sie nicht versteht; ein
Abgleich hielte das für ein leeres Postfach oder bliebe an derselben Mail hängen. Hier
ist jede Ablehnung ein Fehler, und Unlesbares steht einzeln in `Reply::unreadable`.
Unverschlüsselt oder mit ungültigem Zertifikat verbindet sich Daylane nicht.

Warum ein Server ablehnt, sagt er oft ungenau. Eine abgelehnte Anmeldung gilt als falsches
Passwort, außer Code oder Text nennen einen vorübergehenden Grund wie zu viele
Verbindungen. Eine Änderung, die er ohne klaren Grund ablehnt, kommt noch viermal wieder,
bevor sie als abgelehnt dasteht (`ProviderError::Declined`).

Ein Mailserver kennt weder dauerhafte IDs noch Änderungen seit einem Stand. Beides
ergänzt `imap`, der Abgleich in `sync` merkt davon nichts:

- *IDs* vergibt Daylane selbst. Welche Nummer in welchem Ordner dahintersteht, steht in
  `imap_folder` und `imap_message`. Nummeriert der Server einen Ordner neu, erkennt
  Daylane die Mails an ihrer Message-ID wieder; Text, Planung und Regeln bleiben. Verschiebt
  ein anderes Programm eine Mail, ist sie für Daylane dagegen eine neue.
- *Änderungen* verraten Zahlen, die der Server beim Öffnen eines Ordners nennt: nächste
  freie Nummer, Zahl der Mails und mit CONDSTORE ein Zähler für Markierungen. Stimmen sie
  mit dem Stand vom letzten Mal überein, bleibt es bei diesem einen Befehl. Ohne CONDSTORE
  fragt Daylane zusätzlich, welche Mails ungelesen, gekennzeichnet und gelöscht sind.
- *Der erste Abgleich* holt je Seite 200 Mails, die neuesten zuerst, ohne ihren Text.
  Vorschauen älterer Mails kommen in den nächsten Läufen nach. Bricht er ab, geht es
  dort weiter.
- *Unterhaltungen* bildet Daylane aus den Kopfzeilen `References` und `In-Reply-To`.
  Liegt dieselbe Mail in mehreren Ordnern, wie bei Gmail je Label, zählt sie dort einmal.
- *Ordner* mit fester Rolle stehen immer oben, egal wo der Server sie führt. Welche das
  sind, nennt er selbst (SPECIAL-USE), sonst entscheidet der Name. „Alle Nachrichten“ bei
  Gmail ist ausgeblendet und dient als Archiv.

Zum Lesen öffnet Daylane Ordner mit `EXAMINE` und holt mit `BODY.PEEK`: Das ändert auf
dem Server nichts, auch nicht, was als gelesen gilt. `SELECT` gibt es nur für eigene
Änderungen. Den Aufbau einer Mail nennt der
Server; lässt er sich nicht lesen, holt Daylane die ganze Mail und zerlegt sie mit
`mail-parser`. Der liest auch Kopfzeilen und alte Zeichensätze.

Eigene Änderungen kommen wie bei Microsoft aus der Outbox:

- *Verschieben* behält die ID, damit „Rückgängig“, Text und Planung weiter passen. Die neue
  Nummer nennt der Server (`COPYUID`); sonst sucht Daylane die Mail im Zielordner an ihrer
  Message-ID. Dort sucht es auch, wenn sie im alten Ordner fehlt, denn vielleicht ging nur
  die Antwort auf den ersten Versuch verloren. Ohne `MOVE` wird kopiert und dann gelöscht.
- *Endgültig löschen* trifft nur Mails, die Daylane einzeln nennt (`UID EXPUNGE`). Kann der
  Server das nicht, bleibt die Mail zum Löschen vorgemerkt liegen, bis er oder ein anderes
  Programm aufräumt. Das allgemeine `EXPUNGE` schickt Daylane nie: Es träfe auch, was
  andere vorgemerkt haben.
- *Ordner* tragen ihre Hierarchie im Namen, Verschieben ist also Umbenennen. Die Ordner
  darunter bekommen dabei auch lokal ihren neuen Namen und behalten ihre ID.
- *Gesucht* wird Ordner für Ordner in Betreff, Absender, Empfänger und Text, je Ordner
  zählen die neuesten 50 Treffer. „Alle Nachrichten“ bei Gmail kommt zuletzt und liefert
  nur, was sonst nirgends liegt. Das dauert Sekunden; gespeichert werden deshalb nur Mails,
  die Daylane noch nicht kennt, sonst stünde Verschobenes wieder am alten Platz.

Eine Mail zum Senden baut Daylane selbst (`compose`), denn ein Mailserver nimmt nur
fertige an. Die Schreibweise nach MIME übernimmt `mail-builder`, vom selben Projekt wie
`mail-parser`:

- *Message-ID* und Outbox-Eintrag gehören fest zusammen. Jeder Versuch trägt also dieselbe,
  und eine Mail, deren Antwort verloren ging, lässt sich wiedererkennen. Hinter dem `@`
  steht die Domain der Absenderadresse, nie der Name des Rechners.
- *Blindkopien* stehen nur in der Kopie für das eigene Postfach (`ReadyMail::own_copy`).
  Was hinausgeht, nennt sie nicht; der Server erfährt sie beim Senden als Empfänger.
- *Zitat*, Verweise, Bilder im Zitat und weitergeleitete Anhänge kommen aus der Bezugsmail
  (`compose/source.rs`); der Anbieter liefert nur sie (`Sources`). Das Zitat bleibt danach
  am Eintrag der Outbox. Fehlt die Bezugsmail auf dem Server, geht eine Antwort trotzdem
  hinaus, wenn ihr Text lokal liegt, dann ohne Bilder im Zitat. Eine Weiterleitung scheitert,
  statt ohne Anhänge zu gehen.
- *Text ohne Gestaltung* liegt jeder Mail bei, für Programme, die kein HTML zeigen.

Hinaus geht sie über SMTP (`smtp`), verschlüsselt ab dem ersten Byte oder per STARTTLS.
Bietet der Server das nicht an oder gilt sein Zertifikat nicht, endet das Gespräch, bevor er
Passwort oder Adressen erfährt. SMTP spricht Daylane selbst: `lettre` verrät weder die
Größengrenze des Servers noch, in welchem Schritt eine Verbindung abbrach. Auf beides kommt
es hier an. Ist eine Mail zu groß, steht die Grenze in der Meldung, und lehnt der Server
einen Empfänger ab, geht sie an niemanden.

Keine Mail darf verloren gehen oder ungefragt doppelt ankommen. Jeder Schritt steht deshalb
am Eintrag der Outbox, bevor der nächste beginnt (`imap/sending.rs`):

1. *Übergeben:* Daylane überträgt die Mail bis auf ihr Ende. Bricht es hier ab, ist nichts
   hinausgegangen, und der nächste Versuch beginnt von vorn.
2. *Abschließen* (`send_attempted`): Mit dem Ende entscheidet der Server. Geht seine Antwort
   verloren, sucht der nächste Versuch die Message-ID in „Gesendet“. Steht sie dort, ging die
   Mail hinaus. Sonst bleibt es offen (`status = 'unclear'`), und der Postausgang fragt:
   erneut senden, als gesendet ablegen oder verwerfen. Von selbst sendet Daylane nicht noch
   einmal.
3. *Kopie ablegen* (`accepted`): Hat der Server die Mail angenommen, kommt sie mit den
   Blindkopien in „Gesendet“. Scheitert das, wird nur die Kopie wiederholt; so lange liegt
   sie in `outbox_copy`. Fehlt der Ordner, legt Daylane ihn an. Bei Gmail entfällt der
   Schritt, denn dessen Server legt Gesendetes selbst ab.
4. *Entwurf löschen:* Lag die Mail als Entwurf auf dem Server, verschwindet er jetzt. Auch
   das wird für sich wiederholt; die Mail geht deshalb nicht noch einmal hinaus.

*Entwürfe* (`imap/drafts.rs`) lassen sich auf einem Mailserver nicht ändern. Jeder Stand
kommt als neue, ganze Mail in den Ordner, und erst danach löscht Daylane die alte. Bricht es
dazwischen ab, liegen kurz zwei da, aber nie keiner. Welcher Stand gerade unterwegs ist,
steht vorher in `outbox.draft_attempt`; der nächste Lauf sucht ihn erst, statt ihn noch
einmal abzulegen. Für Daylane bleibt es über alle Stände dieselbe Mail. Auf dem Server hat
jeder eine eigene Message-ID, denn Gmail etwa hält zwei Mails mit derselben für eine.
Bei Gmail gehen alte Stände über den Papierkorb und werden erst dort gelöscht: Aus einem
anderen Ordner gelöscht, blieben sie unter „Alle Nachrichten“ (`ImapMailbox::erase`).

Verwirft jemand einen Entwurf und ist der Anbieter nicht erreichbar, wird das Löschen zu
einer eigenen Änderung in `pending_op` und holt sich nach, auch bei Microsoft.

Wer einen Entwurf aus einem anderen Programm fortsetzt, bekommt ihn ganz: Anhänge und Bilder
kommen in `outbox_attachment`, die Verweise auf die Unterhaltung in `outbox.answers`. Was dort
fehlte, ginge mit dem nächsten Stand verloren. Verschlüsselte Entwürfe lehnt Daylane deshalb
ab. Umgekehrt legt ein anderes Programm, das einen Entwurf ändert, eine neue Mail ab, und auch
im Browser bekommt ein Entwurf bei Gmail eine neue. Fehlt die bisherige und hat sich hier
nichts geändert, ist der lokale Entwurf überholt: Die Liste zeigt ihn nicht mehr, und der nächste Start löscht ihn.

**Gmail.** Gmail kennt keine Ordner; eine Mail trägt beliebig viele Labels. Daylane gibt ihr
daraus einen *Platz* unter sechs Ordnern (`google/places.rs`). Es gilt das erste Label, das
sie trägt: Papierkorb, Spam, Entwürfe, Posteingang, Gesendet. Ohne eines davon liegt sie im
Archiv, das bei Gmail kein Label ist. Eigene Labels sind keine Ordner: `mail_folder` kennt nur die
sechs Plätze. Alle Labels einer Mail stehen daneben in `message_label`.

*Abschnitte.* Gmail zählt Anfragen in Einheiten und erlaubt je Nutzer 6.000 in der Minute, das
reicht für etwa 300 Mails. Der Abgleich holt deshalb 50 auf einmal, die neuesten zuerst
(`google/messages.rs`). Dabei liest jeder Abschnitt auch eine Seite aus der Liste des Ordners,
bis sie zu Ende ist, und vermerkt in `gmail_missing`, was darauf fehlt. Dort geht es nach einem
Neustart weiter. `background/older_mail.rs` holt die Mails Abschnitt für Abschnitt nach und lässt
den Abruf und geöffnete Ordner dazwischen. Ohne Verbindung versucht es das jede Minute wieder,
nach Serverfehlern in wachsendem Abstand. Den Verbrauch zählt `google/budget.rs`: Das
Nachholen lässt einen Teil frei, damit ein Klick nicht wartet, und drosselt Google, pausieren
alle Anfragen des Kontos. Solange etwas fehlt, meldet der Ordner `older_missing`. In der
Oberfläche steht das am Ende der Liste (`MailStore.olderMissing`), und ein Ordner ohne Mails
gilt so lange nicht als leer. Ist unter „Alle Konten“ von einem Konto noch gar nichts da, sagt das
ein Hinweis über den Mails (`MailStore.notFetched`), bei jedem Anbieter.

*Änderungen.* Gmail führt Buch über das ganze Postfach (`history.list`), nicht je Ordner. Vor den
Mails eines Ordners übernimmt `google/changes.rs` deshalb in einem eigenen Schritt
(`MailProvider::follow_changes`) alles seit dem gemerkten Stand (`account.gmail_history_id`):
beim Abruf, beim Öffnen eines Ordners und vor jedem nachgeholten Abschnitt. An bekannten Mails
ändert es die Labels und rechnet Platz, gelesen und markiert neu aus, ohne sie noch einmal zu
holen. Wechselt der Platz, zieht die Mail um, samt Text und allem, was an ihr hängt. Änderungen
und neuer Stand stehen in derselben Transaktion; dieselben Einträge noch einmal zu übernehmen
ändert nichts. Neue Mails kommen gleich, auch in Ordnern, die noch niemand geöffnet hat, und
bis zu 16 auf einmal ganz: Eine Anfrage bringt Angaben, Text und Aufbau. Bei mehr kommen wie beim
ersten Abgleich nur die Angaben, die neuesten Mails zuerst, und der Rest steht in `gmail_missing`.
Als neu gilt, was ins Postfach kam und im Posteingang liegt, gleich ob dieser Schritt oder die
Liste eines Ordners es brachte. Eine Mail, die jemand in den Posteingang zurücklegt, ist nicht
neu. Die Liste eines Ordners liest Daylane nur beim ersten Abgleich. Zieht danach eine Mail dorthin,
die hier noch niemand kennt, holt dieser Schritt sie, ebenfalls ohne Meldung. Für Labels, die
schon jemand geöffnet hat, gilt dasselbe.

*Vergleich.* Google hält das Buch meist mindestens eine Woche vor. Reicht es nicht so weit
zurück, merkt sich Daylane den jetzigen Stand und liest die Listen der Ordner von vorn: Neues ist
gleich da, ohne Meldung. Was mit den bekannten Mails geschah, zeigt danach ein Vergleich im
Hintergrund (`google/comparison.rs`). Er holt keine Mail neu, sondern liest nur IDs: die Liste
aller Mails, dann die jedes Labels. Daraus ergeben sich die Labels der Mails und aus ihnen Platz,
gelesen und markiert; darüber kommt, was seit Beginn geschah. Bei den Labels, die Platz, gelesen
und markiert bestimmen, vergleicht er die Liste mit der Zahl, die Gmail nennt. Ist sie leer,
obwohl Mails darin sein müssten, beginnt er noch einmal von vorn. Ist sie zu kurz, fragt er die
Mails, die das Label verlören, einzeln nach. Gelöscht wird erst, wenn alle
Listen vollständig sind, und nur, was Gmail auch auf einzelne Nachfrage nicht mehr kennt. Zwischen
den Abschnitten ist die Sperre des Kontos frei, und wie das Nachholen lässt er einen Teil des
Limits übrig. Bis er zu Ende ist, steht in `sync_state`, dass er aussteht. Wie weit er ist, weiß
nur der Speicher; nach einem Neustart beginnt er von vorn.

*Labels.* Eigene Labels (`gmail_label.kind = 'user'`) stehen neben dem Platz an den Mails. Eine Mail
nennt nur ihre IDs; Namen, Farben und Sichtbarkeit liefert `mail_labels` für das ganze Konto, und
`MailLabelStore` liest sie nach jedem Abruf neu. So gilt ein neuer Name überall, ohne dass sich an
einer Mail etwas ändert. Bei Gmail gehört ein Label zur einzelnen Mail, und die Antwort darauf trägt
es nicht. Die Zeile einer Konversation nennt deshalb die Labels aller Mails, die sie zählt. Je Liste
ist das eine Abfrage für alle Mails und eine für alle Konversationen, und keine bei Konten, die keine
Labels haben (`Capabilities::labels`). Die Farben kommen von Gmail; lässt sich die Schrift auf ihrer
Fläche nicht lesen, nimmt die Oberfläche Schwarz oder Weiß (`readableOn`).

*Labels in der Ordnerleiste.* Unter den Ordnern stehen die Labels als eigene Liste
(`label-list.ts`), getrennt von `FolderSummary`. So tauchen sie in Regeln nicht auf, und zum
Verschieben stehen sie als eigene Gruppe unter den Ordnern. Die Verschachtelung steckt bei Gmail nur im Namen: `label-tree.ts` hängt `Verein/Chor`
unter `Verein` oder, wenn es das nicht gibt oder es ausgeblendet ist, unter das nächste Label darüber.
Ob ein Label zu sehen ist, sagt Gmail (`LabelSummary.sidebar`); das geöffnete ist es immer, „Alle
Labels“ am Ende der Liste zeigt auch die übrigen, und das Suchfeld findet alle. Die Zahl der
ungelesenen Mails zählt Daylane aus `message_label`, ohne Papierkorb, Spam und Entwürfe. Gmail nennt
sie nur je Label und gegen eine eigene Anfrage. Sie umfasst deshalb nur, was schon da ist.

*Mails eines Labels.* `label_messages` und `label_conversations` zeigen eine Mail unter jedem ihrer
Labels; gespeichert ist sie einmal, an ihrem Platz. Entwürfe zählen dort nicht: Die Zeile einer
Konversation richtet sich nach der neuesten Mail mit dem Label, die kein Entwurf ist, und ihre Aktionen
lassen Entwürfe liegen. Zu sehen sind sie in der geöffneten Konversation und unter „Entwürfe“. Vom
Archiv ist vielleicht noch nichts da. Beim Öffnen holt `sync_folder` deshalb auch für die ID eines
Labels den ersten Abschnitt, und `messages:<ID>` in `sync_state` hält wie bei einem Ordner fest, wie
weit seine Liste gelesen ist. Der Eintrag entsteht vor der ersten Anfrage, so geht es auch nach einem
Ausfall von selbst weiter. Nachgeholt werden nur Labels, die schon jemand geöffnet hat, im Wechsel mit
den Ordnern. Solange etwas fehlen kann, meldet ein Label `older_missing`, also auch vor dem ersten
Öffnen. Verschwindet ein Label bei Gmail, geht mit ihm alles, was über seine Liste vermerkt ist; war
es gerade offen, zeigt Daylane den Posteingang.

*Suche.* `google/search.rs` fragt Gmail mit jedem Wort in Anführungszeichen, so ist `from:` oder
`-` nur Text. Gmail nennt bis zu 50 IDs. Bekannte Mails bleiben, wie sie lokal sind, von den übrigen
holt Daylane die Kopfzeilen; das kostet höchstens 1.010 Einheiten. Eine neue Suche beendet die
vorige desselben Kontos, sonst zahlte jeder Zwischenstand beim Tippen. Die Suche läuft ohne die
Sperre des Abgleichs. Ändert sich währenddessen eine Mail, die nur sie kennt, übergeht der Abgleich
sie, und niemand nennt die Änderung noch einmal. Deshalb merkt sie sich vor der ersten Anfrage
`gmail_history_id` (`SearchHits::as_of`) und speichert unter der Sperre nur, wenn der Abgleich noch
dort steht. Sonst liest sie erst nach, was seither geschah; reicht das Buch nicht so weit zurück,
fragt sie die Treffer einzeln nach. Ob ein Treffer neu ist, zeigt erst der nächste Abgleich. Ein
Vermerk in `gmail_missing` sorgt dafür, dass er die Mail dann meldet, ohne sie noch einmal zu holen.
Scheitert die Suche mittendrin, bleibt, was schon da ist, und die Oberfläche nennt den Fehler.

*Regeln.* Der Kern kann sie für Gmail schon ausführen; eingeschaltet sind sie dort noch nicht. Was als
neu gilt, entscheiden die Änderungen am Postfach und die Grenze `account.rules_since` zusammen: Auch
ein Import kommt als neue Mail an, nur mit altem Datum, und löst weder eine Regel noch eine Meldung
aus. Neue Mails kommen in Abschnitten, die neuesten zuerst. Die Grenze bleibt deshalb stehen, bis alle
vermerkten da sind (`db::advance_rules_since`). Beim ersten Mal liegt sie eine Stunde über der
neuesten Mail des Kontos, und der Spielraum für späte Mails entfällt: Was schon da ist oder vom
Bestand noch fehlt, bleibt, wie es ist. Reicht das Buch nicht weit genug zurück, steht
`gmail_missed_mail` in `sync_state`, bis der Posteingang wieder ganz gelesen ist. So lange zählt für
die Regeln jede unbekannte Mail im Posteingang, die jünger ist als die Grenze, gleich woher sie kommt;
gemeldet wird sie nicht. Ziele sind nur Archiv und Papierkorb, und nach Kategorien oder Kontakten kann
eine Regel dort nicht fragen (`commands/rules.rs`). Der Verlauf nennt den Platz, an dem die Mail
wirklich liegt: Eine an sich selbst liegt archiviert in „Gesendet“.

Eine Regel kann dort eigene Labels vergeben (`RuleAction::Label`, nach ID), auch mehrere Regeln
derselben Mail. Zusammen mit dem Archivieren ergibt das eine Anfrage (`MailOp::Label`). Dabei nimmt
Daylane nur `INBOX` weg (`only_from_inbox`): Liegt die Mail inzwischen im Papierkorb oder Spam,
bleibt sie dort. Gibt es ein Label nicht mehr, tut die Regel nichts, und die Mail bleibt auch vor
späteren Regeln liegen. Im Verlauf stehen die IDs der Labels, die wirklich dazukamen
(`rule_log.added_labels`); nur die nimmt „Rückgängig“ wieder weg. Verschwindet ein Label, bevor es
bei Gmail ankam, verschwindet es auch aus dem Verlauf.

Die Bedingung „hat Label“ (`Condition::Label`) sieht, was die Mail trägt, bevor die Regeln laufen,
samt den eigenen Änderungen, die noch ausstehen. Gibt es das Label nicht mehr, heißt das nicht
„trifft nicht zu“: Mit „außer wenn“ räumte die Regel sonst zu viel weg. Es bleibt offen
(`Missing::Label`), und wenn die übrigen Bedingungen nicht dagegen entscheiden, gilt dasselbe wie bei
einem fehlenden Label in der Aktion. `sync::rules::MailLabels` liest die Labels für alle Mails
zusammen, beim Sortieren in derselben Transaktion.

*Texte und Anhänge.* `google/content.rs` holt eine Mail ganz (`format=full`). Was darin Text,
Anhang oder Bild im Text ist, entscheidet `mail_structure.rs` nach denselben Regeln wie bei IMAP;
jeder Client übersetzt nur den Aufbau, den sein Server liefert. Die Kennung eines Anhangs ist die
`partId`: Die `attachmentId`, mit der Gmail den Inhalt herausgibt, kann bei jedem Abruf eine andere
sein. Lehnt Gmail sie ab, fragt Daylane die Mail einmal neu ab. Öffnen will Text, Anhänge und
Bilder derselben Mail; die Antworten zu den letzten acht bleiben deshalb eine Minute im Speicher.
Auf die Platte kommen Anhänge nur beim Speichern. Weicht der Aufbau von der Büroklammer in der
Liste ab, gilt der Aufbau. Nur wenn Gmail eine Mail nicht mehr kennt, verschwindet sie auch hier;
jeder andere Fehler lässt sie stehen.

*Eigene Mails bauen.* Die fertige Mail baut `compose`, wie für einen Mailserver (`google/source.rs`). Gmail liest die Empfänger aus den
Kopfzeilen und bekommt deshalb die Fassung mit den Blindkopien. Eine Weiterleitung holt die
Bezugsmail am Stück (`format=raw`), damit jeder Anhang genau so mitgeht, wie er verschickt wurde.
Einer Antwort genügen der Aufbau und die Bilder im Zitat; große Anhänge bleiben bei Gmail.
Über 36.700.160 Bytes geht nichts hinaus, und die Meldung nennt die Grenze. Sind schon die Anhänge
allein zu groß, steht das gleich im Formular (`gmail-size.ts`); was erst aus einer weitergeleiteten
Mail dazukommt, misst der Kern beim Senden.

*Hochladen* (`google/upload.rs`). Bis 256 KB geht eine Mail mit ihren Angaben in einer Anfrage hinaus,
darüber in Teilen (`uploadType=resumable`). Erst mit dem letzten gilt sie, und der ist immer klein. Die
davor werden auf einer schnellen Leitung größer, bis 4 MB. Nach jedem sagt Gmail, wie viel es hat.
Fällt die Leitung aus, fragt Daylane danach und macht dort weiter; kommt eine Minute lang nichts Neues
an, endet der Upload, und der nächste Lauf beginnt von vorn. Die Adresse für die Teile nennt Gmail,
doch das Token geht immer nur an den eigenen Host der Schnittstelle.

*Entwürfe* (`google/drafts.rs`). Ein Entwurf hat bei Gmail zwei IDs. Seine eigene bleibt und steht
in `outbox.gmail_draft_id`. Die der Mail darin wechselt mit jedem Speichern, hier wie im Browser,
denn Gmail ersetzt die Mail; in Listen steht nur sie, und in `remote_draft_id` auch.

- *Speichern.* Vorher fragt Daylane, welche Mail im Entwurf liegt (20 Einheiten). Ist es die bekannte,
  ersetzt der neue Stand sie. Hat jemand den Entwurf im Browser geändert, gelöscht oder gesendet,
  bleibt es dabei, und der eigene Stand wird ein neuer Entwurf. Danach wechseln in einer Transaktion
  die neue Mail hinein und die alte hinaus. Was die Liste zeigt, weiß Daylane aus der Mail, die es
  hochlud; holen muss es sie nicht.
- *Während des Hochladens* läuft der Abgleich weiter, denn eine große Datei braucht vielleicht eine
  Stunde. Auch andere Mails aus dem Postausgang warten nicht darauf: Entwürfe haben bei Gmail eine eigene
  Sperre (`MailProvider::uploads_drafts_aside`). Wer den Entwurf selbst sendet, verwirft, verlegt oder
  ändert, beendet den Upload über `provider/turns.rs`; geändert geht er mit dem nächsten Lauf hinaus.
  Ist der letzte Teil schon unterwegs, hat er noch fünf Sekunden.
- *Wiedererkennen.* Die Antwort kann verloren gehen, oder der Abgleich sieht den neuen Stand zuerst. Deshalb steht vorher in `draft_attempt` und `draft_key`, welcher Stand unterwegs ist und
  woran er zu erkennen ist: an Datum, Betreff und Empfängern. Sieht der Abgleich ihn vor der Antwort,
  gehört er gleich zum Eintrag. Ging die Antwort verloren, sucht ihn der nächste Lauf, statt ihn noch
  einmal hochzuladen. Damit zwei gleiche Entwürfe aus derselben Sekunde unterscheidbar bleiben,
  bekommt der zweite ein Datum eine Sekunde später, solange der erste offen ist. Passt nichts genau
  oder mehreres, entsteht ein zweiter Entwurf; einen fremden übernimmt Daylane nie.
- *Im Browser geändert, während ein Stand unterwegs ist.* Eine Bedingung nimmt Gmail beim Ersetzen nicht
  an. Kurz vor dem letzten Teil fragt Daylane deshalb noch einmal, welche Mail im Entwurf liegt. Ist es
  eine andere, gibt es den Upload auf, und der eigene Stand geht als neuer Entwurf hinaus. Verloren geht
  nur, was jemand zwischen dieser Frage und dem Ende des letzten Teils schreibt.
- *Unterhaltung.* Antworten und Weiterleitungen bekommen die `threadId` der Bezugsmail, fortgesetzte
  Entwürfe behalten ihre (`gmail_thread_id`). Mit einem anderen Betreff geht sie nicht mit, „AW:“ und
  Ähnliches davor zählen nicht. Kennt Gmail die Unterhaltung nicht mehr, beginnt eine neue.
- *Fortsetzen* geht wie bei IMAP, mit allem, was im Entwurf steht. Ein älterer Eintrag zu demselben
  Entwurf verschwindet dabei, außer er hat eigene Änderungen; dann wird er ein neuer.
- *Löschen* ist bei Gmail sofort endgültig, und `delete_message` nimmt dort nur Entwürfe an. Einen
  Stand aus dem Browser löscht „Verwerfen“ nicht mit. Auch aus der Liste „Entwürfe“ und aus Treffern
  der Suche geht einer nicht in den Papierkorb, denn das wäre ein Label. Deshalb fragt die Oberfläche
  vorher (`MailStore.onlyDeletes`). Der Kern löscht nur einen Entwurf, der selbst genannt ist, nie einen
  als Teil seiner Unterhaltung, und keinen, dessen Mail im Postausgang wartet.

*Senden* (`google/sending.rs`). Eine Mail geht über ihren Entwurf hinaus, und jeder Schritt steht am
Eintrag der Outbox, bevor der nächste beginnt:

1. Die fertige Mail kommt in den Entwurf, auch wenn sie dort schon lag. Bis hierhin ist nichts gesendet.
2. `send_attempted`: Ab jetzt ist offen, ob sie hinausging. Dann sendet `drafts.send` den Entwurf; die
   Anfrage nennt nur ihn.
3. `accepted`: Gmail hat sie gesendet und den Entwurf gelöscht. Die gesendete Mail hat eine neue ID.
   Der Abgleich bringt sie und beginnt dafür sofort (`AccountState::sync_soon`).

- *Spur des Entwurfs* (`gmail_trace`). Mit jedem Speichern, nicht erst beim Senden, merkt sich Daylane
  den Stand des Postfachs, die Unterhaltung und woran die Mail zu erkennen ist: an Betreff, Empfängern
  samt Blindkopien, den Wörtern des Textes, Namen und Größen der Anhänge. Message-ID und Datum zählen
  nicht, denn Gmail darf sie ersetzen. Auch ein im Browser begonnener Entwurf bekommt eine Spur, und sie
  bleibt, wenn es den Entwurf nicht mehr gibt. Was Daylane selbst sendet, steht an den übrigen Einträgen
  als fremd; so gilt von zwei gleichen Mails nicht die eine für die andere.
- *Offener Ausgang.* Ging die Antwort verloren, sieht der nächste Versuch nach. Gibt es den Entwurf
  noch, ging nichts hinaus, und denselben noch einmal zu senden ist sicher. Ist er weg, sucht Daylane
  die Mail unter dem, was seit ihrer Spur aus der Unterhaltung hinausging; reicht `history.list` nicht so
  weit zurück, unter den Gesendeten seit dieser Zeit. Findet sich nichts, hat jemand den Entwurf im
  Browser geändert oder lässt sich nicht nachsehen, ist der Ausgang unklar, und der Postausgang fragt wie
  bei SMTP, nennt aber auch den Browser als möglichen Grund. „Erneut senden“ legt den Entwurf neu an.
- *Abgelehnt.* Die Mail bleibt mit dem Grund liegen. `failedPrecondition` kommt ein paar Mal wieder.
- *Sendelimit.* Gmail begrenzt auch, wie viele Mails am Tag hinausgehen. Dann wartet nur das Senden
  (`ProviderError::SendLimit`), vielleicht für Stunden; Abgleich, Lesen und Entwürfe gehen weiter. Wann
  es weitergeht, steht im Header `Retry-After` oder nur in der Meldung. Fehlt beides, verdoppelt sich
  die Pause von einer Minute bis zu einer Stunde. Den Grund hält `outbox.at_send_limit` fest, und der
  Postausgang nennt ihn mit der Uhrzeit aus `next_attempt_at`.
- *Im Browser gesendet, bevor Daylane es versucht.* Ob geplant, in der Bedenkzeit, ohne Netz oder am
  Sendelimit: Lag der Entwurf einer wartenden Mail schon bei Gmail und ist er weg, sieht Daylane erst nach.
  Ging genau diese Mail hinaus, ist sie fertig. Ging ein älterer oder im Browser geänderter Stand hinaus,
  fragt der Postausgang. Als solcher zählt in der Unterhaltung, was denselben Betreff oder einen Empfänger
  mit ihr gemeinsam hat. Blieb die Antwort auf das Speichern aus, liegt der Entwurf vielleicht in einer
  anderen Unterhaltung; dann sucht Daylane unter allen Gesendeten, auch wenn das Nachsehen erst später
  gelingt, und außerhalb der bekannten Unterhaltung muss beides passen. Findet sich nichts, hat jemand den
  Entwurf gelöscht, und die Mail geht hinaus. Verschwindet er, während die fertige Mail hochgeht, entsteht
  kein neuer (`DraftVanished`), und der nächste Lauf sieht ebenso nach. Liegt er nur geändert noch da,
  bleibt er liegen, und die Mail geht über einen neuen hinaus.

*Vorabladung.* Bei allen Anbietern lädt Daylane nach jedem Abruf im Hintergrund die nächsten 50
Texte im Posteingang und 20 in den Gesendeten, die neuesten zuerst, bis keiner mehr fehlt
(`AccountState::prefetch_bodies`). Solange ältere Mails in den Listen fehlen oder ein Vergleich
aussteht, bleibt es bei den neuesten 50 und 20, denn sonst nähmen die Texte den Listen das halbe
Limit. Vor jedem Text wartet Daylane bei Gmail wie beim Nachholen, bis ein Teil des Limits frei
ist (`MailProvider::ready_to_prefetch`). Scheitert eine einzelne Mail, merkt sich das Konto ihre
ID und lässt sie bis zum Neustart aus, damit sie ältere nicht aufhält; Öffnen versucht es weiter.
Gmail über IMAP erlaubt 2.500 MB Download am Tag. Kam in 24 Stunden 1 GB vom Server, lädt Daylane
dort bis zum nächsten Zeitraum nur noch die neuesten Texte vorab
(`MailProvider::has_room_for_older_texts`). Diese Zählung beginnt nach einem Neustart von vorn.

*Ändern.* Eine Aktion gibt einer Mail Labels und nimmt ihr welche (`google/actions.rs`,
`messages.modify`). Archivieren heißt, ihr Posteingang, Spam und Papierkorb zu nehmen. Jede Anfrage
nennt das Ziel vollständig, deshalb schadet es nicht, sie nach einer verlorenen Antwort zu
wiederholen. Gesendet wird über dieselbe Warteliste wie bei den anderen Anbietern
(`sync/mail_ops.rs`), eine Anfrage je Mail zu 5 Einheiten. Wohin eine Mail damit kommt, folgt erst
aus allen ihren Labels: Eine an sich selbst liegt archiviert in „Gesendet“. „Gesendet“ und
„Entwürfe“ vergibt Gmail nicht. Nach „Gesendet“ kommt deshalb nur zurück, was von dort stammt, und
Entwürfe bleiben, wie sie sind.

`message_label` nennt die Labels, wie Gmail sie zuletzt nannte. Darüber liegen die eigenen
Änderungen, die noch warten oder abgelehnt sind, und aus beidem zusammen rechnet `db/gmail.rs` Platz,
gelesen und markiert. So geht nichts verloren, was jemand in derselben Zeit im Browser ändert, denn
Gmail nennt jede Änderung nur einmal. Nach der Antwort gelten alle Labels, die sie nennt; nennt sie
keine, fragt Daylane nach. Kennt Gmail die Mail nicht mehr, verschwindet sie hier. Angelegt wird aus
einer Antwort nie eine, denn sie enthält weder Absender noch Betreff.

*Labels vergeben.* Die Aktion `label` gibt Mails eigene Labels, nimmt ihnen welche und legt sie auf
Wunsch woandershin (`MailAction::Label`). Ihr Inhalt steht in `pending_op` und nennt nur, was sich
an dieser Mail ändert. So nimmt „Rückgängig“ ein Label auch nur denen, die es durch die Aktion
bekamen. Was jemand vergibt und wieder nimmt, bevor es gesendet ist, hebt sich auf. In der nach
Konversationen gruppierten Liste gilt die Aktion allen Mails der Konversation außer Entwürfen und
dem, was in Papierkorb oder Spam liegt; spätere Antworten bekommen das Label nicht, das gehört bei
Gmail zur einzelnen Mail. In ein Label zu verschieben heißt, es zu geben und zu archivieren, in einer
einzigen Anfrage. Aus der Ansicht eines anderen Labels heraus verliert die Mail dieses. Gibt es ein
Label nicht mehr, lehnt der Kern die Aktion ab; verschwindet es, während sie wartet, bleibt von ihr
übrig, was noch gilt. Abgelehntes nennt in der Oberfläche die Labels
(`WaitingChange::added_labels`), in Protokoll und Fehlermeldungen stehen ihre Namen nie.

Die Auswahl (`label-picker.ts`) öffnet an der offenen Mail und an mehreren gewählten auch die Taste
`L`. Sie zeigt alle Labels des Kontos, auch in der Ordnerleiste ausgeblendete. Ein Label, das nur
manche der Mails tragen, hat einen Strich und ändert nichts, bis es jemand anfasst
(`label-choice.ts`). Bei Mails aus mehreren Konten gibt es keine Auswahl. „Neues Label …“ darin legt
eines an, mit dem gesuchten Text als Vorgabe, und gibt es den Mails gleich.

*Labels verwalten.* Anlegen, Umbenennen, Einfärben, Ausblenden und Löschen gehen wie Änderungen an
Ordnern direkt an Gmail, nur mit Verbindung und unter der Sperre des Abgleichs (`google/labels.rs`).
Lokal steht das Ergebnis erst, wenn Gmail zugestimmt hat. Jeder Schritt holt zuerst die Liste der
Labels neu und prüft den Namen daran; Groß- und Kleinschreibung zählt dabei nicht. Geht beim Anlegen
die Antwort verloren, sieht er dort nach, ob es das Label inzwischen gibt.

- *Umbenennen* ändert auch die Namen der Labels darunter. Ob Gmail sie selbst mitnimmt, sagt Google
  nicht. Daylane ändert deshalb erst das obere, holt die Liste noch einmal und ändert nur, was noch den
  alten Anfang trägt. Bricht es dabei ab, steht lokal, was bei Gmail gilt, und die Meldung sagt, dass
  noch etwas fehlt. Das Fenster nennt den Namen vom Anfang mit (`LabelEdit::former_name`); daran findet
  derselbe Schritt beim zweiten Mal den Rest.
- *Farben* nimmt Gmail nur aus seiner Palette und nur als Paar. `label-colors.ts` bietet 20 davon an,
  die sich gut lesen lassen. Eine andere, im Browser gewählte bleibt, bis jemand eine neue wählt.
- *Löschen* ist endgültig, „Rückgängig“ gibt es nicht. Vorher zählt Gmail die Mails, und die Rückfrage
  nennt ihre Zahl und die der Labels darunter. Kamen seitdem welche dazu, geschieht nichts, und sie
  fragt neu. Die untersten gehen zuerst: Bricht es ab, steht kein Label ohne das darüber da. Wartende
  Änderungen an Mails gehen davor hinaus.

An Gmail geht nur, was jemand geändert hat. Was sonst im Browser eingestellt ist, bleibt so.

Abgleich und Warteliste laufen gleichzeitig. Damit keine ältere Antwort eine neuere überschreibt,
hält jeder, der Labels bekannter Mails erfragt oder ändert, von der Anfrage bis zum Speichern eine
Sperre je Konto (`MailProvider::lock_mail_state`): der Schritt mit den Änderungen, der Vergleich, das
Senden und das Verwerfen einer eigenen Änderung. Die Zahlen an den Ordnern ändern sich gleich mit,
je Label. Für das Archiv nennt Gmail keine; dort bleiben sie unbekannt.

Ordner ändern, Regeln und endgültiges Löschen bietet ein Google-Konto nicht
(`Capabilities`); der Kern lehnt sie ab, und die Oberfläche bietet sie nicht an. Den Papierkorb
leert Gmail nach 30 Tagen selbst, und das steht statt „Löschen“ da. Was mit welchen Mails geht,
fragen alle Ansichten bei `MailActionsStore`. In der Ansicht eines Labels bleibt eine Mail nach dem
Archivieren stehen, denn das Label trägt sie weiter; im Papierkorb und im Spam zeigt es sie nicht.
Verschieben, Archivieren und Löschen gelten dort allen Mails der Konversation, die das Label tragen,
auch den eigenen Antworten (`mail_ops::Listed`). Die neueste Mail der Zeile ist oft so eine Antwort
aus „Gesendet“; deshalb nennt jede Zeile die Ordner aller Mails, um die es geht
(`ConversationSummary::folder_ids`).

**Fähigkeiten.** Jedes Konto meldet, was es kann (`provider::Capabilities`):
Kalender, Kontakte, Kategorien, geteilte Postfächer, Abwesenheitsnotiz, Regeln, Senden und ob sich
Mails und Ordner ändern und Mails endgültig löschen lassen. Mail bringt jedes mit. Der Kern gleicht nur ab, was es gibt, und lehnt übrige Kommandos
ab (`AppState::capable`). Die Oberfläche bekommt die Fähigkeiten mit dem Konto und
blendet danach Bereiche, Befehle, Einstellungen und Felder aus, statt sie leer zu
zeigen. Was kein Konto kann, fehlt ganz.

**Lokaler Kalender.** Ein IMAP-Konto kann einen Kalender bekommen, hinter dem kein
Anbieter steht (`imap_account.local_calendar`); damit meldet es auch die Fähigkeit
dafür. Änderungen gehen an Abgleich und Outbox vorbei und gelten sofort. Führend sind
`local_event` (Termin oder Serie in Ortszeit samt Zeitzone) und `local_event_exception`
(einzeln geänderte und gelöschte Termine einer Serie, nach ihrem Tag). Daraus rechnet
der Kern die einzelnen Termine aus und legt sie in `event` ab. Ansichten, Suche und
Erinnerungen unterscheiden sie deshalb nicht von denen eines Anbieters. Serien reichen fünf
Jahre in beide Richtungen; mit dem Monatswechsel entsteht `event` neu. Ausschalten leert
nur `event`, Abmelden löscht beides.

**Geteilte Postfächer.** Ein geteiltes Postfach steht in derselben Tabelle wie
die Konten, mit dem Konto dahinter in `account.shared_via`, und hat wie sie
eigenen Abgleich, eigene Outbox und eigene Regeln. Sitzung und Refresh-Token sind
die des Kontos; sein Graph-Client fragt `/users/<Adresse>` statt `/me` und nimmt
dafür ein eigenes Access-Token mit den zusätzlichen Berechtigungen
(`auth::Extra::SharedMailboxes`), damit der normale Abgleich nicht an ihnen hängt.
Was es nur beim Konto gibt (Kalender, Kontakte, Abwesenheit), lehnt der Kern für
ein Postfach ab (`AppState::capable`); die Oberfläche fragt dort das Konto dahinter
(`OwnAccount`). Ob ein `403` oder `404` fehlenden Zugriff heißt oder nur eine
fehlende Mail, klärt ein Abruf des Posteingangs (`ProviderError::NoAccess`).

**Abgleich.** Ein Hintergrundtakt (Vorgabe eine Minute, einstellbar bis eine
Stunde) holt Änderungen über Graph-Delta-Abfragen und schreibt sie in SQLite.
Die Oberfläche liest nur aus der lokalen Datenbank und wird über Ereignisse
benachrichtigt. Kalender außerhalb des Standardkalenders und Kontakte werden
seltener abgeglichen (höchstens alle 15 Minuten).

**Eigene Änderungen (Outbox).** Senden, Verschieben, Termine und Kontakte
wirken zuerst lokal und warten in den Tabellen `outbox` bzw. `pending_op`, bis
Graph sie angenommen hat. Eine Mail wartet dort auch ihre Bedenkzeit oder den
Zeitpunkt von „Später senden“ ab. Markierungen (`transactionId`, eigene
MAPI-Eigenschaft) verhindern doppelte Mails, Termine und Kontakte, wenn eine
Antwort verloren geht. Abgelehnte Änderungen zeigt die Oberfläche mit
„Erneut versuchen“ und „Verwerfen“. Nur Änderungen an Mailordnern gehen direkt
an Graph und brauchen eine Verbindung.

**Gemeinsame Bausteine der Bereiche.** Was in `pending_op` wartet, hat für
Mails, Termine und Kontakte dieselbe Form und dieselben drei Kommandos
(`pending_changes`, `retry_pending_change`, `discard_pending_change` in
`commands/pending_changes.rs`). In der Oberfläche liegen die Gegenstücke in
`src/app/features/areas`: `PendingChanges` hält die Änderungen eines Bereichs,
`AreaSync` seinen Abgleich samt Fehlern (Kalender und Kontakte), und
`<app-area-notices>` zeigt beides. Ein neuer Bereich braucht im Kern eine
`ChangeArea` und seine Regel zum Verwerfen, in der Oberfläche einen Store mit
`changes` und die Meldungen in `change-text.ts` samt `texts/de/changes.ts`.
Abgleiche, die seltener laufen als der Hintergrundtakt, merken sich ihre
Fälligkeit mit `accounts/interval.rs`.

**Fremde Inhalte.** Mail-HTML und Terminbeschreibungen kommen vom Absender
und gelten als nicht vertrauenswürdig. Sie werden bereinigt und ohne Skripte
angezeigt, externe Bilder erst auf Klick. Links öffnet der Kern im
Systembrowser, nur mit `http`, `https` oder `mailto`.

Details zu Abruf, Outbox, Kalender und Kontakten stehen in
[funktionen.md](funktionen.md).

## Vertrauensgrenzen

| Grenze | Was sie trennt | Schutz |
| --- | --- | --- |
| Mailinhalt → Oberfläche | Fremdes HTML vom Absender | DOMPurify, iframe-Sandbox ohne `allow-scripts`, eigene CSP `default-src 'none'`, externe Inhalte erst auf Klick |
| Oberfläche → Kern | WebView-Code und Rust-Kern | Nur die in `capabilities/default.json` freigegebenen Kommandos; Prüfung der Argumente im Kern (Link-Schemata, Pfade nur im Download-Ordner, Dateitypen) |
| Kern → Netz | Rechner und Microsoft | Nur HTTPS mit rustls; Bearer-Token nur an die Graph-Basisadresse, Folge-Links (`nextLink`, `deltaLink`) nur vom selben Ursprung; Upload-Adressen bekommen kein Token |
| Kern → Mailserver | Rechner und Anbieter des Postfachs | Nur TLS mit gültigem Zertifikat; das Passwort geht nur an den Server, der im Fenster steht. Angaben unter der Domain der Adresse gelten nur über HTTPS und nur für Server mit TLS |
| Browser → Kern (Anmeldung) | Andere Prozesse auf dem Rechner | Empfänger nur auf Loopback, nur während der Anmeldung, `state` und PKCE |
| Kern → Festplatte | Andere Benutzer, Laufwerk, Sicherungen | Datenbank verschlüsselt (SQLCipher), Schlüssel, Refresh-Token und IMAP-Passwörter im Schlüsselbund statt in Dateien, Datenordner `0700` |

Die Maßnahmen im Einzelnen und die Restrisiken beschreibt
[sicherheitskonzept.md](sicherheitskonzept.md).

## Technologien

| Bereich | Wahl |
| --- | --- |
| App-Rahmen | Tauri 2, WebKitGTK 4.1 |
| Kern | Rust (Edition 2024), tokio, reqwest mit rustls, sqlx mit SQLCipher, keyring-core mit Secret Service, zbus |
| Oberfläche | Angular 22 (Signals, zoneless), Tiptap 3, FullCalendar 7, DOMPurify 3 |
| Tests | cargo test mit wiremock und festen Graph-Antworten, für IMAP mit Dovecot; Vitest mit jsdom und Angular Testing Library |
| Pakete | `.deb`, `.rpm`, AppImage über tauri-action |

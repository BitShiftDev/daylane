# Betrieb

Diese Seite richtet sich an Anwender und an die IT, die Daylane bereitstellt.
Sie beschreibt Voraussetzungen, Installation, die App-Registrierung in
Microsoft Entra, Konfiguration, Speicherorte, Abmelden und Deinstallation.

## Systemvoraussetzungen

| Bestandteil | Anforderung |
| --- | --- |
| Betriebssystem | Linux x86-64 mit glibc ab Ubuntu 24.04 bzw. vergleichbar (Debian 13, Fedora 40 oder neuer) |
| Oberfläche | WebKitGTK 4.1 (wird von den Paketen als Abhängigkeit gezogen) |
| Schlüsselbund | Ein Secret-Service-Dienst auf dem Sitzungsbus: GNOME Keyring, KWallet (ab 5.97) oder KeePassXC. Ohne ihn startet Daylane nicht (Schlüssel der Datenbank, Refresh-Token, Passwörter der IMAP-Konten). |
| Benachrichtigungen | Optional `org.freedesktop.Notifications` (in GNOME und KDE vorhanden) |
| Netzwerk, Microsoft-Konten | HTTPS (Port 443) zu `login.microsoftonline.com` und `graph.microsoft.com`; der System-Proxy wird genutzt. Für die Anmeldung zusätzlich ein Browser auf demselben Rechner. |
| Netzwerk, IMAP-Konten | TLS zu den Mailservern des Anbieters, üblich Port 993 (IMAP) und 465 oder 587 (SMTP). Diese Verbindungen gehen direkt hinaus, nicht über den System-Proxy. Beim Hinzufügen einmal HTTPS zur Domain der Mailadresse, wenn Daylane den Anbieter nicht kennt. |
| Konten | Beliebig viele nebeneinander: Microsoft-Konten (Arbeit, Schule oder privat, auch aus verschiedenen Organisationen), je nach `tenant`, und Postfächer anderer Anbieter über IMAP |

Die lokale Kopie von Mails, Terminen und Kontakten ist mit SQLCipher
verschlüsselt; der Schlüssel liegt im Schlüsselbund. Ohne erreichbaren
Schlüsselbund startet Daylane deshalb nicht. Eine Festplattenverschlüsselung
(LUKS o. Ä.) bleibt trotzdem empfohlen, etwa für gespeicherte Anhänge im
Download-Ordner (siehe [datenschutz.md](datenschutz.md)).

## Installation

Pakete stehen unter
[Releases](https://github.com/BitShiftDev/daylane/releases). Vor der
Installation Prüfsumme und Herkunft prüfen:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
gh attestation verify Daylane_*_amd64.deb --repo BitShiftDev/daylane
```

```bash
sudo apt install ./Daylane_*_amd64.deb      # Debian, Ubuntu
sudo dnf install ./Daylane-*.x86_64.rpm   # Fedora, RHEL
chmod +x Daylane_*_amd64.AppImage && ./Daylane_*_amd64.AppImage
```

Die Pakete brauchen keine Root-Rechte zur Laufzeit, öffnen keine Ports nach
außen und richten keine Dienste ein. Updates gibt es nur über neue Pakete;
Daylane aktualisiert sich nicht selbst.

## Entra-App-Registrierung

Sie ist nur für Microsoft-Konten nötig, IMAP-Konten brauchen keine. Daylane meldet
sich als öffentlicher Client mit OAuth 2.0 Authorization Code und PKCE an. Es gibt
kein Client-Secret. Einmal je Organisation (oder für private Konten einmal
insgesamt):

1. Im [Entra Admin Center](https://entra.microsoft.com) unter
   „App-Registrierungen“ eine neue Registrierung anlegen, Name „Daylane“.
2. Unterstützte Kontotypen: nur die eigene Organisation (empfohlen, wenn
   Daylane innerhalb einer Organisation eingesetzt wird) oder mehrere Organisationen und private Konten.
3. Plattform „Mobile und Desktop-Anwendungen“, Redirect-URI
   `http://localhost`. Den Port wählt Daylane bei jeder Anmeldung zufällig;
   Entra erlaubt das für `localhost`. Ein Client-Secret oder Zertifikat
   wird nicht angelegt.
4. Unter „API-Berechtigungen“ die delegierten Microsoft-Graph-Berechtigungen
   aus der Tabelle eintragen. Wenn Benutzer in der Organisation nicht selbst
   zustimmen dürfen, erteilt ein Administrator die Zustimmung für alle.
5. Die „Anwendungs-ID (Client)“ ist die Client-ID für Daylane.

| Berechtigung (delegiert) | Wofür |
| --- | --- |
| `User.Read` | Name und Adresse des angemeldeten Kontos |
| `Mail.ReadWrite` | Ordner und Mails lesen, Entwürfe anlegen, verschieben, kennzeichnen, löschen |
| `Mail.Send` | Mails senden |
| `Calendars.ReadWrite` | Kalender lesen, Termine anlegen, ändern, löschen, beantworten, Zeiten der Teilnehmenden abfragen |
| `Contacts.ReadWrite` | Kontakte lesen, anlegen, ändern, löschen |
| `MailboxSettings.ReadWrite` (bei Bedarf) | Abwesenheitsnotiz lesen und einstellen; Daylane fragt sie erst an, wenn jemand die Notiz einrichtet |
| `Mail.ReadWrite.Shared` (bei Bedarf) | Mails in geteilten Postfächern lesen und ablegen; Daylane fragt sie erst an, wenn jemand ein geteiltes Postfach hinzufügt |
| `Mail.Send.Shared` (bei Bedarf) | Im Namen eines geteilten Postfachs senden; wird zusammen damit angefragt |
| `offline_access` | Refresh-Token, damit die Anmeldung einen Neustart übersteht |
| `People.Read` (optional) | Adressvorschläge aus `/me/people`, nur mit Schalter `people` |

Verlangt eine Organisation für die Berechtigungen „bei Bedarf“ die Zustimmung
eines Administrators, geht ohne sie nur die Abwesenheitsnotiz nicht oder das
geteilte Postfach. Anmeldung und Abgleich brauchen sie nicht. Eingetragen sein
sollten sie trotzdem: Der Link für die IT gibt nur frei, was in der
App-Registrierung steht.

Daylane nutzt ausschließlich delegierte Berechtigungen: Es sieht nur die
Postfächer der angemeldeten Konten und geteilte Postfächer, die jemand selbst
hinzufügt und auf die sein Konto in Exchange Zugriff hat. Es braucht keine
Anwendungsberechtigungen. Von Eingeladenen erfährt es nur, wann sie belegt
sind, soweit sie das in Outlook freigeben. Bedingter Zugriff (Conditional Access), MFA
und Sitzungsrichtlinien der Organisation gelten wie für jeden anderen Client,
weil die Anmeldung im Browser bei Microsoft stattfindet.

### Freigabe durch die IT

Viele Organisationen lassen Benutzer einer neuen App nicht selbst zustimmen. Die
Anmeldung endet dann mit „Administratorgenehmigung erforderlich“, und Daylane
zeigt, was zu tun ist. Zwei Wege führen weiter:

**Daylane für die Organisation freigeben.** Das geht einmal für alle und ohne
eigene Registrierung:

1. Den Link öffnen, den Daylane anzeigt. Er hat die Form
   `https://login.microsoftonline.com/<Organisation>/adminconsent?client_id=<Client-ID>`.
   `<Organisation>` ist die Tenant-ID, eine bestätigte Domain oder
   `organizations`; dann gilt die Organisation des Kontos, mit dem man sich
   anmeldet.
2. Mit einem Konto anmelden, das Anwendungen für alle zustimmen darf, etwa als
   Cloudanwendungsadministrator, Anwendungsadministrator oder Administrator für
   privilegierte Rollen.
3. Berechtigungen mit der Tabelle oben vergleichen und zustimmen. Danach leitet
   Microsoft auf `http://localhost` weiter; dass der Browser dort nichts findet,
   ist normal.
4. Wer Daylane nutzt, meldet sich noch einmal an.

Steht Daylane schon unter den Unternehmensanwendungen, geht es auch im Entra
Admin Center: „Entra ID“ → „Unternehmens-Apps“ → „Alle Anwendungen“ → Daylane →
„Berechtigungen“ → Administratorzustimmung erteilen. Dort lässt sich auch
festlegen, wer die App benutzen darf, und die Zustimmung wieder entziehen.

**Eine eigene App-Registrierung verwenden.** So behält die Organisation
Berechtigungen und Zugriff ganz in der eigenen Hand. Anlegen wie oben
beschrieben, dann den Benutzern Client-ID und Tenant (Tenant-ID oder Domain)
nennen. Sie tragen beides unter „Mit eigener App-Registrierung anmelden“ ein, auf
der Anmeldeseite oder unter Einstellungen → Konten. Das gilt nur für dieses eine
Konto; andere daneben behalten ihre Registrierung.

Quellen: [Administratorzustimmung](https://learn.microsoft.com/de-de/entra/identity/enterprise-apps/grant-admin-consent),
[Fehlercodes](https://learn.microsoft.com/de-de/entra/identity-platform/reference-error-codes).

### Geteilte Postfächer freigeben

Welche geteilten Postfächer jemand in Daylane öffnen kann, entscheidet Exchange,
nicht Daylane. Im [Exchange Admin Center](https://admin.exchange.microsoft.com)
beim Postfach unter „Delegierung“ eintragen:

1. **„Lesen und verwalten“ (Vollzugriff)**, damit Daylane die Mails lesen und
   ablegen kann.
2. **„Senden als“** oder **„Senden im Auftrag von“**, damit Mails im Namen des
   Postfachs hinausgehen. Bei „Senden im Auftrag von“ sehen Empfänger auch, wer
   gesendet hat.

Danach fügt man das Postfach unter Einstellungen → Konten über seine Adresse
hinzu. Neue Rechte wirken bei Microsoft oft erst nach einer Weile.

Quelle: [Aus einem anderen Postfach senden](https://learn.microsoft.com/graph/outlook-send-mail-from-other-user).

## Mailkonten über IMAP

Postfächer bei anderen Anbietern fügt man mit „Anderes Mailkonto“ hinzu, auf der
Anmeldeseite oder unter Einstellungen → Konten. Dafür braucht es weder Client-ID noch
Freigabe. Was ein solches Konto kann, steht in
[funktionen.md](funktionen.md#mailkonten-über-imap).

- **Server:** Bei verbreiteten Anbietern wie GMX, WEB.DE, T-Online, Gmail, iCloud,
  Yahoo, mailbox.org und Posteo kennt Daylane sie. Sonst fragt es unter der Domain der
  Adresse nach, und wenn dort nichts steht, trägt man sie von Hand ein.
- **Eigene Domain:** Damit Daylane die Server von selbst findet, veröffentlicht man
  sie unter `https://autoconfig.<Domain>/mail/config-v1.1.xml` oder
  `https://<Domain>/.well-known/autoconfig/mail/config-v1.1.xml`, im
  [Format von Thunderbird](https://datatracker.ietf.org/doc/draft-ietf-mailmaint-autoconfig/).
  Es zählen nur Server mit Anmeldung per Passwort, zum Lesen mit `SSL`, zum Senden mit
  `SSL` oder `STARTTLS`.
- **Verschlüsselung:** Ohne TLS oder mit ungültigem Zertifikat verbindet sich Daylane
  nicht, auch nicht auf Nachfrage. Eine eigene Zertifizierungsstelle gilt, wenn sie im
  System eingetragen ist, unter Debian und Ubuntu mit `update-ca-certificates`, unter
  Fedora mit `update-ca-trust`.
- **Passwort:** Es steht nur im Schlüsselbund. Manche Anbieter verlangen vorher eine
  Einstellung oder ein eigenes Passwort; das Fenster sagt es und verlinkt die Anleitung:

| Anbieter | Vorher nötig |
| --- | --- |
| GMX, WEB.DE, freenet | Zugriff über IMAP in den Einstellungen des Postfachs einschalten; mit Zwei-Faktor-Anmeldung bei GMX und WEB.DE ein anwendungsspezifisches Passwort |
| Gmail, iCloud, Yahoo, AOL, Fastmail | App-Passwort erstellen |
| T-Online | Passwort für E-Mail-Programme festlegen |

Postfächer bei Microsoft, auch `outlook.com`, meldet man als Microsoft-Konto an.

**Lokaler Kalender:** Schaltet man ihn bei einem solchen Konto ein, stehen seine Termine nur
in `daylane.sqlite`. Eine Sicherung braucht diese Datei samt `-wal` und `-shm`, bei beendetem
Daylane kopiert, und den Eintrag `database-key` aus dem Schlüsselbund.

## Konfiguration

Die Client-ID wird in dieser Reihenfolge gesucht; die erste gefundene gilt:

1. Umgebungsvariable `DAYLANE_CLIENT_ID` (und `DAYLANE_TENANT`)
2. `~/.config/io.github.BitShiftDev.daylane/config.json`
3. Zur Bauzeit eingebaute Client-ID (Release-Pakete, aus der
   Repository-Variable `DAYLANE_CLIENT_ID`)

```json
{ "clientId": "00000000-0000-0000-0000-000000000000", "tenant": "common", "people": false }
```

| Feld | Bedeutung | Vorgabe |
| --- | --- | --- |
| `clientId` | Anwendungs-ID aus der Entra-Registrierung | eingebaute ID, sonst keine |
| `tenant` | `common`, `organizations`, `consumers`, Tenant-ID oder Domain. Für den Einsatz in einer Organisation deren Tenant-ID, damit sich nur ihre Microsoft-Konten anmelden können. | `common` |
| `people` | Adressvorschläge vom Anbieter (`People.Read`); `DAYLANE_PEOPLE=1` hat Vorrang | `false` |

Wer `people` nachträglich einschaltet, muss sich neu anmelden. Ohne
Client-ID startet die App und zeigt einen Hinweis; Konten über IMAP lassen sich
trotzdem hinzufügen.

Ein Refresh-Token gilt nur für die Client-ID, mit der es geholt wurde.
Daylane merkt sich deshalb zu jedem Konto Client-ID und Tenant seiner
Anmeldung. Bringt ein neues Paket eine andere eingebaute Client-ID mit, bleibt
das Konto angemeldet. Was in der Umgebungsvariable oder in `config.json`
steht, geht immer vor; eine andere Client-ID dort verlangt eine neue Anmeldung.

Eine Client-ID aus der Umgebungsvariable oder aus `config.json` gilt für alle
Konten; eine eigene je Konto lässt sich dann nicht eintragen. Steht dort ein
bestimmter Tenant, können nur Microsoft-Konten dieser Organisation dazukommen,
private also nicht. Für Konten über IMAP gilt das nicht. Wer mehrere
Organisationen oder private Konten nebeneinander braucht, lässt `tenant` weg oder
auf `common`.

Alle übrigen Einstellungen (Design, Abrufabstand, Benachrichtigungen usw.)
ändert man in der App; sie stehen in `settings.json` daneben (siehe
[funktionen.md](funktionen.md#einstellungen)).

## Speicherorte

| Pfad | Inhalt | Rechte |
| --- | --- | --- |
| `~/.config/io.github.BitShiftDev.daylane/config.json` | Client-ID, Tenant, Schalter `people` | vom Benutzer angelegt |
| `~/.config/io.github.BitShiftDev.daylane/settings.json` | Einstellungen der App | Benutzer |
| `~/.local/share/io.github.BitShiftDev.daylane/daylane.sqlite` (+ `-wal`, `-shm`) | Lokale Kopie von Ordnern, Mails, Terminen, Kontakten, lokale Kalender, Outbox samt Anhängen zum Senden, Suchindex; mit SQLCipher verschlüsselt (AES-256) | Ordner `0700` |
| `~/.local/share/io.github.BitShiftDev.daylane/daylane-alt-<Datum>-<Uhrzeit>.sqlite` | Frühere Datenbank, die sich nicht öffnen ließ, siehe „Fehlersuche“; weiter verschlüsselt | Ordner `0700` |
| `~/.local/share/io.github.BitShiftDev.daylane/` (weitere Dateien) und `~/.cache/io.github.BitShiftDev.daylane/` | Daten und Cache der WebView (WebKitGTK) | Benutzer |
| Schlüsselbund (Secret Service), Dienst `io.github.BitShiftDev.daylane` | Refresh-Token bzw. IMAP-Passwort je Konto, Schlüssel der Datenbank (`database-key`) | durch den Schlüsselbund geschützt |
| `~/Downloads` (bzw. XDG-Download-Ordner) | Anhänge, die man ausdrücklich speichert | Benutzer |

`XDG_CONFIG_HOME`, `XDG_DATA_HOME` und `XDG_CACHE_HOME` werden beachtet.

## Protokollierung

Daylane schreibt keine Logdatei und sendet keine Telemetrie oder
Absturzberichte. Auf der Standardfehlerausgabe erscheint höchstens einmal je
Start eine Zeile, wenn der Benachrichtigungsdienst fehlt. Tokens, Passwörter,
Mailinhalte und Adressen werden nie ausgegeben. Fehler beim Abgleich zeigt
die Oberfläche an (z. B. „Nicht ausgeführt“ mit Meldung des Anbieters).

Anmeldungen und Zugriffe auf das Postfach protokolliert Microsoft 365 wie bei
jedem anderen Client: Anmeldeprotokolle in Entra ID und, falls aktiviert,
Postfach-Überwachung (Mailbox Audit) in Microsoft Purview. Dort erscheint
Daylane mit dem Namen der App-Registrierung. Was der Betreiber eines anderen
Mailservers protokolliert, legt er selbst fest.

## Abmelden, Zugriff entziehen, Deinstallieren

- **Abmelden** (Einstellungen → Konten) gilt für ein einzelnes Konto. Es löscht
  dessen Refresh-Token oder Passwort aus dem Schlüsselbund und alle seine Daten aus der
  Datenbank, auch Entwürfe, noch nicht gesendete Mails und den lokalen Kalender. Die anderen Konten
  laufen weiter. `config.json`, `settings.json` und eine
  beiseitegelegte frühere Datenbank (`daylane-alt-…`) bleiben.
  Ein laufender Abgleich wird dafür abgebrochen. Geteilte Postfächer, die über
  das Konto laufen, gehen mit.
- **Geteiltes Postfach entziehen:** In Exchange die Rechte entfernen. Daylane
  zeigt dann „Kein Zugriff mehr“ und holt nichts Neues; die lokale Kopie bleibt,
  bis jemand das Postfach unter Einstellungen → Konten entfernt.
- **Zugriff zentral entziehen:** In Entra ID die Sitzungen des Benutzers
  widerrufen („Revoke sessions“) oder die Zustimmung für die App entfernen.
  Daylane bekommt dann kein neues Access-Token mehr und fordert eine neue
  Anmeldung. Ein bereits ausgestelltes Access-Token läuft nach spätestens
  rund einer Stunde ab. Die lokale Kopie bleibt bis zum Abmelden erhalten.
- **Zugriff auf ein IMAP-Konto entziehen:** Beim Anbieter das App-Passwort löschen
  oder das Passwort ändern. Daylane zeigt dann „Anmeldung abgelaufen“ und holt nichts
  Neues; die lokale Kopie bleibt bis zum Abmelden.
- **Deinstallieren:** Paket entfernen (`sudo apt remove daylane` bzw.
  `sudo dnf remove daylane`), danach die Ordner aus „Speicherorte“ löschen.
  Vorher alle Konten abmelden, sonst bleiben ihre Refresh-Tokens und Passwörter im Schlüsselbund
  (dann den Eintrag `io.github.BitShiftDev.daylane` dort von Hand löschen).
  Den Schlüssel der Datenbank (`database-key`) dort ebenfalls löschen.

## Fehlersuche

| Meldung oder Verhalten | Ursache und Abhilfe |
| --- | --- |
| Hinweis auf fehlende Client-ID | `config.json` fehlt oder `clientId` ist leer, siehe „Konfiguration“ |
| Daylane startet nicht, Meldung „Schlüsselbund nicht erreichbar“, oder die Anmeldung bricht mit Fehler zum Schlüsselbund ab | Kein Secret-Service-Dienst aktiv; GNOME Keyring oder KeePassXC mit Secret-Service-Integration starten |
| „Daylane beginnt mit leeren Daten“ | Der Eintrag `database-key` im Schlüsselbund fehlt oder passt nicht zur Datenbank, oder die Datei ist beschädigt. Mails, Termine und Kontakte kommen nach dem Anmelden neu. Nicht gesendete Mails, Mail-Regeln und Termine aus lokalen Kalendern stehen nur in `daylane-alt-…`: Mit dem alten Schlüssel im Schlüsselbund (etwa aus einer Sicherung) Daylane beenden, die Datei samt `-wal` und `-shm` in `daylane.sqlite` umbenennen und neu starten. Sonst kann sie gelöscht werden |
| „Deine Organisation muss Daylane erst freigeben“, `AADSTS65001`, `AADSTS90094` | Ein Administrator muss zustimmen, siehe „Freigabe durch die IT“ |
| `AADSTS50194` (App nur für eine Organisation) | Die Registrierung lässt nur ihre eigene Organisation zu; als Tenant deren Tenant-ID oder Domain eintragen statt `common` |
| „Anmeldung abgelaufen“ bei einem Konto | Nur dieses Konto erneut anmelden, oben im Fenster oder unter Einstellungen → Konten; die anderen laufen weiter |
| „Dein Konto hat keinen Zugriff auf dieses Postfach“ oder „Kein Zugriff mehr“ | Adresse prüfen; in Exchange fehlt der Vollzugriff oder wirkt noch nicht, siehe „Geteilte Postfächer freigeben“ |
| Mail aus einem geteilten Postfach geht nicht hinaus | In Exchange fehlt „Senden als“ oder „Senden im Auftrag von“; danach die Mail im Postausgang erneut senden |
| `AADSTS50011` (Redirect-URI) | In der Registrierung fehlt `http://localhost` unter „Mobile und Desktop“ |
| Anmeldung wartet und läuft nach fünf Minuten ab | Der Browser konnte `http://localhost:<Port>` nicht erreichen (z. B. Proxy ohne Ausnahme für `localhost`) |
| „Der Mailserver lehnt Adresse oder Passwort ab“ | Zugriff über IMAP beim Anbieter einschalten oder ein App-Passwort verwenden, siehe „Mailkonten über IMAP“; sonst den Benutzernamen unter „Server ändern“ prüfen |
| „Anmeldung abgelaufen“ bei einem IMAP-Konto | Der Server nimmt das gespeicherte Passwort nicht mehr an; „Erneut anmelden“ und das neue eintragen |
| „Mailserver nicht erreichbar“ | Servername und Port prüfen; eine Firewall darf 993 sowie 465 oder 587 nicht sperren, denn der System-Proxy gilt hier nicht |
| „Das Zertifikat des Mailservers ist ungültig“ | Der Servername passt nicht zum Zertifikat, es ist abgelaufen, oder die eigene Zertifizierungsstelle fehlt im System |
| „Unklar, ob diese Mail hinausging“ im Postausgang | Die Verbindung zum Mailserver brach beim Senden ab. Beim Empfänger oder in „Gesendet“ im Webmail nachsehen, dann erneut senden oder als gesendet ablegen |
| Keine Benachrichtigungen | Kein `org.freedesktop.Notifications` auf dem Sitzungsbus |

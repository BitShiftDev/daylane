# Dayli, das Maskottchen

Dayli ist ein früher Vogel und trägt die Post aus. Ihr Gefieder ist der Tagesverlauf aus dem
App-Icon, vom Morgen links bis zum Abend rechts, Mütze und Brief stehen für die Mails. Sie gehört
zur selben Familie wie Myko, das Maskottchen von
[Mycel](https://github.com/BitShiftDev/mycel/blob/main/docs/maskottchen/README.md): gleiches
Raster, gleiche Kontur, dieselben Posen.

![Alle Posen der großen Fassung auf dunklem und hellem Grund](bogen-gross.svg)

Die Bilder erzeugt `python3 -I tools/mascot/draw.py` nach `src/assets/mascot/`, dazu die Übersichten
`bogen.svg` und `bogen-gross.svg` hier. Die SVGs nicht von Hand bearbeiten; das Skript löscht und
schreibt sie bei jedem Lauf neu.

## Posen

| Pose | Datei | Wofür |
| --- | --- | --- |
| ruhig | `dayli-ruhig.svg`, animiert mit Blinzeln | Grundform |
| blinzelt | `dayli-blinzelt.svg` | nur als Bild der Animation |
| freude | `dayli-freude.svg`, animiert mit Hüpfen | etwas ist geschafft: alles erledigt, Posteingang leer |
| hüpft | `dayli-huepft.svg` | nur als Bild der Animation |
| schaut | `dayli-schaut.svg` | Hinweis daneben: was hier erscheinen wird; auch, wenn nach einem gescheiterten Abruf offen ist, ob etwas fehlt |
| denkt | `dayli-denkt.svg`, animiert mit steigenden Punkten | Abruf oder Anmeldung läuft |
| staunt | `dayli-staunt.svg` | „Keine Treffer“ |
| traurig | `dayli-traurig.svg` | Fehler in Klartext |
| schläft | `dayli-schlaeft.svg`, animiert, ohne Brief | leerer Ordner, nichts zu tun |
| winkt | `dayli-winkt.svg`, animiert, mit dem Brief in der Luft | Begrüßung |

Jede Pose gibt es zweimal: klein mit 30 × 23 Pixeln und groß mit 48 × 51 (`dayli-gross-…`). Beide nur
in ganzen Vielfachen zeigen, die große ab Faktor 2. Seitlich hat die kleine je drei leere Spalten, damit
beim Winken der Brief Platz hat und die Figur beim Wechsel der Pose nicht springt.

Bei krummer Skalierung des Bildschirms, etwa 125 %, bleiben die Kanten in WebKitGTK scharf, die
Bildpunkte sind dann aber abwechselnd zwei und drei Pixel breit. Rechnet der Desktop selbst herunter,
wie GNOME unter Wayland, wird sie leicht weicher.

## Im Code

Leere Bereiche in Mail und Kontakten zeigen Dayli über `EmptyState`: Steht in der `EmptyView` eine
`pose`, ersetzt sie das Symbol. Welche Lage welche Pose bekommt, steht in `mail-empty.ts` und
`contacts-empty.ts`. „Angekommen“ (`arrived-empty.ts`) feiert mit `variant: "large"`, in niedrigen
Fenstern steht der Text dann neben ihr. In der Einführung (`lane-intro.ts`) winkt sie, ebenso groß
auf der Tagesspur der Anmeldeseite (`welcome-hero.html`, in beiden Oberflächen). Läuft die Anmeldung,
verlässt sie die Spur und denkt neben „Warte auf Microsoft …“ (`welcome.html`). Anderswo zeigt sie
die Direktive `img[dlMascot]` aus `src/app/shared/mascot.ts`:

```html
<img dlMascot="staunt" />
<img dlMascot="winkt" variant="large" />
<img dlMascot="traurig" [scale]="1" [animate]="false" />
```

„Dayli anzeigen“ in den Einstellungen (`general.showMascot`) schaltet sie überall aus. Jede Stelle
fragt dafür `MascotSwitch.shown` aus `mascot.ts`. `EmptyState` tut das selbst und zeigt dann das `icon`
der `EmptyView`, das deshalb Pflicht ist, im Aufbau der kleinen Fassung. Einführung und Tagesspur
bleiben ohne Bild, neben „Warte auf Microsoft …“ steht der Kreisel. Die Direktive prüft den Schalter
nicht: Wer sie direkt benutzt, braucht einen Ersatz.

`MascotPose` nennt die Posen, die allein stehen können. Für jede Stelle gilt:

- Dayli ist Schmuck und hat `alt=""`: Was sie zeigt, sagt der Text daneben, und jede Stelle muss ohne
  sie verständlich sein.
- Je Ansicht nur eine Dayli. Steht sie in der leeren Liste, behält der Lesebereich daneben sein Symbol;
  unter der Einführung behält es „Angekommen“.
- Bewegung endet nach vier Sekunden (`MASCOT_MOTION_MS`), denn leere Bereiche bleiben oft lange offen.
  Nur „denkt“ läuft weiter, solange etwas läuft. Bei reduzierter Bewegung kommt das stehende Bild.
- Sie freut sich nur, wenn der letzte Abruf geklappt hat (`MailStore.listState`,
  für den Posteingang in „Angekommen“ `syncState`).
- Scheitert die Anmeldung, etwa weil die IT Daylane erst freigeben muss, bleibt sie von der
  Anmeldeseite weg, bis die Meldung geschlossen ist.
- Beim Lesen, Schreiben und Planen, in Rückfragen und in Fehlerleisten bleibt sie weg.

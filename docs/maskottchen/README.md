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
| schaut | `dayli-schaut.svg` | Hinweis daneben: was hier erscheinen wird |
| denkt | `dayli-denkt.svg`, animiert mit steigenden Punkten | Abruf oder Anmeldung läuft |
| staunt | `dayli-staunt.svg` | „Keine Treffer“ |
| traurig | `dayli-traurig.svg` | Fehler in Klartext |
| schläft | `dayli-schlaeft.svg`, animiert, ohne Brief | leerer Ordner, nichts zu tun |
| winkt | `dayli-winkt.svg`, animiert, mit dem Brief in der Luft | Begrüßung |

Jede Pose gibt es zweimal: klein mit 30 × 23 Pixeln und groß mit 48 × 51 (`dayli-gross-…`). Beide nur
in ganzen Vielfachen zeigen, die große ab Faktor 2. Seitlich hat die kleine je drei leere Spalten, damit
beim Winken der Brief Platz hat und die Figur beim Wechsel der Pose nicht springt.

## In der App

| Stelle | Pose, Größe | Wann |
| --- | --- | --- |
| Anmeldeseite | große Fassung, 96 px: `winkt`, `denkt`, `traurig` | Begrüßung, Warten auf Microsoft, Anmeldung nicht möglich |
| „Angekommen“ ohne Mails | `freude`, `denkt`, 60 px | alles erledigt oder eingeplant; solange der Abruf läuft |
| Leere Ordner | `freude`, `schaut`, `schlaeft`, 60 px | je nach Ordner (`mail-empty.ts`) |
| Suche ohne Treffer | `staunt`, 60 px | Mails und Kontakte |
| Kontakte ohne Einträge | `denkt`, `schaut`, `schlaeft`, 60 px | erster Abgleich, leeres Adressbuch, leerer Ordner |
| Fehler über einem Bereich | `traurig`, 30 px, steht still | Abruf, Abgleich und Aktionen an Mails |

In Vorlagen zeigt sie die Direktive `img[dlMascot]` (`src/app/shared/mascot.ts`), in leeren Bereichen
das Feld `pose` von `EmptyView`. Sie ist Schmuck und hat `alt=""`: Was sie zeigt, sagt der Text
daneben, und jede Stelle muss ohne sie verständlich sein. Bei reduzierter Bewegung kommt das
stehende Bild.

Ausblenden: Einstellungen → Allgemein → „Dayli anzeigen“ (`general.mascotHidden` in
`settings.json`). In leeren Bereichen steht dann wieder das Symbol.

Bewusst ohne Dayli: „Keine Mail ausgewählt“ und „Kein Kontakt ausgewählt“ (sie stünde sonst zweimal
neben einer leeren Liste), der Lesebereich, Formulare und der Kalender.

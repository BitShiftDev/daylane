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

## Im Code

Dayli liegt bereit, ist aber noch nirgends in der Oberfläche eingebaut. In Vorlagen zeigt sie die
Direktive `img[dlMascot]` aus `src/app/shared/mascot.ts`:

```html
<img dlMascot="staunt" />
<img dlMascot="winkt" variant="large" />
<img dlMascot="traurig" [scale]="1" [animate]="false" />
```

`MascotPose` nennt die Posen, die allein stehen können. Dayli ist Schmuck und hat `alt=""`: Was sie
zeigt, sagt der Text daneben, und jede Stelle muss ohne sie verständlich sein. Bei reduzierter
Bewegung kommt das stehende Bild.

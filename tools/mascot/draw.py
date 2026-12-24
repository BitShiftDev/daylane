"""Zeichnet Dayli, das Maskottchen von Daylane, als Pixel-SVGs.

Dayli entsteht aus Bauteilen: Textrastern mit einem Zeichen je Pixel und Flächen mit Licht von
links oben. Das Skript setzt daraus jede Pose zusammen, legt die Kontur darum und schreibt:

- `src/assets/mascot/dayli-<pose>.svg`: eine Pose
- `src/assets/mascot/dayli-<pose>-animiert.svg`: kurze Schleifen aus mehreren Posen (CSS, hält bei
  `prefers-reduced-motion` auf dem ersten Bild)
- `src/assets/mascot/dayli-gross-<pose>[-animiert].svg`: dieselben Posen in der großen Fassung
- `docs/maskottchen/bogen.svg` und `bogen-gross.svg`: alle Posen auf dunklem und hellem Grund

Gleiche Familie wie Myko, das Maskottchen von Mycel: dieselben Posen, Kontur und Augenfarbe.

Aufruf: python3 -I tools/mascot/draw.py
"""

from dataclasses import dataclass
from itertools import groupby
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / 'src' / 'assets' / 'mascot'
DOCS = ROOT / 'docs' / 'maskottchen'

# Zeichen → Farbe.
COLORS = {
    '1': '#fac9b4',  # Gefieder: Morgen
    '2': '#fbdcc0',
    '3': '#e2ebf2',
    '4': '#bfdff9',  # Mittag
    '5': '#cdd8f5',
    '6': '#ddd2f2',
    '7': '#d0abdd',  # Abend
    'N': '#46307a',  # Mütze, Nachtviolett
    'n': '#6a4fa8',  # Lichtkante der Mütze, Gefieder im Schatten
    'M': '#2f1f56',  # Mützenrand, offener Schnabel
    'K': '#ff5c45',  # Koralle: Schnabel, Füße, Siegel
    'k': '#ff9280',  # Lichtkante am Schnabel
    'q': '#c93c2a',  # Koralle im Schatten
    'W': '#ffffff',  # Brief
    'w': '#d3dcea',  # Falz unten am Brief
    'g': '#a1b4d8',  # Klappe des Briefs, Gefieder im Schatten
    'P': '#e79a7e',  # Wangen
    'E': '#14261e',  # Augen
    'H': '#a8946a',  # „z“ und Denkpunkte, auf hellem und dunklem Grund sichtbar
    'O': '#2b2418',  # Kontur
    'o': '#2b2418',  # Rand des kleinen Briefs; ohne weitere Kontur
}

# Fäden, „z“ und Denkpunkte bekommen keine Kontur, sonst verschmelzen sie zu einem Fleck.
NO_OUTLINE = 'Ho'

# Maße mit Kontur. Über der Figur bleibt Platz für „z“, Denkpunkte und Hüpfer.
WIDTH, HEIGHT, LEFT = 30, 23, 3
LARGE_WIDTH, LARGE_HEIGHT, LARGE_TOP = 48, 51, 6


class Canvas:
    """Pixel nach Koordinate; was außerhalb liegt, fällt beim Zuschneiden weg."""

    def __init__(self) -> None:
        self.pixels: dict[tuple[int, int], str] = {}

    def raster(self, x: int, y: int, rows: list[str], edge: bool = False) -> None:
        """Stempelt ein Textraster; `edge` zieht eine Kontur, wo es auf der Figur liegt."""
        new = {(x + dx, y + dy): ch for dy, row in enumerate(rows) for dx, ch in enumerate(row) if ch != '.'}
        if edge:
            self._edge(set(new))
        self.pixels.update(new)

    def _edge(self, mask: set[tuple[int, int]]) -> None:
        for x, y in mask:
            for q in neighbours(x, y):
                if q not in mask and q in self.pixels:
                    self.pixels[q] = 'O'

    def shape(self, mask, color, light=None, shade=None, edge=False, depth=2) -> None:
        """Fläche mit Lichtkante links oben und Schattenseite rechts unten (`depth` Pixel breit)."""
        if edge:
            self._edge(mask)
        middle = sum(x + y for x, y in mask) / len(mask) - 2
        for x, y in mask:
            ch = color(x, y) if callable(color) else color
            if shade and ((x + depth, y) not in mask or (x, y + 1) not in mask or (x + 1, y + 1) not in mask):
                ch = shade
            elif light and (x - 1, y - 1) in mask and (x - 2, y - 2) not in mask and x + y < middle:
                ch = light
            self.pixels[(x, y)] = ch


def neighbours(x: int, y: int) -> tuple[tuple[int, int], ...]:
    return (x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)


def ellipse(cx, cy, rx, ry):
    return {
        (x, y)
        for x in range(int(cx - rx) - 1, int(cx + rx) + 2)
        for y in range(int(cy - ry) - 1, int(cy + ry) + 2)
        if ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1
    }


def spans(y, rows):
    """Fläche aus Zeilen ab `y`, je Zeile erstes und letztes x."""
    return {(x, y + i) for i, (first, last) in enumerate(rows) for x in range(first, last + 1)}


def mirror(mask):
    """Spiegelt an der Mitte der großen Fassung."""
    return {(45 - x, y) for x, y in mask}


# Tagesverlauf aus dem App-Icon, vom Morgen (links) bis zum Abend.
DAY = '1234567'


def day(first: int, last: int):
    """Farbe des Gefieders nach x; an den Grenzen gerastert."""

    def color(x: int, y: int) -> str:
        at = (x - first) / (last - first) * len(DAY)
        i = int(at)
        if at - i > 0.72 and (x + y) % 2:
            i += 1
        return DAY[max(0, min(len(DAY) - 1, i))]

    return color


# --- Kleine Fassung ------------------------------------------------------------------------

BODY = [(3, 14), (2, 15), (1, 16), (1, 16), (1, 16), (1, 16), (1, 16), (1, 16), (1, 16), (2, 15), (3, 14), (5, 12)]
CAP = ['....nNNNNNNNNM....', '...nNNNNKKNNNNM...', '...NNNNNKKNNNMM...', '..MMMMMMMMMMMMMM..']
FOOT = ['.K.', 'KKq']
WING = ['.11.', '1211', '1221', 'P11.', '.P..']
WING_RIGHT = ['.77.', '7767', '7667', '.77n', '..n.']
WING_UP = ['...77', '..776', '.777.', '.77..']
# Umschlag von hinten mit eigener Kontur: Klappe als V, Siegel an der Spitze.
LETTER = ['oooooooooo', 'ogWWWWWWgo', 'oWgWWWWgWo', 'oWWgKKgWWo', 'oWWWKKWWWo', 'oWWWWWWWWo', 'oooooooooo']


def draw_small(c: Canvas, face: str, stance: str, lift: int) -> None:
    y = 3 - lift
    for x in (6, 13):
        c.raster(x + 1, y + 15, ['q'] * (1 + lift))
        c.raster(x, y + 16 + lift, FOOT)
    c.shape({(x + 2, py) for x, py in spans(y + 4, BODY)}, shaded_day(y + 4))
    c.raster(2, y, CAP, edge=True)
    draw_small_face(c, face, y)
    c.raster(1, y + 9, WING, edge=True)
    if stance.startswith('winkt'):
        arm = y + (4 if stance == 'winkt' else 6)
        c.raster(17, arm + 4, WING_UP, edge=True)
        c.raster(15, arm - 3, LETTER)
        return
    if stance != 'schlaeft':
        c.raster(6, y + 10, LETTER[:5] + LETTER[6:])
        c.raster(1, y + 9, WING, edge=True)
    c.raster(17, y + 9, WING_RIGHT, edge=True)


def shaded_day(top: int):
    """Tagesverlauf der kleinen Fassung mit Schatten unten und rechts."""
    body = {(x + 2, y) for x, y in spans(top, BODY)}
    plain = day(3, 19)

    def color(x: int, y: int) -> str:
        if (x, y + 1) in body and ((x + 1, y) in body or y <= top + 1):
            return plain(x, y)
        return 'P' if x < 7 else 'g' if x < 14 else 'n'

    return color


def draw_small_face(c: Canvas, face: str, y: int) -> None:
    x = 3 if face == 'schaut' else 2
    up = 1 if face == 'denkt' else 0
    for eye in (x + 5, x + 12):
        if face in ('blinzelt', 'schlaeft'):
            c.raster(eye - 1, y + 7, ['EEE'])
        elif face == 'staunt':
            c.raster(eye - (eye > 9), y + 6, ['EE'] * 3)
        else:
            c.raster(eye, y + 6 - up, ['E', 'E'])
    if face not in ('blinzelt', 'schlaeft'):
        c.raster(x + 3, y + 8, ['P'])
        c.raster(x + 14, y + 8, ['P'])
    if face in ('freude', 'staunt'):
        c.raster(x + 7, y + 7, ['.KK.', 'KKKK', 'MMMM', '.qq.'])
    elif face == 'traurig':
        c.raster(x + 7, y + 7, ['.KK.', 'KKKq', 'q..q'])
        c.raster(x + 4, y + 5, ['.E'])
        c.raster(x + 3, y + 6, ['E'])
        c.raster(x + 12, y + 5, ['E'])
        c.raster(x + 14, y + 6, ['E'])
    else:
        c.raster(x + 7, y + 7 - up, ['.KK.', 'KKKq', '.qq.'])


# --- Große Fassung -------------------------------------------------------------------------

LARGE_LETTER = [
    'gWWWWWWWWWWWWg',
    'WgWWWWWWWWWWgW',
    'WWgWWWWWWWWgWW',
    'WWWgWWWWWWgWWW',
    'WWWWgwKKwgWWWW',
    'WWWwWWKKWWwWWW',
    'WWwWWWWWWWWwWW',
    'WwWWWWWWWWWWwW',
    'wWWWWWWWWWWWWw',
]
# Tageston → sein Schatten
SHADE = {'1': 'P', '2': '1', '3': 'g', '4': 'g', '5': 'g', '6': '7', '7': 'n'}


def draw_large(c: Canvas, face: str, stance: str, lift: int) -> None:
    lift *= 2
    for x in (17, 27):
        c.raster(x, 36, ['qq'] * 6)
        c.shape(spans(41, [(x - 1, x + 2), (x - 2, x + 3), (x - 3, x + 4)]), 'K', None, 'q', depth=1)
    c.shape(spans(26 - lift, [(38, 44), (37, 45), (36, 44), (36, 42)]), '7', None, 'n')
    draw_large_body(c, lift)
    draw_large_face(c, face, lift)
    draw_large_cap(c, lift)
    wing = spans(25 - lift, [(6, 10), (5, 11), (5, 12), (5, 13), (6, 14), (7, 15), (9, 15)])
    if stance == 'winkt':
        raised = spans(17 - lift, [(39, 42), (38, 43), (37, 43), (36, 42), (35, 41), (35, 40), (35, 39), (35, 38)])
        c.shape(raised, '7', '6', 'n', edge=True)
        c.raster(32, 8 - lift, LARGE_LETTER, edge=True)
    elif stance == 'winkt-unten':
        c.shape(spans(21 - lift, [(41, 44), (38, 44), (36, 44), (35, 43), (35, 41), (35, 39)]), '7', '6', 'n', edge=True)
        c.raster(32, 13 - lift, LARGE_LETTER, edge=True)
    else:
        if stance != 'schlaeft':
            c.raster(16, 28 - lift, LARGE_LETTER, edge=True)
        c.shape(mirror(wing), '7', '6', 'n', edge=True)
    c.shape(wing, '1', '2', 'P', edge=True)


def draw_large_body(c: Canvas, lift: int) -> None:
    body = ellipse(22.5, 24 - lift, 16.2, 14.6)
    plain = day(7, 38)

    def color(x: int, y: int) -> str:
        shadow = (x, y + 2) not in body or (x + 1, y + 1) not in body
        return SHADE[plain(x, y)] if shadow else plain(x, y)

    c.shape(body, color, 'W', edge=True)


def draw_large_face(c: Canvas, face: str, lift: int) -> None:
    look = 1 if face == 'schaut' else 0
    asleep = face in ('blinzelt', 'schlaeft')
    if asleep:
        c.raster(13, 20 - lift, ['EEE'])
        c.raster(30, 20 - lift, ['EEE'])
    else:
        y = (16 if face == 'denkt' else 17) - lift
        for x in (15 + look, 29 + look):
            c.raster(x, y, ['EE'] * (4 if face == 'staunt' else 3))
        c.raster(12, 21 - lift, ['PP'])
        c.raster(32, 21 - lift, ['PP'])
    if face in ('freude', 'staunt'):
        c.shape(spans(19 - lift, [(21, 24), (20, 25), (19, 26)]), 'K', 'k', edge=True)
        c.shape(spans(22 - lift, [(20, 25), (20, 25), (21, 24), (22, 23)]), 'q', edge=True)
        c.raster(20, 22 - lift, ['MMMMMM', 'MMMMMM'])
    elif face == 'traurig':
        c.shape(spans(20 - lift, [(21, 24), (20, 25), (19, 26)]), 'K', 'k', 'q', edge=True, depth=1)
        c.raster(19, 23 - lift, ['qq....qq'])
        c.raster(12, 15 - lift, ['...EE', '.EE..'])
        c.raster(29, 15 - lift, ['EE...', '..EE.'])
    else:
        c.shape(spans(20 - lift, [(21 + look, 24 + look), (19 + look, 26 + look), (20 + look, 25 + look), (22 + look, 23 + look)]),
                'K', 'k', 'q', edge=True, depth=1)


def draw_large_cap(c: Canvas, lift: int) -> None:
    c.shape(spans(4 - lift, [(14, 31), (11, 34), (10, 35), (10, 35), (11, 34), (12, 33)]), 'N', 'n', 'M', edge=True)
    c.shape(spans(9 - lift, [(12, 33), (11, 34), (11, 34)]), 'M')
    c.shape(spans(12 - lift, [(9, 36), (12, 33)]), 'N', None, 'M', edge=True, depth=1)
    c.shape(spans(6 - lift, [(21, 24), (20, 25), (20, 25), (21, 24)]), 'K', 'k')


# --- Posen ---------------------------------------------------------------------------------


@dataclass(frozen=True)
class Pose:
    face: str
    stance: str = 'steht'
    lift: int = 0
    # Zusätze ohne Kontur: „z“ und Denkpunkte als (x, y, Raster)
    extras: tuple = ()


Z_SMALL = (16, 1, ['HHH', '.H.', 'HHH'])
Z_BIG = (20, 0, ['HHHH', '..H.', '.H..', 'HHHH'])
LARGE_Z_SMALL = (38, 3, ['HHH', '.H.', 'HHH'])
LARGE_Z_BIG = (42, 0, ['HHHHH', '...H.', '..H..', '.H...', 'HHHHH'])
DOTS = ((18, 3, ['H']), (20, 2, ['H']), (22, 1, ['H']))
LARGE_DOTS = ((40, 5, ['H']), (42, 2, ['HH', 'HH']), (45, 0, ['HH', 'HH']))


def poses(z_small, z_big, dots) -> dict[str, Pose]:
    return {
        'ruhig': Pose('ruhig'),
        'blinzelt': Pose('blinzelt'),
        'freude': Pose('freude'),
        'schaut': Pose('schaut'),
        'denkt': Pose('denkt', 'denkt', extras=dots),
        'staunt': Pose('staunt'),
        'traurig': Pose('traurig'),
        'schlaeft': Pose('schlaeft', 'schlaeft', extras=(z_small, z_big)),
        'winkt': Pose('freude', 'winkt'),
        'huepft': Pose('freude', lift=1),
    }


def animations(z_small, z_big, dots) -> dict[str, list[tuple[Pose, int]]]:
    """Schleifen: (Pose, Dauer in ms). Bewusst wenige Bilder, damit es nach Pixelkunst aussieht."""
    p = poses(z_small, z_big, dots)
    return {
        'ruhig': [(p['ruhig'], 3200), (p['blinzelt'], 160)],
        'freude': [(p['freude'], 700), (p['huepft'], 180), (p['freude'], 120), (p['huepft'], 180)],
        'winkt': [(p['winkt'], 280), (Pose('freude', 'winkt-unten'), 280)],
        # Das erste Bild zeigt alle Punkte: Es bleibt bei reduzierter Bewegung stehen.
        'denkt': [(Pose('denkt', 'denkt', extras=dots[:n]), 260) for n in (3, 0, 1, 2)],
        'schlaeft': [
            (Pose('schlaeft', 'schlaeft', extras=(z_small, z_big)), 700),
            (Pose('schlaeft', 'schlaeft', extras=(z_small,)), 700),
        ],
    }


def compose(pose: Pose) -> list[str]:
    canvas = Canvas()
    draw_small(canvas, pose.face, pose.stance, pose.lift)
    return finish(canvas, LEFT + 1, 1, WIDTH, HEIGHT, pose.extras)


def compose_large(pose: Pose) -> list[str]:
    canvas = Canvas()
    draw_large(canvas, pose.face, pose.stance, pose.lift)
    return finish(canvas, 1, LARGE_TOP, LARGE_WIDTH, LARGE_HEIGHT, pose.extras)


def finish(canvas: Canvas, dx: int, dy: int, width: int, height: int, extras) -> list[str]:
    """Legt die Kontur um die Figur, rückt sie auf ihr Feld und setzt die Zusätze darüber."""
    outlined = dict(canvas.pixels)
    for (x, y), ch in canvas.pixels.items():
        if ch not in NO_OUTLINE:
            for q in neighbours(x, y):
                if q not in canvas.pixels:
                    outlined[q] = 'O'
    field = Canvas()
    field.pixels = {(x + dx, y + dy): ch for (x, y), ch in outlined.items()}
    for x, y, rows in extras:
        field.raster(x, y, rows)
    return [''.join(field.pixels.get((x, y), '.') for x in range(width)) for y in range(height)]


# --- Dateien -------------------------------------------------------------------------------


def rects(grid: list[str], ox: int = 0, oy: int = 0) -> str:
    """Ein `rect` je waagerechtem Lauf gleicher Farbe, damit die Datei klein bleibt."""
    parts = []
    for y, row in enumerate(grid):
        x = 0
        for ch, run in ((ch, len(list(same))) for ch, same in groupby(row)):
            if ch != '.':
                parts.append(f'<rect x="{ox + x}" y="{oy + y}" width="{run}" height="1" fill="{COLORS[ch]}"/>')
            x += run
    return '\n  '.join(parts)


def svg_open(w: int, h: int, scale: int) -> str:
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w * scale}" height="{h * scale}" '
        f'viewBox="0 0 {w} {h}" shape-rendering="crispEdges">\n'
    )


def figure_svg(grid: list[str], scale: int) -> str:
    return svg_open(len(grid[0]), len(grid), scale) + f'  {rects(grid)}\n</svg>\n'


def animated_svg(grids: list[list[str]], durations: list[int], scale: int) -> str:
    """Bilder übereinander, je eines sichtbar; CSS schaltet sie hart um (step-end).

    Ohne Animation (prefers-reduced-motion oder ein Programm ohne CSS) bleibt das erste Bild.
    """
    total = sum(durations)
    css = [f'g {{ animation: {total}ms step-end infinite; }}', 'g + g { opacity: 0; }']
    start = 0
    for i, ms in enumerate(durations):
        first = 1 if i == 0 else 0
        css.append(
            f'@keyframes f{i} {{ 0% {{ opacity: {first}; }} {start / total * 100:.3f}% {{ opacity: 1; }} '
            f'{(start + ms) / total * 100:.3f}% {{ opacity: 0; }} 100% {{ opacity: {first}; }} }}'
        )
        css.append(f'.f{i} {{ animation-name: f{i}; }}')
        start += ms
    css.append('@media (prefers-reduced-motion: reduce) { g { animation: none; } }')
    layers = '\n'.join(f'  <g class="f{i}">\n  {rects(g)}\n  </g>' for i, g in enumerate(grids))
    return (
        svg_open(len(grids[0][0]), len(grids[0]), scale)
        + '  <style>\n    ' + '\n    '.join(css) + '\n  </style>\n'
        + layers + '\n</svg>\n'
    )


def sheet_svg(grids: list[list[str]], scale: int, columns: int = 5) -> str:
    """Alle Posen, oben auf dunklem, unten auf hellem Grund."""
    pad = 2
    step_x, step_y = len(grids[0][0]) + pad, len(grids[0]) + pad
    width = columns * step_x + pad
    band = -(-len(grids) // columns) * step_y + pad
    body = []
    for top, background in ((0, '#1c1826'), (band, '#f6f4ef')):
        body.append(f'<rect x="0" y="{top}" width="{width}" height="{band}" fill="{background}"/>')
        for i, grid in enumerate(grids):
            body.append(rects(grid, pad + i % columns * step_x, top + pad + i // columns * step_y))
    return svg_open(width, 2 * band, scale) + '  ' + '\n  '.join(body) + '\n</svg>\n'


def write(prefix: str, draw, parts, scale: int, sheet: Path, sheet_scale: int) -> None:
    grids = {name: draw(pose) for name, pose in poses(*parts).items()}
    for name, grid in grids.items():
        (ASSETS / f'{prefix}-{name}.svg').write_text(figure_svg(grid, scale), encoding='utf-8')
    for name, frames in animations(*parts).items():
        svg = animated_svg([draw(pose) for pose, _ in frames], [ms for _, ms in frames], scale)
        (ASSETS / f'{prefix}-{name}-animiert.svg').write_text(svg, encoding='utf-8')
    sheet.write_text(sheet_svg(list(grids.values()), sheet_scale), encoding='utf-8')


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    DOCS.mkdir(parents=True, exist_ok=True)
    for old in ASSETS.glob('dayli-*.svg'):
        old.unlink()
    write('dayli', compose, (Z_SMALL, Z_BIG, DOTS), 16, DOCS / 'bogen.svg', 8)
    write('dayli-gross', compose_large, (LARGE_Z_SMALL, LARGE_Z_BIG, LARGE_DOTS), 8, DOCS / 'bogen-gross.svg', 4)


if __name__ == '__main__':
    main()

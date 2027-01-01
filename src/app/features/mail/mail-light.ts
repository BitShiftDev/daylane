/**
 * Legt das CSS einer Mail auf ihre helle Fassung fest.
 *
 * Manche Mails bringen eigene dunkle Farben mit. Ob sie gelten, entschiede
 * sonst das System und nicht Daylane, und ihre helle Schrift stünde dann auf
 * dem weißen Grund, den die App vorgibt. Alle anderen Regeln bleiben, wie sie
 * sind, auch in derselben Bedingung, etwa `max-width`.
 */

/**
 * Die Teile von CSS, auf die es ankommt. Kommentare, Zeichenketten, Adressen
 * und maskierte Zeichen stehen nur dabei, damit in ihnen nichts ersetzt wird.
 */
const CSS_PART = new RegExp(
  [
    /\/\*[\s\S]*?(?:\*\/|$)/,
    /"[^"\\\n]*(?:\\[\s\S][^"\\\n]*)*"?/,
    /'[^'\\\n]*(?:\\[\s\S][^'\\\n]*)*'?/,
    /\\[\s\S]/,
    /(?<![\w-])url\(\s*[^"'\s)][^)]*\)?/,
    /\(\s*prefers-color-scheme\s*:\s*(?<scheme>dark|light)\s*\)/,
    /(?<property>(?<![\w-])color-scheme)(?=\s*:)/,
    /(?<pair>(?<![\w-])light-dark\()/,
    /[(),]/,
  ]
    .map(({ source }) => source)
    .join("|"),
  "gi",
);

/**
 * Bedingungen, die immer bzw. nie gelten. `(max-width: 0)` taugt nicht für
 * „nie“: Beim PDF wertet WebKitGTK die Abfragen mit der Breite 0 aus.
 */
const ALWAYS = "(min-width: 0)";
const NEVER = "(min-width: 1000000px)";

/** Offene Klammer: eine beliebige oder `light-dark(` vor bzw. nach dem Komma. */
type Open = "other" | "light" | "dark";

/**
 * Helle Fassung eines Stylesheets, eines `style`-Attributs oder einer
 * Medienabfrage:
 * - `prefers-color-scheme` gilt für `light` immer und für `dark` nie. Ersetzt
 *   wird nur diese Bedingung, damit auch `not`, `and` und Listen stimmen.
 * - Aus `light-dark(hell, dunkel)` wird `hell`.
 * - `color-scheme` verliert seine Wirkung; es gilt das des Dokuments.
 *
 * Ein Durchgang genügt, auch bei verschachtelten Klammern; das Stylesheet einer
 * Mail kann groß und absichtlich kaputt sein.
 */
export function lightCss(css: string): string {
  const open: Open[] = [];
  let result = "";
  let position = 0;
  /** So viele `light-dark(` sind gerade bei ihrer dunklen Farbe; solange fällt alles weg. */
  let inDark = 0;

  const keep = (text: string) => {
    if (inDark === 0) {
      result += text;
    }
  };

  for (const match of css.matchAll(CSS_PART)) {
    const [part] = match;
    const { scheme, property, pair } = match.groups ?? {};
    keep(css.slice(position, match.index));
    position = match.index + part.length;

    if (scheme) {
      keep(scheme.toLowerCase() === "light" ? ALWAYS : NEVER);
    } else if (property) {
      // Als Variable ohne Wirkung: So bleibt die Angabe samt Wert gültiges CSS.
      keep("--mail-color-scheme");
    } else if (pair) {
      open.push("light");
    } else if (part === "(") {
      open.push("other");
      keep(part);
    } else if (part === "," && open.at(-1) === "light") {
      open[open.length - 1] = "dark";
      inDark++;
    } else if (part === ")") {
      const closed = open.pop();
      if (closed === "dark") {
        inDark--;
      } else if (closed !== "light") {
        keep(part);
      }
    } else {
      keep(part);
    }
  }
  keep(css.slice(position));
  return result;
}

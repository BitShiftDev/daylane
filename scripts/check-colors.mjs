/**
 * Prüft, dass die Oberfläche ihre Farben nur über die Farbrollen aus
 * `src/colors.css` bezieht: keine festen Farben im übrigen Code und kein
 * Verweis auf eine Variable, die es nicht gibt.
 *
 * Aufruf: `npm run check:colors`
 */
import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

/** Hier stehen die Farbrollen selbst. */
const ROLES = "src/colors.css";

/** Dateien mit Farben, die keine Rolle sein können, und warum. */
const FIXED = new Map([
  ["src/app/features/account/welcome.html", "Logo von Microsoft"],
  ["src/app/features/account/google-button.ts", "Logo von Google, laut Vorgabe nur in diesen Farben"],
  ["src/app/features/calendar/calendar-format.ts", "Kalenderfarben aus Outlook"],
  ["src/app/features/mail/label-colors.ts", "Farben für Labels aus der Palette von Gmail"],
  ["src/app/features/mail/mail-print.ts", "Druck, immer dunkel auf weiß"],
  ["src/app/features/mail/mail-html.ts", "Mails mit eigenen Farben im hellen Design, schwarz auf weiß"],
  ["src/app/features/mail/mail-body.css", "Grund wie im Mail-Dokument"],
]);

/** Hex-Farbe als Wert; `<button #add type="button">` ist keine. */
const HEX = /#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3,4})(?=\s*[;,)}"'`]|\s+[\d/])/gi;
const FUNCTION = /(?<![\w-])(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch)\(/gi;
const NAMES =
  "white|black|gray|grey|silver|red|maroon|orange|yellow|gold|olive|green|lime|teal|cyan|aqua|blue|navy|purple|violet|indigo|magenta|fuchsia|pink|brown|beige";
const NAMED_VALUE = new RegExp(`^\\s*[\\w-]+:.*?(?<![\\w-])(${NAMES})(?![\\w-]).*;\\s*$`, "i");
const NAMED_ATTRIBUTE = new RegExp(`\\b(?:fill|stroke|color)="(${NAMES})"`, "i");

const USED = /var\(\s*(--[\w-]+)\s*\)/g;
const DEFINED = /(?:\[style\.|^\s*|[{;"'`]\s*)(--[\w-]+)(?=["'\].]|\s*:)/gm;

const files = readdirSync(join(root, "src"), { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile() && /\.(?:css|html|ts)$/.test(entry.name))
  .map((entry) => relative(root, join(entry.parentPath, entry.name)).split(sep).join("/"))
  // Tests und Beispieldaten der Demo zeigen nichts von der Oberfläche selbst.
  .filter((path) => !path.endsWith(".spec.ts") && !path.startsWith("src/app/demo/"))
  .map((path) => ({ path, text: withoutComments(readFileSync(join(root, path), "utf8")) }));

const problems = [];

for (const { path, text } of files) {
  if (path === ROLES || FIXED.has(path)) {
    continue;
  }
  text.split("\n").forEach((line, i) => {
    const found = [
      ...(line.match(HEX) ?? []),
      ...(line.match(FUNCTION) ?? []).map((name) => `${name}…)`),
      NAMED_VALUE.exec(line)?.[1],
      NAMED_ATTRIBUTE.exec(line)?.[1],
    ].filter(Boolean);
    if (found.length > 0) {
      problems.push(`${path}:${i + 1}: feste Farbe ${found.join(", ")}`);
    }
  });
}

const defined = new Set(files.flatMap(({ text }) => [...text.matchAll(DEFINED)].map((m) => m[1])));
for (const { path, text } of files) {
  text.split("\n").forEach((line, i) => {
    for (const [, name] of line.matchAll(USED)) {
      // `--fc-…` bringt FullCalendar mit.
      if (!defined.has(name) && !name.startsWith("--fc-")) {
        problems.push(`${path}:${i + 1}: ${name} ist nirgends festgelegt`);
      }
    }
  });
}

if (problems.length > 0) {
  console.error(problems.join("\n"));
  console.error(`\nFarben gehören als Rolle nach ${ROLES}; siehe docs/entwicklung.md, „Farben“.`);
  process.exit(1);
}
console.log(`Farben in ${files.length} Dateien geprüft: alle über Farbrollen.`);

/** Ersetzt Kommentare durch Leerraum, damit die Zeilennummern stimmen. */
function withoutComments(text) {
  return text
    .replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/g, (comment) => comment.replace(/[^\n]/g, " "))
    .replace(/(?<![:"'`\w])\/\/.*$/gm, "");
}

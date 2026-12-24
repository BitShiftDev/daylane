/**
 * Prüft, dass keine neuen festen Texte in den Code kommen. Texte gehören je
 * Sprache nach `src/app/texts` und für den Kern nach `src-tauri/src/texts`.
 *
 * Bis alles umgestellt ist, merkt sich `texts-baseline.json` je Datei, wie viele
 * feste Texte noch darin stehen. Die Zahl darf nur sinken; eine Datei ohne
 * Eintrag darf keine enthalten.
 *
 * Aufruf:
 *   npm run check:texts                    prüfen
 *   npm run check:texts -- --update        gesunkene Zahlen übernehmen
 *   npm run check:texts -- --list <Pfad>   zeigen, was gezählt wird
 */
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

import { findTexts, testFiles } from "./find-texts.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const BASELINE = "scripts/texts-baseline.json";
/** So viele Fundstellen zeigt eine Meldung je Datei. */
const SHOWN = 20;

/**
 * Hier stehen die Texte selbst, Tests oder erfundene Daten; `index.html` bekommt
 * seine Sprache beim Start, die Übersicht der Icons gibt es nur im Entwicklungsmodus.
 */
const EXCLUDED = [
  "src/index.html",
  "src/app/texts/",
  "src/app/demo/",
  "src/app/shared/icons/icon-gallery.ts",
  "src/app/testing/",
  "src/test-setup.ts",
  "src-tauri/src/texts/",
];

/** Vergleicht die gezählten Texte mit den gemerkten Zahlen, beide je Pfad. */
export function compare(counts, baseline) {
  const paths = [...new Set([...Object.keys(counts), ...Object.keys(baseline)])].sort();
  const changes = paths.map((path) => ({ path, now: counts[path] ?? 0, before: baseline[path] ?? 0 }));
  return {
    more: changes.filter(({ now, before }) => now > before),
    fewer: changes.filter(({ now, before }) => now < before),
  };
}

/** Die neuen gemerkten Zahlen: Gesunkenes gilt, Gestiegenes bleibt beim alten Stand. */
export function lowered(counts, baseline) {
  return Object.fromEntries(
    Object.entries(baseline)
      .map(([path, before]) => [path, Math.min(before, counts[path] ?? 0)])
      .filter(([, count]) => count > 0),
  );
}

/** Dateien unter `root`, die geprüft werden, mit Inhalt. */
export function sources(root) {
  const read = (dir, pattern) =>
    readdirSync(join(root, dir), { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile() && pattern.test(entry.name))
      .map((entry) => relative(root, join(entry.parentPath, entry.name)).split(sep).join("/"))
      .map((path) => ({ path, source: readFileSync(join(root, path), "utf8") }));

  const rust = read("src-tauri/src", /\.rs$/);
  const onlyInTests = new Set(
    rust.flatMap(({ path, source }) => {
      const isRoot = /^(?:mod|lib|main)\.rs$/.test(basename(path));
      const modules = isRoot ? dirname(path) : path.replace(/\.rs$/, "");
      return testFiles(source).map((file) =>
        file.path ? `${dirname(path)}/${file.path}` : `${modules}/${file.name}.rs`,
      );
    }),
  );
  return [...read("src", /(?<!\.spec|\.d)\.ts$|\.html$/), ...rust]
    .filter(({ path }) => !EXCLUDED.some((prefix) => path.startsWith(prefix)) && !onlyInTests.has(path))
    .sort((a, b) => (a.path < b.path ? -1 : 1));
}

function main([option, wanted]) {
  const found = new Map(
    sources(ROOT)
      .map(({ path, source }) => [path, findTexts(path, source)])
      .filter(([, texts]) => texts.length > 0),
  );
  const lines = (path) => found.get(path).map(({ line, text }) => `${path}:${line}: ${text}`);

  if (option === "--list") {
    const paths = [...found.keys()].filter((path) => path.startsWith(wanted ?? ""));
    console.log(paths.flatMap(lines).join("\n"));
    return;
  }

  const counts = Object.fromEntries([...found].map(([path, texts]) => [path, texts.length]));
  const total = (all) => Object.values(all).reduce((sum, n) => sum + n, 0);
  let baseline = JSON.parse(readFileSync(join(ROOT, BASELINE), "utf8"));
  if (option === "--update") {
    baseline = lowered(counts, baseline);
    writeFileSync(join(ROOT, BASELINE), `${JSON.stringify(baseline, null, 2)}\n`);
  }

  const { more, fewer } = compare(counts, baseline);
  for (const { path, now, before } of more) {
    console.error(`${path}: ${now} feste Texte, erlaubt sind ${before}`);
    const all = lines(path);
    console.error(all.slice(0, SHOWN).map((line) => `  ${line}`).join("\n"));
    if (all.length > SHOWN) {
      console.error(`  … alle mit: npm run check:texts -- --list ${path}`);
    }
  }
  for (const { path, now, before } of fewer) {
    console.error(`${path}: nur noch ${now} statt ${before} feste Texte`);
  }
  if (more.length > 0) {
    console.error("\nTexte gehören in die Textdateien; siehe docs/entwicklung.md, „Texte und Sprachen“.");
  }
  if (fewer.length > 0) {
    console.error("\nBitte übernehmen und mit einchecken: npm run check:texts -- --update");
  }
  if (more.length + fewer.length > 0) {
    process.exitCode = 1;
    return;
  }
  console.log(`Texte geprüft: noch ${total(counts)} feste in ${found.size} Dateien, keine neuen.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2));
}

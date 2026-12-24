// Setzt die Version an allen Stellen, die eine Nummer brauchen.
//
//   npm run version:set -- 0.4.0
//
// Vorher von Hand: die Einträge unter „Unveröffentlicht“ in CHANGELOG.md und ein
// Satz auf Deutsch und Englisch oben in .github/neues.yml. Daraus entstehen die
// Überschrift im CHANGELOG und der Release-Eintrag in der AppStream-Metainfo.

import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const VERSION = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$/;
const NEWS = ".github/neues.yml";
const METAINFO = "src-tauri/linux/io.github.BitShiftDev.daylane.metainfo.xml";
const REPO = "https://github.com/BitShiftDev/daylane";

export const FILES = [
  "package.json",
  "package-lock.json",
  "src-tauri/Cargo.toml",
  "src-tauri/Cargo.lock",
  "src-tauri/tauri.conf.json",
  METAINFO,
  "CHANGELOG.md",
  "docs/datenschutz.md",
  "docs/sicherheitskonzept.md",
];

const xml = (text) =>
  text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

/** Der oberste Eintrag aus neues.yml. Texte stehen dort in Anführungszeichen, gelesen wie JSON. */
export function latestNews(source) {
  const entry = /^- version: (".*")\n {2}de: (".*")\n {2}en: (".*")$/m.exec(source);
  if (!entry) throw new Error(`${NEWS}: kein Eintrag mit version, de und en in Anführungszeichen`);
  const [version, de, en] = entry.slice(1).map((text) => JSON.parse(text));
  return { version, de, en };
}

/** Nimmt den Inhalt aller Dateien aus FILES und gibt ihn mit der neuen Version zurück. */
export function setVersion(files, news, next, date) {
  if (!VERSION.test(next)) throw new Error(`Keine gültige Version: ${next}`);
  const old = JSON.parse(files["package.json"]).version;
  if (next === old) throw new Error(`Die Version ist schon ${old}`);
  if (news.version !== next) {
    throw new Error(`${NEWS} beginnt mit ${news.version}, es fehlt ein Eintrag für ${next}`);
  }

  const result = { ...files };
  const replace = (path, pattern, text, count = 1) => {
    const found = result[path].split(pattern).length - 1;
    if (found < 1 || (count && found !== count)) {
      throw new Error(`${path}: „${pattern}“ ${found}-mal gefunden`);
    }
    result[path] = result[path].replaceAll(pattern, () => text);
  };

  replace("package.json", `\n  "version": "${old}",`, `\n  "version": "${next}",`);
  const lock = `"name": "daylane",\n`;
  for (const indent of ["  ", "      "]) {
    const line = (version) => `${indent}${lock}${indent}"version": "${version}",`;
    replace("package-lock.json", `\n${line(old)}`, `\n${line(next)}`);
  }
  const crate = (version) => `name = "daylane"\nversion = "${version}"\n`;
  replace("src-tauri/Cargo.toml", crate(old), crate(next));
  replace("src-tauri/Cargo.lock", crate(old), crate(next));
  replace("src-tauri/tauri.conf.json", `\n  "version": "${old}",`, `\n  "version": "${next}",`);

  // Die Bilder hängen am Tag, damit sie sich für ein Release nicht mehr ändern.
  replace(METAINFO, `/daylane/v${old}/docs/`, `/daylane/v${next}/docs/`, null);
  replace(
    METAINFO,
    "  <releases>\n",
    `  <releases>
    <release version="${next}" date="${date}">
      <url type="details">${REPO}/releases/tag/v${next}</url>
      <description>
        <p>${xml(news.en)}</p>
        <p xml:lang="de">${xml(news.de)}</p>
      </description>
    </release>
`,
  );

  const heading = "## [Unveröffentlicht]\n";
  const open = result["CHANGELOG.md"].split(heading)[1]?.split(/^## \[/m)[0];
  if (!open?.trim()) throw new Error("CHANGELOG.md: unter „Unveröffentlicht“ steht nichts");
  replace("CHANGELOG.md", heading, `${heading}\n## [${next}] – ${date}\n`);
  replace(
    "CHANGELOG.md",
    `[Unveröffentlicht]: ${REPO}/compare/v${old}...HEAD\n`,
    `[Unveröffentlicht]: ${REPO}/compare/v${next}...HEAD\n[${next}]: ${REPO}/compare/v${old}...v${next}\n`,
  );

  const month = new Date(`${date}T12:00:00Z`).toLocaleDateString("de-DE", {
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
  for (const path of ["docs/datenschutz.md", "docs/sicherheitskonzept.md"]) {
    const stand = /^Stand: Version \S+, \S+ \d{4}\./m.exec(result[path])?.[0];
    if (!stand) throw new Error(`${path}: Zeile „Stand: Version …“ fehlt`);
    replace(path, stand, `Stand: Version ${next}, ${month}.`);
  }
  return result;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const file = (path) => new URL(`../${path}`, import.meta.url);
  const read = (path) => readFileSync(file(path), "utf8");
  const next = process.argv[2] ?? "";
  const date = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Berlin" });
  try {
    const before = Object.fromEntries(FILES.map((path) => [path, read(path)]));
    const after = setVersion(before, latestNews(read(NEWS)), next, date);
    for (const path of FILES) writeFileSync(file(path), after[path]);
    console.log(`Version ${next} steht in:\n${FILES.map((path) => `  ${path}`).join("\n")}`);
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}

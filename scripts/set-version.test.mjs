import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { FILES, latestNews, setVersion } from "./set-version.mjs";

const NEXT = "99.0.0";
const news = { version: NEXT, de: "Schneller & „schöner“.", en: "Faster & nicer." };

// Die echten Dateien, damit auffällt, wenn eine Stelle umzieht oder anders aussieht.
const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const files = Object.fromEntries(FILES.map((path) => [path, read(path)]));
files["CHANGELOG.md"] = files["CHANGELOG.md"].replace(
  "## [Unveröffentlicht]\n",
  "## [Unveröffentlicht]\n\n### Geändert\n\n- Etwas\n",
);
const old = JSON.parse(files["package.json"]).version;
const result = setVersion(files, news, NEXT, "2027-03-01");

test("Version steht in allen Dateien der Pakete", () => {
  assert.equal(JSON.parse(result["package.json"]).version, NEXT);
  assert.equal(JSON.parse(result["src-tauri/tauri.conf.json"]).version, NEXT);
  const lock = JSON.parse(result["package-lock.json"]);
  assert.deepEqual([lock.version, lock.packages[""].version], [NEXT, NEXT]);
  for (const path of ["src-tauri/Cargo.toml", "src-tauri/Cargo.lock"]) {
    assert.match(result[path], /name = "daylane"\nversion = "99\.0\.0"/);
  }
});

test("Metainfo: neuer Eintrag zuerst, Bilder vom neuen Tag, Text maskiert", () => {
  const metainfo = result["src-tauri/linux/io.github.BitShiftDev.daylane.metainfo.xml"];
  assert.equal(/<release version="([^"]+)" date="([^"]+)"/.exec(metainfo)[1], NEXT);
  assert.ok(metainfo.includes(`<p xml:lang="de">Schneller &amp; „schöner“.</p>`));
  assert.ok(!metainfo.includes(`/daylane/v${old}/docs/`));
  assert.ok(metainfo.includes(`<release version="${old}"`));
});

test("CHANGELOG: Einträge rutschen unter die neue Version", () => {
  const changelog = result["CHANGELOG.md"];
  assert.ok(
    changelog.includes("## [Unveröffentlicht]\n\n## [99.0.0] – 2027-03-01\n\n### Geändert"),
  );
  assert.ok(changelog.includes(`/compare/v${old}...v99.0.0\n`));
  assert.ok(changelog.includes("/compare/v99.0.0...HEAD\n"));
});

test("Stand der Dokumente", () => {
  assert.match(result["docs/datenschutz.md"], /^Stand: Version 99\.0\.0, März 2027\./m);
});

test("bricht ab, bevor etwas halb geändert ist", () => {
  assert.throws(() => setVersion(files, news, "neu", "2027-03-01"), /gültige Version/);
  assert.throws(() => setVersion(files, news, old, "2027-03-01"), /schon/);
  assert.throws(() => setVersion(files, news, "99.1.0", "2027-03-01"), /fehlt ein Eintrag/);
  const empty = files["CHANGELOG.md"].replace(/(## \[Unveröffentlicht\]\n)[^]*?(?=\n## \[)/, "$1");
  assert.throws(
    () => setVersion({ ...files, "CHANGELOG.md": empty }, news, NEXT, "2027-03-01"),
    /steht nichts/,
  );
});

test("neues.yml: oberster Eintrag", () => {
  const source = read(".github/neues.yml");
  const { version, de, en } = latestNews(source);
  assert.match(version, /^\d+\.\d+\.\d+/);
  assert.ok(de && en);
  assert.throws(() => latestNews("- version: 1.0.0\n  de: Ohne Anführungszeichen\n"), /kein Eintrag/);
});

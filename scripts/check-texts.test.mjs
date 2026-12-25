import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { compare, lowered, sources } from "./check-texts.mjs";
import { findTexts } from "./find-texts.mjs";

const texts = (path, source) => findTexts(path, source).map(({ text }) => text);

test("Vorlage: sichtbarer Text, Attribute und Ausdrücke", () => {
  const html = `
    <!-- Kommentar mit Wörtern -->
    <h1 class="Titel" id="kopf">Daylane</h1>
    <p title="Hinweis">Hallo {{ name() }}, <b>willkommen</b></p>
    <app-row fileLabel="Archivieren" kind="wide" />
    <button [title]="offen() ? 'Zuklappen' : t.open" (click)="go('next')">{{ t.open }}</button>
    @if (kind() === "Abbrechen") {
      <i>{{ n() }} · 12</i>
    } @else {
      Sonst
    }`;
  assert.deepEqual(texts("a.html", html), [
    "Titel",
    "Hinweis",
    "Hallo",
    "willkommen",
    "Archivieren",
    "Zuklappen",
    "Sonst",
  ]);
});

test("Vorlage: nennt die Zeile, auch in einer Komponente", () => {
  assert.equal(findTexts("a.html", "<p>\n</p>\n<p>Text</p>")[0].line, 3);
  const component = `
import { Component } from "@angular/core";
@Component({
  selector: "app-a",
  template: \`
    <p>{{ t.lead }}</p>
    <p>Fester Text</p>
  \`,
  styles: \`p { content: "Über"; }\`,
})
export class A {}`;
  assert.deepEqual(findTexts("a.ts", component), [{ line: 7, text: "Fester Text" }]);
});

test("TypeScript: Beschriftungen ja, Kennungen, Konsole und Vergleiche nein", () => {
  const source = `
import x from "Zurück";
// "Kommentar für alle"
type Art = "Neu" | "Alt";
const label = "Abbrechen";
const plural = \`\${n} Mails ausgewählt\`;
const german = new Intl.NumberFormat("de-DE");
const own = texts.mail.cancel;
if (event.key === "Escape" || name === "Entwürfe") {}
const key = { "Gelöscht": 1, area: "calendar", key: "ArrowUp", brand: "Daylane" };
console.error("Sprache nicht abrufbar", "für alle");
throw new Error("Das Bild hat keine Kennung");`;
  assert.deepEqual(texts("a.ts", source), ["Abbrechen", "… Mails ausgewählt", "de-DE"]);
});

test("Rust: Meldungen ja, Konsole, Tests und Bezeichner nein", () => {
  const source = `
/// Kommentar mit "Wörtern für alle"
#[error("Die Mail gibt es nicht mehr")]
fn a<'a>(x: &'a str) -> String {
    let quote = '"';
    let sql = "SELECT id FROM message WHERE id = ?1";
    let long = "Der Ordner braucht \\
                einen Namen";
    let raw = r#"Nicht "so" schnell"#;
    eprintln!("Daylane: Schlüssel fehlt {}", f("für"));
    lock.read().expect("Sperre für alle");
    x.into()
}
#[cfg(test)]
mod tests {
    fn b() { a("Grüße"); }
}
const LAST: &str = "Später";`;
  assert.deepEqual(texts("a.rs", source), [
    "Die Mail gibt es nicht mehr",
    "Der Ordner braucht einen Namen",
    'Nicht "so" schnell',
    "Später",
  ]);
});

test("Ausnahmen gelten mit Grund und nur für das Nächste", () => {
  const rust = `
fn start() -> Result<(), String> {
    // check:texts aus: nur in der Konsole
    let key = load(&["für"]).map_err(|e| format!("Schlüssel fehlt: {e}"))?;
    // check:texts aus:
    let name = "Kein Grund";
    save(key).map_err(|_| "Nicht gespeichert")
}
/// Dieser Kommentar gehört dazu.
// check:texts aus: Wörter zum Erkennen
const WORDS: &[(&str, &[&str])] = &[("antwort", &["keine", "nicht"])];
const NEXT: &str = "Später";`;
  assert.deepEqual(texts("a.rs", rust), ["Kein Grund", "Nicht gespeichert", "Später"]);

  const html = `
    <p>Davor <!-- check:texts aus: Ausschnitt einer Datei --><code title="Datei">"people": true</code> danach</p>
    <!-- check:texts aus: Muster -->
    <b>Muster</b>
    <!-- check:texts aus: -->
    <i>Kein Grund</i>`;
  assert.deepEqual(texts("a.html", html), ["Davor", "danach", "Kein Grund"]);
});

test("die Zahl je Datei darf nur sinken, neue Dateien beginnen bei null", () => {
  const baseline = { "alt.ts": 3, "weniger.ts": 5, "weg.ts": 2 };
  const counts = { "alt.ts": 4, "weniger.ts": 1, "neu.ts": 1 };
  const { more, fewer } = compare(counts, baseline);
  assert.deepEqual(more, [
    { path: "alt.ts", now: 4, before: 3 },
    { path: "neu.ts", now: 1, before: 0 },
  ]);
  assert.deepEqual(fewer.map(({ path }) => path), ["weg.ts", "weniger.ts"]);
  // Übernehmen senkt nur; was zu viel ist, bleibt ein Fehler.
  assert.deepEqual(lowered(counts, baseline), { "alt.ts": 3, "weniger.ts": 1 });
  assert.deepEqual(compare({ "alt.ts": 3 }, { "alt.ts": 3 }), { more: [], fewer: [] });
});

test("Tests, Demo und die Textdateien selbst zählen nicht", () => {
  const root = mkdtempSync(join(tmpdir(), "daylane-texts-"));
  const write = (path, source = "") => {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), source);
  };
  write("src/app/a.ts");
  write("src/app/a.html");
  write("src/app/a.spec.ts");
  write("src/app/demo/daten.ts");
  write("src/app/texts/de/mail.ts");
  write("src-tauri/src/lib.rs", "#[cfg(test)]\nmod listen;\nmod mail;");
  write("src-tauri/src/listen.rs");
  write("src-tauri/src/mail.rs", '#[cfg(test)]\n#[path = "mail_probe.rs"]\nmod e2e;\n#[cfg(test)]\nmod tests;');
  write("src-tauri/src/mail_probe.rs");
  write("src-tauri/src/mail/tests.rs");
  write("src-tauri/src/texts/auth.rs");
  try {
    assert.deepEqual(
      sources(root).map(({ path }) => path),
      ["src-tauri/src/lib.rs", "src-tauri/src/mail.rs", "src/app/a.html", "src/app/a.ts"],
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

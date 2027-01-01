// Startet die gebaute App in einem echten Fenster (WebKitGTK) und prüft, was
// nur dort schiefgehen kann: CSP und Startskripte gelten weder in den Tests
// noch in der Demo im Browser.
//
//   npm run check:package -- [Programm] [Ordner für Bilder] [Durchlauf …]
//
// Ohne Angaben: /usr/bin/daylane, dist/package-check und alle Durchläufe. Jeder Durchlauf hat
// ein eigenes, leeres Profil samt Schlüsselbund; das eigene Profil bleibt
// unberührt. Das Testkonto hat kein Token, die App geht also nicht ins Netz.

import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import {
  chmodSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  readlinkSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const APP_ID = "io.github.BitShiftDev.daylane";
const MIGRATIONS = fileURLToPath(new URL("../src-tauri/migrations/", import.meta.url));
const DRIVER_URL = "http://127.0.0.1:4444";
const WAIT_MS = 20_000;
const START_MS = 60_000;

const CLIENT_ID = "00000000-0000-0000-0000-000000000000";
const EVENT = { id: "termin-1", subject: "Paketprüfung" };

const app = resolve(process.argv[2] ?? "/usr/bin/daylane");
const shots = resolve(process.argv[3] ?? "dist/package-check");
const only = process.argv.slice(4);

// ---------- Profil ----------

/**
 * Leeres Profil in `home`; mit `layout` angemeldet und mit einem Termin heute.
 * Ohne `language` nennt seine `settings.json` wie die von früheren Versionen
 * keine Sprache; ohne beides gibt es keine, wie bei einer neuen Installation.
 * `settings` gibt den Text der Datei vor, etwa einen beschädigten.
 */
function writeProfile(home, { layout, language, settings }) {
  const config = join(home, "config", APP_ID);
  const data = join(home, "data", APP_ID);
  for (const dir of [config, data, join(home, "cache")]) {
    mkdirSync(dir, { recursive: true });
  }
  writeFileSync(join(home, "config", "user-dirs.dirs"), 'XDG_DOWNLOAD_DIR="$HOME/Downloads"\n');
  writeFileSync(join(config, "config.json"), JSON.stringify({ clientId: CLIENT_ID }));
  if (settings) {
    writeFileSync(join(config, "settings.json"), settings);
  } else if (layout || language) {
    const general = { layout, startArea: "calendar", theme: "light", introSeen: true, language };
    writeFileSync(join(config, "settings.json"), JSON.stringify({ general }));
  }
  if (layout) {
    writeDatabase(join(data, "daylane.sqlite"));
  }
}

/** Unverschlüsselte Datenbank wie aus frühen Versionen; die App verschlüsselt sie beim Start. */
function writeDatabase(path) {
  const db = new DatabaseSync(path);
  // Tabelle von sqlx, damit die App die Migrationen als erledigt erkennt.
  db.exec(`CREATE TABLE _sqlx_migrations (
    version BIGINT PRIMARY KEY, description TEXT NOT NULL,
    installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    success BOOLEAN NOT NULL, checksum BLOB NOT NULL, execution_time BIGINT NOT NULL)`);
  const done = db.prepare(
    "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) VALUES (?, ?, TRUE, ?, 0)",
  );
  for (const file of readdirSync(MIGRATIONS).filter((name) => name.endsWith(".sql")).sort()) {
    const sql = readFileSync(join(MIGRATIONS, file));
    db.exec(sql.toString());
    const [, version, description] = /^(\d+)_(.*)\.sql$/.exec(file);
    done.run(Number(version), description.replaceAll("_", " "), createHash("sha384").update(sql).digest());
  }

  db.exec(`INSERT INTO account (id, email, display_name)
    VALUES ('konto', 'test@example.org', 'Testkonto')`);
  db.exec(`INSERT INTO calendar (account_id, id, name, is_default, can_edit)
    VALUES ('konto', 'kalender', 'Kalender', 1, 1)`);
  const at = (hour) => {
    const date = new Date();
    date.setHours(hour, 0, 0, 0);
    return date.toISOString().replace(/\.\d+Z$/, "Z");
  };
  db.prepare(
    `INSERT INTO event (account_id, id, calendar_id, event_type, subject, start_at, end_at,
       is_all_day, is_organizer, show_as, is_reminder_on)
     VALUES ('konto', ?, 'kalender', 'singleInstance', ?, ?, ?, 0, 1, 'busy', 0)`,
  ).run(EVENT.id, EVENT.subject, at(10), at(12));
  db.close();
}

// ---------- WebDriver ----------

async function call(method, path, body) {
  const response = await fetch(DRIVER_URL + path, {
    method,
    // Neuere Versionen von WebKitWebDriver lehnen `text/plain` ab.
    headers: body && { "content-type": "application/json" },
    body: body && JSON.stringify(body),
    signal: AbortSignal.timeout(START_MS),
  });
  const { value } = await response.json();
  if (!response.ok) {
    throw new Error(`WebDriver: ${value?.error}: ${value?.message}`);
  }
  return value;
}

async function until(what, ms, probe) {
  const end = Date.now() + ms;
  for (;;) {
    const problem = await probe();
    if (!problem) {
      return;
    }
    if (Date.now() > end) {
      throw new Error(`${what}: ${problem}`);
    }
    await sleep(200);
  }
}

/** Fenster der App. Die Prüfungen laufen in der Seite und liefern ein Problem oder `null`. */
class Page {
  constructor(session, name) {
    this.path = `/session/${session}`;
    this.name = name;
  }

  run(script, ...args) {
    return call("POST", `${this.path}/execute/sync`, {
      script: `return (${script}).apply(null, arguments)`,
      args,
    });
  }

  expect(what, script, ...args) {
    return until(what, WAIT_MS, () => this.run(script, ...args));
  }

  async screenshot(view) {
    // Sonst zeigt das Bild manchmal noch den Stand vor der letzten Änderung.
    await sleep(300);
    const png = await call("GET", `${this.path}/screenshot`);
    writeFileSync(join(shots, `${this.name}-${view}.png`), Buffer.from(png, "base64"));
  }

  /** Wartet auf `selector` und prüft Stile und Aufbau; ein Bild entsteht auch bei Fehlern. */
  async view(view, selector, ...checks) {
    try {
      await this.expect(`${view} erscheint`, visible, selector);
      await this.expect(`${view}: Stile`, stylesApplied);
      for (const [what, script, ...args] of checks) {
        await this.expect(`${view}: ${what}`, script, ...args);
      }
      console.log(`  ✓ ${view}`);
    } finally {
      await this.screenshot(view).catch((e) => console.error(`  Kein Bild: ${e.message}`));
    }
  }

  /** Ruft wie die Oberfläche ein Kommando im Rust-Kern auf. */
  async invoke(command, args) {
    const { value, error } = await call("POST", `${this.path}/execute/async`, {
      script: `const [command, args, done] = arguments;
        window.__TAURI_INTERNALS__.invoke(command, args)
          .then((value) => done({ value }), (error) => done({ error }));`,
      args: [command, args],
    });
    if (error) {
      throw new Error(`${command}: ${error.message ?? error}`);
    }
    return value;
  }

  /** Lädt die Oberfläche neu und wartet, bis die alte Seite weg ist. */
  async reload() {
    await this.reloads(() => this.run(() => location.reload()));
  }

  /** Wartet, bis die Oberfläche wegen `action` neu geladen hat. */
  async reloads(action) {
    await this.run(() => {
      window.alteSeite = true;
    });
    await action();
    await this.expect("Neuladen", () =>
      window.alteSeite || document.readyState !== "complete" ? "alte Seite ist noch da" : null,
    );
  }

  /** Wählt in einem Auswahlfeld wie jemand mit der Maus. */
  choose(selector, value) {
    return this.run(
      (selector, value) => {
        const select = document.querySelector(selector);
        select.value = value;
        select.dispatchEvent(new Event("change", { bubbles: true }));
      },
      selector,
      value,
    );
  }

  async open(area) {
    await this.run((label) => {
      const button = [...document.querySelectorAll("button")].find(
        (b) => (b.getAttribute("aria-label") ?? b.textContent).trim() === label ||
          b.querySelector(`[aria-label="${label}"]`),
      );
      if (!button) throw new Error(`Knopf „${label}“ fehlt`);
      button.click();
    }, area);
  }
}

// ---------- Prüfungen in der Seite (laufen dort, ohne Zugriff auf dieses Modul) ----------

function visible(selector) {
  const box = document.querySelector(selector)?.getBoundingClientRect();
  if (!box) return `${selector} fehlt`;
  return box.width > 0 && box.height > 0 ? null : `${selector} hat keine Fläche`;
}

/** Verwirft die CSP ein Stylesheet, steht das Element da, hat aber keine Regeln. */
function stylesApplied() {
  const links = [...document.querySelectorAll('link[rel="stylesheet"]')];
  const inline = [...document.querySelectorAll("style")].filter((s) => s.textContent.trim());
  if (!links.length || !inline.length) return "keine Stylesheets gefunden";
  const dead = [...links, ...inline].filter((s) => !s.sheet?.cssRules.length);
  if (dead.length) {
    return `${dead.length} von ${links.length + inline.length} Stylesheets wirken nicht (CSP?)`;
  }
  return null;
}

/** Berechneter Stil, stellvertretend für die Regeln einer Komponente. */
function hasStyle(selector, property, expected) {
  const element = document.querySelector(selector);
  if (!element) return `${selector} fehlt`;
  const value = getComputedStyle(element)[property];
  return value === expected ? null : `${selector} hat ${property}: ${value} statt ${expected}`;
}

/** Wochenraster von FullCalendar: füllt die Fläche, zeigt sieben Tage und den Termin. */
function weekGrid(event) {
  const root = document.querySelector("full-calendar");
  const box = root.getBoundingClientRect();
  if (box.width < 400 || box.height < 300) return `Raster nur ${box.width} × ${box.height} groß`;
  const days = root.querySelectorAll('[role="columnheader"]').length;
  if (days < 7) return `${days} Tage statt 7`;
  const element = root.querySelector(`[data-event-id="${event.id}"]`);
  if (!element) return "Termin fehlt";
  if (!element.textContent.includes(event.subject)) return "Termin ohne Titel";
  const { width, height } = element.getBoundingClientRect();
  return width > 20 && height > 20 ? null : `Termin nur ${width} × ${height} groß`;
}

/** Titelleiste der App: oben über die ganze Breite, im Grund der Ansicht, mit drei Knöpfen. */
function titleBar(background) {
  const bar = document.querySelector("app-title-bar");
  if (!bar) return "app-title-bar fehlt";
  const { top, width, height } = bar.getBoundingClientRect();
  if (top !== 0 || width !== innerWidth || height !== 36) {
    return `${width} × ${height} groß bei ${top}`;
  }
  const buttons = bar.querySelectorAll("button").length;
  if (buttons !== 3) return `${buttons} Knöpfe statt 3`;
  const sample = document.createElement("i");
  sample.style.color = background;
  document.body.append(sample);
  const want = getComputedStyle(sample).color;
  sample.remove();
  const have = getComputedStyle(bar).backgroundColor;
  return have === want ? null : `Hintergrund ${have} statt ${want}`;
}

/** Sprache der Seite, wie `load-language.ts` sie beim Start setzt. */
function speaks(language) {
  const { lang } = document.documentElement;
  return lang === language ? null : `Seite ist auf „${lang}“ statt „${language}“`;
}

/** `below` folgt auf `above`, ohne dass freier Platz im Fenster dazwischen landet. */
function follows(above, below) {
  const [upper, lower] = [above, below].map((s) => document.querySelector(s)?.getBoundingClientRect());
  if (!upper || !lower) return `${upper ? below : above} fehlt`;
  const gap = lower.top - upper.bottom;
  return gap >= 0 && gap < 40 ? null : `${gap} px zwischen ${above} und ${below}`;
}

function showsText(selector, text) {
  return document.querySelector(selector)?.textContent.includes(text)
    ? null
    : `„${text}“ steht nicht in ${selector}`;
}

function focused(selector) {
  return document.activeElement?.matches(selector) ? null : `Fokus ist nicht auf ${selector}`;
}

function hasValue(selector, value) {
  const have = document.querySelector(selector)?.value;
  return have === value ? null : `${selector} steht auf „${have}“ statt „${value}“`;
}

/** Breite eines Uhrzeitfelds; WebKit zeichnet es selbst, „AM“ und „PM“ machen es breiter. */
function timeFieldWidth() {
  const field = document.createElement("input");
  field.type = "time";
  field.value = "15:05";
  field.style.cssText = "position: absolute; width: auto; font: 16px sans-serif";
  document.body.append(field);
  const { width } = field.getBoundingClientRect();
  field.remove();
  return width;
}

/** Klappt ein Auswahlfeld auf: Die Liste zeichnet die App in ihren Farben, nicht GTK. */
function selectOpens(selector) {
  const select = document.querySelector(selector);
  if (!select) return `${selector} fehlt`;
  if (!select.hasAttribute("aria-expanded")) {
    select.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
  }
  const list = document.getElementById(select.getAttribute("aria-controls"));
  if (!list?.matches(":popover-open")) return "Liste ist nicht offen";
  const shown = list.querySelectorAll('[role="option"]').length;
  if (shown !== select.options.length) return `${shown} Einträge statt ${select.options.length}`;
  const { width, height } = list.getBoundingClientRect();
  if (width < select.offsetWidth || height < 40) return `Liste nur ${width} × ${height} groß`;
  const [have, want] = [list, document.body].map((e) => getComputedStyle(e).backgroundColor);
  return have === want ? null : `Liste hat den Hintergrund ${have} statt ${want}`;
}

/**
 * Sichert ein Dokument als PDF. Das geht nur mit den Druckmodulen von GTK, die im Paket nicht stecken.
 * Gälte das Blatt als schmaler Bildschirm, käme der Gruß auf eine zweite Seite.
 */
async function savesPdf(page) {
  const html =
    "<!doctype html><title>Paketprüfung</title>" +
    "<style>@media (max-width: 600px) { p { break-before: page } }</style>" +
    "<h1>Paketprüfung</h1><p>Grüße</p>";
  for (const name of ["Paketprüfung.pdf", "Paketprüfung (2).pdf"]) {
    const file = await page.invoke("save_mail_pdf", { html, name: "Paketprüfung" });
    if (file.name !== name) {
      throw new Error(`PDF heißt ${file.name} statt ${name}`);
    }
    const content = readFileSync(file.path, "latin1");
    if (!content.startsWith("%PDF-")) {
      throw new Error(`${file.path} ist kein PDF`);
    }
    const pages = content.match(/\/Type\s*\/Page\b/g)?.length ?? 0;
    if (pages !== 1) {
      throw new Error(`${file.path} hat ${pages} Seiten statt einer`);
    }
  }
  const temp = join(process.env.XDG_DATA_HOME, APP_ID, "pdf");
  if (existsSync(temp)) {
    throw new Error(`${temp} ist liegen geblieben`);
  }
  console.log("  ✓ Mail als PDF");
}

/** Text, den der Kern selbst baut: Fehler zu einem Konto, das es nicht gibt. */
async function coreMessage(page) {
  const failed = await page.invoke("mail_folders", { accountId: "unbekannt" }).catch((e) => e.message);
  return String(failed).replace("mail_folders: ", "");
}

function expectEqual(what, have, want) {
  if (have !== want) {
    throw new Error(`${what}: ${have} statt ${want}`);
  }
  console.log(`  ✓ ${what}`);
}

/** Prozess der App; er muss ein Neuladen der Oberfläche überstehen. */
function appProcess() {
  const running = readdirSync("/proc").filter((pid) => {
    try {
      return /^\d+$/.test(pid) && readlinkSync(`/proc/${pid}/exe`) === realpathSync(app) &&
        readFileSync(`/proc/${pid}/environ`, "utf8").includes(`HOME=${process.env.HOME}\0`);
    } catch {
      return false;
    }
  });
  return running.join(", ") || "keiner";
}

// ---------- Durchläufe ----------

const RUNS = {
  anmeldung: {
    layout: null,
    async check(page) {
      await page.view(
        "Anmeldeseite",
        "app-welcome",
        ["Knopf zum Anmelden", hasStyle, "app-welcome .ms-button", "display", "flex"],
        ["Abstand", follows, "app-welcome .card", "app-welcome .other"],
        ["Titelleiste", titleBar, "transparent"],
      );
      // Ohne gewählte Sprache und mit LANG=C.UTF-8 ist die Seite englisch.
      await page.open("Other mail account");
      await page.view("Anderes Mailkonto", "#mail-sign-in-address");
    },
  },
  klassisch: {
    layout: "classic",
    async check(page) {
      await page.view(
        "Kalender",
        "app-calendar-shell",
        ["Leiste", hasStyle, "app-workspace .rail", "flexDirection", "column"],
        ["Wochenraster", weekGrid, EVENT],
        ["Titelleiste", titleBar, "var(--ground)"],
      );
      await page.open("Mail");
      await page.view("Mail", "app-mail-shell");
      await page.open("Kontakte");
      await page.view("Kontakte", "app-contacts-shell");
      await page.open("Einstellungen");
      await page.view("Einstellungen", "app-settings-page");
      await page.open("Allgemein");
      await page.view("Auswahlfeld", "#settings-theme", ["Liste", selectOpens, "#settings-theme"]);
    },
  },
  zeitspur: {
    layout: "lane",
    async check(page) {
      await page.view(
        "Kalender",
        "app-lane-calendar",
        ["Termin", showsText, "app-lane-calendar", EVENT.subject],
        ["Titelleiste", titleBar, "var(--bg)"],
      );
      await page.open("Mail");
      await page.view("Mail", "app-lane-mail");
      await savesPdf(page);
    },
  },
  englisch: {
    language: "en",
    env: { LANG: "de_DE.UTF-8" },
    async check(page) {
      const signIn = [
        ["Sprache", speaks, "en"],
        ["Knopf", showsText, "app-welcome .ms-button", "Sign in with Microsoft"],
      ];
      await page.view("Anmeldeseite", "app-welcome", ...signIn);
      await page.reload();
      await page.view("Anmeldeseite nach dem Neuladen", "app-welcome", ...signIn);
      expectEqual("Meldung des Kerns", await coreMessage(page), "Not signed in");
    },
  },
  // Die Umgebungsvariable zum Testen geht den Einstellungen vor.
  variable: {
    language: "de",
    env: { DAYLANE_LANGUAGE: "en" },
    async check(page) {
      await page.view("Anmeldeseite", "app-welcome", ["Sprache", speaks, "en"]);
    },
  },
  // Neue Installation auf einem System, dessen Sprache nicht dabei ist: Wer Deutsch
  // möchte, wählt es schon auf der Anmeldeseite, und dort geht es auch weiter.
  "sprachwahl-anmeldung": {
    env: { LANG: "fr_FR.UTF-8" },
    async check(page) {
      const field = "#welcome-language";
      await page.view(
        "Anmeldeseite vorher",
        field,
        ["Sprache", speaks, "en"],
        ["Wahl", hasValue, field, "system"],
      );
      const before = appProcess();
      await page.view("Sprachwahl offen", field, ["Liste", selectOpens, field]);
      await page.run(() => document.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })));

      const config = join(process.env.XDG_CONFIG_HOME, APP_ID);
      const notSaved = "app-welcome-language .error";
      chmodSync(config, 0o500);
      try {
        await page.choose(field, "de");
        await page.view(
          "Sprache nicht gespeichert",
          notSaved,
          ["Meldung", showsText, notSaved, "Could not save the settings"],
          ["Wahl", hasValue, field, "system"],
        );
      } finally {
        chmodSync(config, 0o700);
      }

      await page.reloads(() => page.choose(field, "de"));
      await page.view(
        "Anmeldeseite nachher",
        field,
        ["Sprache", speaks, "de"],
        ["Wahl", hasValue, field, "de"],
        ["Fokus", focused, field],
        ["Knopf", showsText, "app-welcome .ms-button", "Mit Microsoft anmelden"],
      );
      expectEqual("Meldung des Kerns", await coreMessage(page), "Nicht angemeldet");
      expectEqual("Prozess der App", appProcess(), before);
      const saved = JSON.parse(readFileSync(join(config, "settings.json"), "utf8"));
      expectEqual("Gespeicherte Wahl", saved.general.language, "de");
    },
  },
  // Abgeschnittene Datei aus der Zeit vor der Sprachwahl: bleibt deutsch, wie eine heile.
  "beschaedigt-alt": {
    settings: '{"general":{"theme":"li',
    env: { LANG: "en_US.UTF-8" },
    async check(page) {
      await page.view(
        "Anmeldeseite",
        "app-welcome",
        ["Sprache", speaks, "de"],
        ["Wahl", hasValue, "#welcome-language", "de"],
      );
    },
  },
  // Eine Installation aus der Zeit vor der Sprachwahl, auf einem englischen System.
  // Der Wechsel wirkt durch Speichern und Neuladen, der Kern läuft dabei weiter.
  sprachwechsel: {
    layout: "lane",
    env: { LANG: "en_US.UTF-8" },
    async check(page) {
      await page.view("Kalender vorher", "app-lane-calendar", ["Sprache", speaks, "de"]);
      expectEqual("Meldung des Kerns vorher", await coreMessage(page), "Nicht angemeldet");
      const before = appProcess();
      const germanField = await page.run(timeFieldWidth);

      await page.open("Einstellungen");
      await page.open("Allgemein");
      await page.view("Sprachwahl", "#settings-language", ["Wahl", hasValue, "#settings-language", "de"]);

      const config = join(process.env.XDG_CONFIG_HOME, APP_ID);
      chmodSync(config, 0o500);
      try {
        await page.choose("#settings-language", "en");
        await page.view(
          "Sprache nicht gespeichert",
          ".notice.error",
          ["Meldung", showsText, ".notice.error", "Einstellungen nicht gespeichert"],
          ["Wahl", hasValue, "#settings-language", "de"],
        );
      } finally {
        chmodSync(config, 0o700);
      }

      await page.reloads(() => page.choose("#settings-language", "en"));
      await page.view(
        "Sprachwahl nachher",
        "#settings-language",
        ["Sprache", speaks, "en"],
        ["Wahl", hasValue, "#settings-language", "en"],
      );
      expectEqual("Meldung des Kerns nachher", await coreMessage(page), "Not signed in");
      const englishField = await page.run(timeFieldWidth);
      if (englishField < germanField + 10) {
        throw new Error(`Uhrzeitfeld ohne „PM“: ${englishField} px breit, auf Deutsch ${germanField}`);
      }
      console.log("  ✓ Uhrzeitfeld folgt der Sprache");

      await page.open("Calendar");
      await page.view("Kalender nachher", "app-lane-calendar", [
        "Termin",
        showsText,
        "app-lane-calendar",
        EVENT.subject,
      ]);
      // Ereignisse gehen über den Kern; die neue Seite muss wieder darauf hören.
      const failed = { accountId: "konto", kind: "noAccess", message: "Probe nach dem Neuladen" };
      await page.invoke("plugin:event|emit", { event: "calendar-sync-failed", payload: failed });
      await page.view("Meldung aus einem Ereignis", "app-lane-calendar", [
        "Text",
        showsText,
        "app-lane-calendar",
        failed.message,
      ]);
      const info = await page.invoke("language");
      expectEqual("Region", info.locale, "en-US");

      await page.open("Settings");
      await page.open("General");
      await page.reloads(() => page.choose("#settings-language", "de"));
      await page.view(
        "Zurück auf Deutsch",
        "#settings-language",
        ["Sprache", speaks, "de"],
        ["Wahl", hasValue, "#settings-language", "de"],
      );
      expectEqual("Breite des Uhrzeitfelds", await page.run(timeFieldWidth), germanField);
      expectEqual("Prozess der App", appProcess(), before);
    },
  },
};

/** Ein Durchlauf in eigener D-Bus-Sitzung mit den Variablen aus `env`, siehe `main`. */
async function runOne(name) {
  const { check } = RUNS[name];
  const home = process.env.HOME;
  writeProfile(home, RUNS[name]);

  const children = [];
  const start = (command, args, options) => {
    const child = spawn(command, args, options);
    child.on("error", (e) => console.error(`${command}: ${e.message}`));
    children.push(child);
    return child;
  };
  let session;
  try {
    // Leeres Passwort: Der neue Schlüsselbund ist damit gleich offen.
    const keyring = start("gnome-keyring-daemon", ["--foreground", "--unlock", "--components=secrets"], {
      stdio: ["pipe", "ignore", "ignore"],
    });
    keyring.stdin.end("\n");
    start("WebKitWebDriver", ["--port=4444"], {
      stdio: ["ignore", "inherit", "inherit"],
      env: { ...process.env, TAURI_WEBVIEW_AUTOMATION: "true" },
    });
    await until("WebDriver startet", WAIT_MS, () =>
      call("GET", "/status").then((s) => (s.ready ? null : "nicht bereit"), (e) => e.message),
    );
    const options = { binary: app, args: [] };
    ({ sessionId: session } = await call("POST", "/session", {
      capabilities: { alwaysMatch: { "webkitgtk:browserOptions": options } },
    }));
    await check(new Page(session, name));
  } finally {
    if (session) {
      await call("DELETE", `/session/${session}`).catch(() => {});
    }
    for (const child of children) {
      child.kill();
    }
  }
}

/** Sprache und Region des eigenen Rechners sollen das Ergebnis nicht verändern. */
function withoutLocale(env) {
  const own = ([name]) => !/^(?:LC_\w+|LANGUAGE|DAYLANE_\w+)$/.test(name);
  return Object.fromEntries(Object.entries(env).filter(own));
}

async function main() {
  if (!existsSync(app)) {
    throw new Error(`${app} fehlt. Zuerst das Paket bauen und installieren.`);
  }
  mkdirSync(shots, { recursive: true });
  const unknown = only.filter((name) => !RUNS[name]);
  if (unknown.length) {
    throw new Error(`Unbekannter Durchlauf: ${unknown.join(", ")}`);
  }
  const failed = [];
  for (const name of only.length ? only : Object.keys(RUNS)) {
    console.log(name);
    const home = mkdtempSync(join(tmpdir(), "daylane-check-"));
    mkdirSync(join(home, "runtime"), { mode: 0o700 });
    const child = spawn(
      "xvfb-run",
      ["-a", "-s", "-screen 0 1280x800x24", "dbus-run-session", "--",
        process.execPath, "--disable-warning=ExperimentalWarning", fileURLToPath(import.meta.url), app, shots],
      {
        stdio: "inherit",
        env: {
          ...withoutLocale(process.env),
          CHECK_RUN: name,
          HOME: home,
          XDG_CONFIG_HOME: join(home, "config"),
          XDG_DATA_HOME: join(home, "data"),
          XDG_CACHE_HOME: join(home, "cache"),
          XDG_RUNTIME_DIR: join(home, "runtime"),
          TZ: "Europe/Berlin",
          LANG: "C.UTF-8",
          ...RUNS[name].env,
        },
      },
    );
    const [code] = await once(child, "exit");
    if (code !== 0) {
      failed.push(name);
    }
    rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
  console.log(`Bilder: ${shots}`);
  if (failed.length) {
    throw new Error(`Paketprüfung fehlgeschlagen: ${failed.join(", ")}`);
  }
}

try {
  await (process.env.CHECK_RUN ? runOne(process.env.CHECK_RUN) : main());
} catch (e) {
  // In GitHub Actions als Anmerkung am Lauf, sonst als normale Zeile.
  console.error(`${process.env.GITHUB_ACTIONS ? "::error::" : "✗ "}${e.message}`);
  process.exitCode = 1;
}

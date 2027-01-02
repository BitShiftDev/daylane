// Geht auf Englisch durch die Hauptansichten der gebauten Demo und sucht nach
// deutschen Resten und nach Text, der im kleinsten Fenster nicht ganz zu lesen ist.
//
//   npx ng build --configuration production,demo --output-path dist/demo
//   npm run check:demo -- [Ordner der Demo] [Ordner für Bilder]
//
// Ohne Angaben: dist/demo, Bilder nur auf Wunsch. Braucht Chromium oder Chrome,
// sonst nichts; gesteuert wird über das DevTools-Protokoll. Ein anderes Programm
// nennt die Umgebungsvariable CHROME.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, resolve, sep } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const demo = resolve(process.argv[2] ?? "dist/demo", "browser");
const shots = process.argv[3] && resolve(process.argv[3]);
const WAIT_MS = 10_000;
/** Strg im DevTools-Protokoll. */
const CTRL = 2;
/** So viele Durchläufe gehen gleichzeitig durch die Demo, jeder in einem eigenen Profil. */
const AT_ONCE = 5;

const TYPES = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
};

// ---------- In der Seite (läuft dort, ohne Zugriff auf dieses Modul) ----------

/** Vor allem anderen: feste Uhrzeit, damit jeder Lauf dasselbe sieht, und die Einstellungen der Demo. */
function prepare(settings) {
  const Real = Date;
  const began = Real.now();
  // Mittwoch, 13. Januar 2027, 10:20 Uhr.
  const now = () => new Real(2027, 0, 13, 10, 20).getTime() + Real.now() - began;
  globalThis.Date = class extends Real {
    constructor(...args) {
      if (args.length) super(...args);
      else super(now());
    }
    static now() {
      return now();
    }
  };
  if (!localStorage.getItem("daylane.demo.settings")) {
    localStorage.setItem("daylane.demo.settings", JSON.stringify(settings));
  }
}

/** Sichtbares und Vorgelesenes auf Deutsch, dazu Text, der nicht ganz zu lesen ist. */
function problems() {
  // Umlaute, deutsche Anführungszeichen und Wörter, die in keinem englischen Satz vorkommen.
  const GERMAN =
    /[äöüßÄÖÜ„]|\b(und|oder|der|das|dem|nicht|ist|sind|mit|von|vom|zum|zur|dein\w*|ein|eine[nmr]?|kein\w*|für|noch|wird|wurde\w*|heute|gestern|Uhr|Tage?|Woche|Monat|Konto|Konten|Termine?|Ordner|Mails|Personen|Kontakte?|Suchen|Kalender|Regeln?|Einstellungen|Anmeld\w*|Abmeld\w*|Abbrechen|Speichern|Entfernen|Verwerfen|Verschieben|Entwurf|Betreff|Antworten|Rechnung|Projekte|Posteingang)\b/;
  const found = new Set();
  const shown = (element) => element.checkVisibility({ visibilityProperty: true }) && element.getClientRects().length > 0;
  const short = (text) => text.replace(/\s+/g, " ").trim().slice(0, 90);

  const documents = [document];
  for (const frame of document.querySelectorAll("iframe")) {
    if (frame.contentDocument) documents.push(frame.contentDocument);
  }
  for (const root of documents) {
    for (const element of root.querySelectorAll("body, body *")) {
      // Namen von Sprachen stehen in ihrer eigenen.
      if (["STYLE", "SCRIPT"].includes(element.tagName) || element.closest("[lang=de]")) continue;
      const texts = [...element.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent);
      for (const name of ["aria-label", "title", "placeholder", "alt"]) texts.push(element.getAttribute(name) ?? "");
      for (const text of texts) {
        if (GERMAN.test(text)) found.add(`deutsch: ${short(text)}`);
      }
    }
  }

  const canvas = document.createElement("canvas").getContext("2d");
  const inner = (element) => {
    const style = getComputedStyle(element);
    canvas.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    return element.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  };
  const CHROME = "button, label, legend, h1, h2, h3, th, dt, summary, .hint, [role=menuitem], [role=tab]";
  for (const element of document.querySelectorAll(CHROME)) {
    // Namen, Betreffe und Titel von Terminen kürzt Daylane mit Absicht.
    if (!shown(element) || element.closest(".visually-hidden, full-calendar, app-lane-track, [data-key], .folder")) continue;
    const { overflowX, display, textOverflow } = getComputedStyle(element);
    if (display !== "inline" && overflowX !== "visible" && textOverflow !== "ellipsis" && element.scrollWidth > element.clientWidth + 1) {
      found.add(`abgeschnitten: ${short(element.textContent)}`);
    }
  }
  for (const element of document.querySelectorAll(`${CHROME}, p, li, code, pre`)) {
    if (!shown(element) || element.closest(".visually-hidden, full-calendar, app-lane-track")) continue;
    const { left, right, width } = element.getBoundingClientRect();
    if (width > 0 && (right > innerWidth + 1 || left < -1)) found.add(`ragt hinaus: ${short(element.textContent)}`);
  }
  for (const field of document.querySelectorAll("input[placeholder], select")) {
    if (!shown(field)) continue;
    const text = field.placeholder ?? field.selectedOptions[0]?.textContent.trim() ?? "";
    if (inner(field) + 1 < canvas.measureText(text).width) found.add(`zu lang fürs Feld: ${short(text)}`);
  }
  return [...found];
}

/** Klickt auf den Knopf, Link oder die Zeile mit dieser Beschriftung; `null`, wenn es ging. */
function clickLabel(label) {
  const named = (e) => (e.getAttribute("aria-label") ?? e.textContent).replace(/\s+/g, " ").trim();
  const clickable = [...document.querySelectorAll("button, a, summary, [role=menuitem], input[type=radio]")];
  const target = clickable.find(
    (e) => e.getClientRects().length > 0 &&
      (named(e) === label || [...e.querySelectorAll("[aria-label]")].some((i) => named(i) === label)),
  );
  target?.click();
  return target ? null : `Knopf „${label}“ fehlt`;
}

function clickSelector(selector) {
  const target = [...document.querySelectorAll(selector)].find((e) => e.getClientRects().length > 0);
  target?.click();
  return target ? null : `${selector} fehlt`;
}

/** Klickt auf die Zeile der Liste, in der das steht. */
function clickRow(text) {
  const target = [...document.querySelectorAll("[data-key]")].find(
    (e) => e.getClientRects().length > 0 && e.textContent.includes(text),
  );
  target?.click();
  return target ? null : `Zeile mit „${text}“ fehlt`;
}

function visible(selector) {
  return [...document.querySelectorAll(selector)].some((e) => e.getClientRects().length > 0) ? null : `${selector} fehlt`;
}

function hidden(selector) {
  return [...document.querySelectorAll(selector)].some((e) => e.getClientRects().length > 0) ? `${selector} steht noch da` : null;
}

function hasValue(selector, value) {
  const have = document.querySelector(selector)?.value;
  return have === value ? null : `${selector} steht auf „${have}“ statt „${value}“`;
}

function hasText(selector, text) {
  const shown = document.querySelector(selector)?.textContent ?? "";
  return shown.includes(text) ? null : `„${text}“ fehlt in „${shown}“`;
}

/** Steht das im Text der offenen Mail? */
function inText(text) {
  const shown = document.querySelector("app-compose-form [role=textbox][aria-multiline]")?.textContent ?? "";
  return shown.includes(text) ? null : `„${text}“ fehlt in „${shown}“`;
}

/** Nach dem Wechsel der Sprache geht es dort weiter, wo die Wahl steht. */
function speaks(language, field) {
  const { lang } = document.documentElement;
  if (lang !== language) return `Seite ist auf „${lang}“ statt „${language}“`;
  return document.querySelector(field)?.getClientRects().length ? null : `${field} ist nicht zu sehen`;
}

// ---------- Browser ----------

/** Eine Verbindung für alle Seiten; Antworten kommen über die Nummer der Anfrage zurück. */
class Browser {
  static async start(profile) {
    const program = process.env.CHROME ??
      ["google-chrome", "chromium", "chromium-browser"].find((name) => spawnSync("which", [name]).status === 0);
    if (!program) {
      throw new Error("Weder Chrome noch Chromium gefunden; CHROME nennt ein anderes Programm.");
    }
    const child = spawn(
      program,
      ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run",
        "--disable-gpu", "--hide-scrollbars", "--lang=en-GB", "about:blank"],
      { stdio: ["ignore", "ignore", "pipe"], env: { ...process.env, TZ: "Europe/Berlin" } },
    );
    const url = await new Promise((found, failed) => {
      let log = "";
      child.on("error", failed);
      child.on("exit", () => failed(new Error(`${program} beendet sich: ${log}`)));
      child.stderr.on("data", (data) => {
        log += data;
        const match = /ws:\/\/\S+/.exec(log);
        if (match) found(match[0]);
      });
    });
    const socket = new WebSocket(url);
    await new Promise((open, failed) => {
      socket.onopen = open;
      socket.onerror = () => failed(new Error("Keine Verbindung zum Browser"));
    });
    return new Browser(child, socket);
  }

  constructor(child, socket) {
    this.child = child;
    this.socket = socket;
    this.waiting = new Map();
    this.next = 1;
    socket.onmessage = ({ data }) => {
      const { id, result, error } = JSON.parse(data);
      const reply = this.waiting.get(id);
      this.waiting.delete(id);
      if (error) reply?.reject(new Error(error.message));
      else reply?.resolve(result);
    };
  }

  send(method, params = {}, sessionId = undefined) {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params, sessionId }));
    return new Promise((resolve, reject) => this.waiting.set(id, { resolve, reject }));
  }

  async page(name, settings) {
    const { browserContextId } = await this.send("Target.createBrowserContext");
    const { targetId } = await this.send("Target.createTarget", { url: "about:blank", browserContextId });
    const { sessionId } = await this.send("Target.attachToTarget", { targetId, flatten: true });
    const page = new Page(this, sessionId, name);
    await page.send("Page.enable");
    // Die kleinste Fenstergröße aus `tauri.conf.json`.
    await page.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 600, deviceScaleFactor: 1, mobile: false });
    // Sonst gilt die Seite im Hintergrund als verborgen und zeichnet nicht.
    await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${prepare})(${JSON.stringify(settings)})` });
    return page;
  }

  stop() {
    this.socket.close();
    this.child.removeAllListeners("exit");
    this.child.kill();
  }
}

class Page {
  constructor(browser, session, name) {
    Object.assign(this, { browser, session, name, views: 0, found: [] });
  }

  send(method, params) {
    return this.browser.send(method, params, this.session);
  }

  async run(script, ...args) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", {
      expression: `(${script})(...${JSON.stringify(args)})`,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails) {
      throw new Error(exceptionDetails.exception?.description ?? exceptionDetails.text);
    }
    return result.value;
  }

  /** Wartet, bis `script` kein Problem mehr nennt. */
  async until(script, ...args) {
    const end = Date.now() + WAIT_MS;
    for (;;) {
      // Beim Neuladen verschwindet die Seite unter der Anfrage.
      const problem = await this.run(script, ...args).catch((e) => e.message);
      if (!problem) return;
      if (Date.now() > end) throw new Error(problem);
      await sleep(50);
    }
  }

  async open(address) {
    await this.send("Page.navigate", { url: address });
    await this.until(visible, "app-workspace, app-welcome");
    await sleep(400);
  }

  async click(...labels) {
    for (const label of labels) {
      await this.until(clickLabel, label);
      await sleep(150);
    }
  }

  async press(selector) {
    await this.until(clickSelector, selector);
    await sleep(150);
  }

  async type(selector, text) {
    await this.until(visible, selector);
    await this.run((s) => document.querySelector(s).focus(), selector);
    await this.send("Input.insertText", { text });
    await sleep(250);
  }

  /** Wählt in einem Auswahlfeld wie jemand mit der Maus. */
  async choose(selector, value) {
    await this.until(visible, selector);
    await this.run(
      (s, v) => {
        const field = document.querySelector(s);
        field.value = v;
        field.dispatchEvent(new Event("change", { bubbles: true }));
      },
      selector,
      value,
    );
  }

  async key(key, code, keyCode, modifiers = 0) {
    for (const type of ["keyDown", "keyUp"]) {
      await this.send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode: keyCode, modifiers });
    }
    await sleep(200);
  }

  /** Prüft, was gerade zu sehen ist. */
  async view(name) {
    await sleep(200);
    this.views++;
    for (const problem of await this.run(problems)) {
      this.found.push(`${this.name}, ${name}: ${problem}`);
    }
    if (shots) {
      const { data } = await this.send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(shots, `${this.name}-${name}.png`), Buffer.from(data, "base64"));
    }
  }
}

// ---------- Durchläufe ----------

const SECTIONS = [
  "Accounts", "General", "Colours", "Mail", "Automatic replies", "Rules", "Calendar", "Notifications", "Background",
];

async function settingsPages(page) {
  await page.click("Settings");
  for (const section of SECTIONS) {
    // „Mail“ und „Calendar“ heißen auch die Bereiche.
    await page.press(`app-settings-page li:nth-child(${SECTIONS.indexOf(section) + 1}) .section-link`);
    await page.view(`Einstellungen ${section}`);
    if (section === "Mail") await signatures(page);
  }
}

/** Legt eine Signatur an, löscht sie ohne Namen wieder und fragt bei der Vorgabe für Arbeit nach. */
async function signatures(page) {
  const section = "app-signature-section";
  await page.press(`${section} .new`);
  await page.until(visible, "#signature-name");
  await page.view("Neue Signatur");
  await page.key("Backspace", "Backspace", 8);
  await page.click("Work");
  await page.until(hasValue, "#signature-name", "Work");
  await page.view("Signatur ohne Namen und offene Signatur");
  await page.click("Delete “(No name)”", "Delete");
  await page.until(hidden, `${section} .step`);
  await page.click("Delete “Work”");
  await page.view("Signatur löschen");
  await page.click("Delete");
  await page.until(hasValue, "#settings-signature-newMail", "");
  await page.view("Vorgabe gelöscht");
}

/** Wechselt in der offenen Mail die Signatur, holt die alte zurück und geht zu den Einstellungen. */
async function signatureMenu(page, name) {
  const menu = "app-signature-menu .menu.open";
  const chosen = (entry) => `app-signature-menu [role=menuitem]:nth-of-type(${entry}) [aria-label=selected]`;
  await page.click("Signature");
  await page.until(visible, menu);
  await page.view(`${name}, Menü Signatur`);
  await page.press(`${menu} [role=menuitem]:nth-of-type(3)`);
  await page.until(hidden, menu);
  await page.until(inText, "All the best");
  // Die Schreibmarke steht wieder im Text, Strg+Z gilt also ihm.
  await page.key("z", "KeyZ", 90, CTRL);
  await page.click("Signature");
  await page.until(hidden, chosen(3));
  await page.press(`${menu} [role=menuitem]:nth-of-type(4)`);
  await page.until(hidden, menu);
  await page.click("Signature");
  await page.until(visible, chosen(4));
  await page.view(`${name} ohne Signatur`);
  await page.click("Manage signatures…");
  await page.until(visible, "app-signature-section");
}

/** Google neben Microsoft anmelden: Bis zum ersten Abruf fehlen seine Mails unter „Alle Konten“. */
async function addGoogle(page) {
  await page.press("app-welcome .ms-button");
  await page.until(visible, "app-workspace [data-key]");
  await page.click("Settings");
  await page.click("Sign in with Google");
  await page.until(visible, "app-account-list li + li");
  await page.press("app-account-switcher .trigger");
  await page.press("app-account-switcher .together");
  await page.click("Mail");
  await page.until(visible, "app-mail-notices .info");
  await page.view("Mails von Google fehlen noch");
  await page.until(hidden, "app-mail-notices .info");
  await page.view("Mails von Google sind da");
}

/** Gibt der offenen Mail das Label „Travel“, nimmt es ihr wieder und macht das rückgängig. */
async function labelByKeyboard(page, open = true) {
  if (open) {
    await page.key("l", "KeyL", 76);
  }
  await page.until(visible, "app-label-picker .row:enabled");
  await page.view("Auswahl der Labels");
  await page.type("app-label-picker input", "trav");
  await page.view("Label suchen");
  // Der erste Druck hakt den Treffer an, der zweite übernimmt.
  await page.key("Enter", "Enter", 13);
  await page.until(visible, "app-label-picker [aria-label='Travel'][aria-checked=true]");
  await page.key("Enter", "Enter", 13);
  await page.until(hidden, "app-label-picker");
  const travel = "app-thread-message .label[title='Travel']";
  await page.until(visible, travel);
  await page.view("Label vergeben");
  await page.press(`${travel} .remove`);
  await page.until(hidden, travel);
  await page.click("Undo");
  await page.until(visible, travel);
  await page.press(`${travel} .remove`);
  await page.until(hidden, travel);
}

/** Lehnt einen vergebenen Namen ab, legt ein Label an, färbt „Club“ um und löscht „Move“ endgültig. */
async function manageLabels(page) {
  const row = (label) => `app-label-list li:has([title='${label}'])`;
  const choose = async (label, entry) => {
    await page.press(`${row(label)} app-row-menu button`);
    await page.until(visible, `${row(label)} .menu.open [role=menuitem]`);
    if (entry === undefined) return;
    await page.press(`${row(label)} .menu.open [role=menuitem]:nth-of-type(${entry})`);
    await page.until(visible, "app-label-dialog dialog");
  };
  const submit = "app-label-dialog [type=submit]:enabled";

  await page.press("app-label-list .head button");
  await page.type("#label-name", "travel");
  await page.view("Neues Label");
  await page.press(submit);
  await page.until(visible, "app-label-dialog [role=alert]");
  await page.view("Name des Labels vergeben");
  await page.type("#label-name", " 2027");
  await page.press(submit);
  await page.until(hidden, "app-label-dialog dialog");
  await page.until(visible, "app-label-list [title='travel 2027']");

  await choose("Club");
  await page.view("Menü eines Labels");
  await page.press(`${row("Club")} .menu.open [role=menuitem]:nth-of-type(2)`);
  await page.view("Label bearbeiten");
  await page.press("app-label-dialog .swatch[title='Teal'] input");
  await page.press(submit);
  await page.until(hidden, "app-label-dialog dialog");

  await page.press("app-label-list > .below");
  await page.until(visible, "app-label-list [title='Library']");
  await page.view("Alle Labels");
  await page.press("app-label-list > .below");
  await choose("Move", 4);
  await page.until(visible, submit);
  await page.view("Label löschen");
  await page.press(submit);
  await page.until(hidden, "app-label-dialog dialog");
  await page.until(hidden, "app-label-list [title='Move']");
}

const FORM = "app-compose-form [role=textbox][aria-multiline]";

/** Antwortet, holt die Mail einmal zurück, füllt den Postausgang und setzt einen Entwurf fort. */
async function sendFromGoogle(page, sendReply) {
  await page.press("app-welcome .google-button");
  await page.until(clickRow, "Moving on Saturday");
  await page.until(visible, "app-thread-message app-mail-body");
  await page.click("Reply");
  await page.type(FORM, "I’ll bring cake.");
  await page.view("Antwort");
  await page.click(sendReply);
  await page.until(hidden, "app-compose-form");
  await page.until(visible, "app-undo-toast button");
  await page.view("Bedenkzeit");
  await page.click("Undo");
  await page.until(inText, "I’ll bring cake.");
  await page.click(sendReply);
  await page.until(hidden, "app-compose-form");
  // Erst nach den zehn Sekunden Bedenkzeit geht sie hinaus.
  await sleep(6000);
  await page.until(visible, "li:nth-of-type(3) > app-thread-message");
  await page.view("Gesendete Antwort in der Unterhaltung");

  // Bei der einen bleibt offen, ob sie hinausging, die andere trifft auf das Sendelimit.
  for (const word of ["unclear", "limit"]) {
    await page.click("New message");
    await page.type("#compose-to", `test@${word}.example`);
    await page.type("#compose-subject", `Cake, ${word}`);
    await page.click("Send");
    await page.until(hidden, "app-compose-form");
  }
  await sleep(6000);
}

/** Im Postausgang: die unklare Mail ablegen; die am Sendelimit wartet weiter. */
async function outboxOfGoogle(page) {
  const unclear = "app-outbox-panel .stuck";
  await page.until(visible, unclear);
  await page.until(hasText, "app-outbox-panel", "right now");
  await page.view("Postausgang");
  await page.click("File as sent");
  await page.until(hidden, unclear);
}

/** Setzt den Entwurf fort, den jemand im Browser begonnen hat. */
async function continueDraft(page) {
  await page.click("Drafts");
  await page.until(clickRow, "A present for Mira");
  await page.until(inText, "opera tickets");
  await page.view("Entwurf aus dem Browser");
}

const RUNS = {
  "zeitspur-mail": {
    layout: "lane",
    introSeen: false,
    async steps(page) {
      await page.view("Angekommen");
      await page.click("Got it");
      await page.press("app-arrived-group [data-key]");
      await page.view("Mail");
      await page.click("Reply");
      await page.click("Send later");
      await page.view("Antwort");
      await page.click("Close and keep as draft");
      await page.key("Escape", "Escape", 27);
      await page.click("Folders");
      await page.view("Ordner");
      await page.type("app-lane-finder input", "an");
      await page.view("Suchfeld");
      await page.key("Escape", "Escape", 27);
      await page.click("Keyboard shortcuts");
      await page.view("Tastenkürzel");
      await page.key("Escape", "Escape", 27);
      await page.press("app-arrived-group [data-key]");
      await page.click("Reply");
      await signatureMenu(page, "Antwort");
    },
  },
  "zeitspur-kalender": {
    layout: "lane",
    lang: "en-US",
    async steps(page) {
      await page.click("Calendar");
      for (const view of ["Day", "Month", "Week"]) {
        await page.click(view);
        await page.view(`Kalender ${view}`);
      }
      await page.click("New event");
      await page.view("Terminformular");
      await page.click("Cancel");
      await page.click("People");
      await page.view("Personen");
      await page.press("app-lane-people ul button");
      await page.view("Person");
      await page.click("Edit");
      await page.view("Kontaktformular");
    },
  },
  "zeitspur-einstellungen": { layout: "lane", steps: settingsPages },
  "klassisch-mail": {
    layout: "classic",
    async steps(page) {
      await page.view("Liste");
      await page.press("app-message-list [data-key]");
      await page.view("Mail");
      await page.click("More");
      await page.view("Menü");
      await page.key("Escape", "Escape", 27);
      await page.click("New message", "Send later");
      await page.view("Neue Mail");
      await page.click("Contacts");
      await page.view("Kontakte");
      await page.click("New contact");
      await page.view("Kontaktformular");
      await page.click("Mail");
      await signatureMenu(page, "Neue Mail");
    },
  },
  "klassisch-kalender": {
    layout: "classic",
    lang: "en-US",
    async steps(page) {
      await page.click("Calendar");
      for (const view of ["Day", "Month", "Week"]) {
        await page.click(view);
        await page.view(`Kalender ${view}`);
      }
      await page.press('[data-event-id="projektplan"]');
      await page.view("Einladung");
      await page.click("New event");
      await page.view("Terminformular");
    },
  },
  "klassisch-einstellungen": { layout: "classic", lang: "en-US", steps: settingsPages },
  regeln: {
    layout: "lane",
    async steps(page) {
      await page.click("Settings", "Rules", "New rule", "Save");
      await page.view("Regel mit Fehler");
      await page.click("Cancel", "Tidy up…");
      await page.view("Aufräumen");
      await page.click("Cancel", "Show");
      await page.view("Verlauf");
    },
  },
  sprachwahl: {
    layout: "classic",
    async steps(page) {
      const choose = (value) => page.choose("#settings-language", value);
      await page.click("Settings", "General");
      await choose("de");
      await page.until(speaks, "de", "#settings-language");
      await choose("en");
      await page.until(speaks, "en", "#settings-language");
      await page.view("Sprachwahl");

      // Ein angefangener Termin ginge verloren: erst die Rückfrage, dann der Wechsel.
      await page.click("Calendar", "New event");
      await page.type("#event-subject", "Budget");
      await page.click("Settings", "General");
      await choose("de");
      await page.until(visible, "app-unsaved-question dialog");
      await page.view("Rückfrage");
      await page.click("Keep editing");
      await page.until(speaks, "en", "#settings-language");
      await choose("de");
      await page.click("Discard");
      await page.until(speaks, "de", "#settings-language");
    },
  },
  ...Object.fromEntries(
    ["abgemeldet", "ohne-client-id", "alte-datenbank", "offline", "abgelaufen", "entzogen", "ein-konto"].map((variant) => [
      variant,
      {
        layout: "lane",
        variant,
        async steps(page) {
          // Manches meldet sich erst kurz nach dem Start.
          await sleep(1800);
          await page.view("Start");
        },
      },
    ]),
  ),
  imap: {
    layout: "lane",
    introSeen: false,
    variant: "imap",
    async steps(page) {
      const address = "#mail-sign-in-address";
      const password = "#mail-sign-in-password";
      const search = async (text) => {
        await page.type(address, text);
        await page.click("Next");
      };
      await page.view("Angekommen");
      await page.click("Settings");
      await page.view("Konten");
      await page.press("app-account-list input[role=switch]");
      await page.click("Sign out");
      await page.view("Lokaler Kalender und Abmelden");
      await page.click("Cancel", "Calendar");
      await page.view("Lokaler Kalender");
      await page.click("New event");
      await page.view("Termin ohne Einladungen");
      await page.click("Cancel", "Settings");
      await page.click("Other mail account", "Next");
      await page.view("Ohne Adresse");
      await search("anna@gmail.com");
      await page.until(visible, password);
      await page.view("App-Passwort");
      await page.click("Cancel", "Other mail account");
      await search("anna@outlook.com");
      await page.until(visible, "app-mail-sign-in .content");
      await page.view("Bei Microsoft");
      await page.click("Cancel", "Other mail account");
      await search("anna@unknown.example");
      await page.until(visible, password);
      await page.click("Sign in");
      await page.view("Server von Hand");
      await page.click("Cancel", "Other mail account");
      await search("committee@rowingclub.example");
      await page.type(password, "wrong");
      await page.click("Sign in");
      await page.until(visible, "app-mail-sign-in [role=alert]");
      await page.view("Falsches Passwort");
    },
  },
  "imap-passwort": {
    layout: "classic",
    variant: "imap-passwort",
    async steps(page) {
      await sleep(1800);
      await page.click("Sign in again");
      await page.until(visible, "#mail-sign-in-password");
      await page.view("Passwort erneuern");
    },
  },
  google: {
    layout: "lane",
    introSeen: false,
    variant: "google",
    async steps(page) {
      await page.view("Anmeldeseite");
      await page.press("app-welcome .google-button");
      await page.view("Wartet auf Google");
      await page.until(visible, "app-arrived dl-empty-state");
      await page.view("Mails laden");
      await page.until(visible, "app-arrived-group [data-key] .label + .label + .more");
      await page.view("Angekommen");
      await page.click("Got it");
      await page.press("app-arrived-group [data-key]");
      await page.until(visible, "app-thread-message app-mail-body");
      await page.until(visible, "app-message-attachments button");
      await page.until(visible, "app-thread-message .label + .label + .label");
      await page.view("Mail mit Anhang und Labels");
      await labelByKeyboard(page);
      await page.click("Back", "Folders");
      await page.until(visible, "app-lane-folder .older");
      await page.view("Ältere Mails laden");
      await page.type("app-lane-finder input", "lease");
      await page.key("Enter", "Enter", 13);
      await page.until(visible, "app-lane-folder [data-key]");
      await page.view("Treffer bei Gmail");
      // „Travel“ hat noch niemand geöffnet; seine Mails kommen in zwei Abschnitten.
      await page.press("app-label-list [title='Travel']");
      await page.until(visible, "app-lane-folder dl-empty-state");
      await page.view("Label lädt");
      await page.until(visible, "app-lane-folder [data-key]");
      await page.until(visible, "app-lane-folder .older");
      await page.view("Label in der Ordnerleiste");
      await page.until(hidden, "app-lane-folder .older");
      await page.press("app-label-list [title='Club']");
      await page.until(visible, "app-lane-folder [data-key]");
      await page.press("app-lane-folder [data-key]");
      await page.until(visible, "app-thread-message .label .open");
      await page.press("app-thread-message .label[title='Club/Choir'] .open");
      await page.until(visible, "app-label-list [aria-current][title='Club/Choir']");
      await page.view("Verschachteltes Label");
      await manageLabels(page);
      // Ausgeblendet ist es nur über das Suchfeld zu finden.
      await page.type("app-lane-finder input", "library");
      await page.until(visible, "app-lane-finder [role=option]");
      await page.view("Label im Suchfeld");
      await page.key("Enter", "Enter", 13);
      await page.until(visible, "app-label-list [aria-current][title='Library']");
      await page.click("Arrived");
      await page.press("app-arrived-group input[type=checkbox]");
      await page.view("Auswahl");
      await page.press("app-arrived-group input[type=checkbox]:not(:checked)");
      await page.click("Labels…");
      await page.until(visible, "app-label-picker [aria-checked=mixed]:enabled");
      await page.view("Labels mehrerer Mails");
      await page.key("Escape", "Escape", 27);
      await page.until(hidden, "app-label-picker");
      await page.click("Folders", "Deleted Items");
      await page.until(visible, "app-lane-folder [data-key]");
      await page.view("Papierkorb");
      await page.press("app-lane-folder [data-key]");
      await page.until(visible, "app-thread-message app-mail-body");
      await page.view("Gelöschte Mail");
      await page.click("Settings");
      await page.view("Konten");
      await page.click("Rules");
      await page.view("Keine Regeln");
      await page.click("Accounts", "Microsoft account");
      await page.until(visible, "app-account-list li + li");
      await page.view("Beide Konten");
    },
  },
  "google-dazu": {
    layout: "lane",
    variant: "google",
    steps: addGoogle,
  },
  "google-dazu-klassisch": {
    layout: "classic",
    variant: "google",
    steps: addGoogle,
  },
  "nur-google": {
    layout: "classic",
    variant: "nur-google",
    async steps(page) {
      await page.view("Anmeldeseite");
      await page.press("app-welcome .google-button");
      await page.until(visible, "app-message-list [data-key]");
      await page.until(visible, "app-message-list .older");
      await page.until(visible, "app-message-list [data-key] .label + .label + .more");
      await page.view("Liste mit Labels");
      // Im Archiv war noch niemand; die Mail kommt erst mit der Antwort von Gmail.
      await page.type("app-mail-shell .search input", "lease");
      await sleep(200);
      await page.view("Suche läuft");
      await page.until(visible, "app-message-list [data-key]");
      await page.view("Treffer bei Gmail");
      await page.key("Escape", "Escape", 27);
      await page.press("app-message-list [data-key]");
      await page.until(visible, "app-thread-message app-mail-body");
      await page.until(visible, "app-message-attachments button");
      await page.until(visible, "app-thread-message .label + .label + .label");
      await page.view("Mail mit Anhang und Labels");
      await page.click("More");
      await page.press("app-mail-toolbar [role=menuitem]:nth-of-type(4)");
      await labelByKeyboard(page, false);
      await page.click("More");
      await page.press("app-mail-toolbar [role=menuitem]:nth-of-type(3)");
      await page.until(visible, "app-mail-toolbar [role=menuitem][title='Club/Choir']");
      await page.view("Labels als Ziel");
      await page.press("app-mail-toolbar [role=menuitem][title='Travel']");
      await page.until(visible, "app-undo-toast button");
      await page.view("In ein Label verschoben");
      await page.click("Undo");
      await page.press("app-message-list [data-key]");
      await page.press("app-thread-message .label[title='Club/Choir'] .open");
      await page.until(visible, "app-label-list [aria-current][title='Club/Choir']");
      await page.view("Verschachteltes Label");
      await page.press("app-label-list [title='Travel']");
      await page.until(visible, "app-message-list dl-empty-state");
      await page.view("Label lädt");
      await page.until(visible, "app-message-list [data-key]");
      await page.until(visible, "app-message-list .older");
      await page.view("Label in der Ordnerleiste");
      await page.until(hidden, "app-message-list .older");
      await manageLabels(page);
      await page.click("Drafts");
      await page.until(visible, "app-message-list [data-key]");
      await page.view("Entwürfe");
      await page.click("Deleted Items");
      await page.until(visible, "app-message-list [data-key]");
      await page.press("app-message-list [data-key]");
      await page.until(visible, "app-thread-message app-mail-body");
      await page.view("Papierkorb");
      await page.click("More");
      await page.view("Befehle im Papierkorb");
      await page.press("app-mail-toolbar [role=menuitem]:nth-of-type(3)");
      await page.view("Ziele zum Verschieben");
    },
  },
  "google-senden": {
    layout: "lane",
    variant: "google",
    async steps(page) {
      await sendFromGoogle(page, "Just send");
      await page.click("Back");
      await outboxOfGoogle(page);
      await page.click("Folders");
      await continueDraft(page);
    },
  },
  "google-senden-klassisch": {
    layout: "classic",
    variant: "nur-google",
    async steps(page) {
      await sendFromGoogle(page, "Send");
      await outboxOfGoogle(page);
      await continueDraft(page);
    },
  },
  "google-gesperrt": {
    layout: "lane",
    variant: "google-gesperrt",
    async steps(page) {
      await page.press("app-welcome .google-button");
      await page.until(visible, "app-session-notice [role=alert]");
      await page.view("Gesperrt durch die Organisation");
    },
  },
  freigabe: {
    layout: "lane",
    variant: "freigabe",
    async steps(page) {
      await page.press("app-welcome .ms-button");
      await page.view("Wartet auf den Browser");
      await sleep(1800);
      await page.view("Freigabe durch die IT");

      // Hinweis und Eingaben überstehen den Wechsel der Sprache; der Hinweis steht danach in der neuen da.
      const notice = "app-session-notice app-admin-consent-help";
      await page.click("Sign in with your own app registration");
      await page.type("#own-client-id", "0b6f2c1e");
      await page.choose("#welcome-language", "de");
      await page.until(speaks, "de", "#welcome-language");
      await page.until(visible, notice);
      await page.choose("#welcome-language", "en");
      await page.until(speaks, "en", "#welcome-language");
      await page.until(visible, notice);
      await page.until(hasValue, "#own-client-id", "0b6f2c1e");
      await page.view("Freigabe nach dem Wechsel");
    },
  },
};

async function runOne(browser, name, origin) {
  const { layout, lang = "en", introSeen = true, variant, steps } = RUNS[name];
  const general = { layout, introSeen, theme: "light", startArea: "mail" };
  const page = await browser.page(name, { general });
  const query = new URLSearchParams({ lang, ...(variant && { demo: variant }) });
  try {
    await page.open(`${origin}/?${query}`);
    await steps(page);
  } catch (error) {
    page.found.push(`${name}: abgebrochen, ${error.message.split("\n")[0]}`);
    await page.view("Abbruch").catch(() => {});
  }
  console.log(`${page.found.length ? "✗" : "✓"} ${name}: ${page.views} Ansichten`);
  return page;
}

/** Liefert die Demo aus; alles, was keine Datei ist, ist die Startseite. */
async function serve() {
  const server = createServer((request, response) => {
    const { pathname } = new URL(request.url, "http://localhost");
    let file = join(demo, decodeURIComponent(pathname));
    if (!file.startsWith(demo + sep) || !extname(file) || !existsSync(file)) {
      file = join(demo, "index.html");
    }
    response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" });
    response.end(readFileSync(file));
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  return server;
}

async function main() {
  if (!existsSync(join(demo, "index.html"))) {
    throw new Error(`${demo} fehlt. Zuerst die Demo bauen.`);
  }
  if (shots) mkdirSync(shots, { recursive: true });
  const profile = mkdtempSync(join(tmpdir(), "daylane-demo-"));
  const server = await serve();
  const origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await Browser.start(profile);
  const pages = [];
  try {
    const names = Object.keys(RUNS);
    const worker = async () => {
      for (let name = names.shift(); name; name = names.shift()) {
        pages.push(await runOne(browser, name, origin));
      }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, worker));
  } finally {
    browser.stop();
    server.close();
    server.closeAllConnections();
    rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
  const found = pages.flatMap((page) => page.found);
  if (found.length) {
    throw new Error(`${found.length} Fundstellen auf Englisch bei 900 × 600:\n  ${found.join("\n  ")}`);
  }
  console.log(`Englisch geprüft: ${pages.reduce((n, page) => n + page.views, 0)} Ansichten ohne Fundstelle.`);
}

try {
  await main();
} catch (error) {
  console.error(`${process.env.GITHUB_ACTIONS ? "::error::" : ""}${error.message}`);
  process.exitCode = 1;
}

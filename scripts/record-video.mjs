/**
 * Nimmt das Demo-Video auf, etwa eine Minute mit Untertiteln: Mail einplanen, Woche
 * mit Einladung, Regel aus einem Vorschlag und alle Konten.
 *
 *   npm run start:demo                                  (in einem zweiten Terminal)
 *   npm run record:video -- [--en] [Ordner] [Adresse der Demo]
 *
 * Ohne Angaben: dist/video und http://localhost:1420. Es entstehen
 * `daylane-de.mp4` und `daylane-de.jpg` als Vorschaubild, mit `--en`
 * dieselben auf Englisch. Braucht ffmpeg und Playwright wie `record-demo.mjs`.
 *
 * Die Aufnahme läuft Bild für Bild: Uhr und Animationen rücken je Bild um 1/30
 * Sekunde vor, egal wie lange der Rechner dafür braucht. Jeder Lauf zeigt deshalb
 * dasselbe. Was zu sehen ist, steht in `play`, die Texte dazu in `TEXTS`.
 */
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { NOW, drawPointer, loadPlaywright, path, pointOnLane } from "./demo-capture.mjs";

const TEXTS = {
  de: {
    locale: "de-DE",
    contract: "Freigabe für den Nordlicht-Vertrag",
    claim: "Mails und Termine in einer gemeinsamen Spur.",
    platform: "Microsoft 365 für Linux",
    promises: "Offline lesbar, lokal verschlüsselt, keine Telemetrie.",
    free: "Freie Software für Linux",
    captions: {
      day: "Oben läuft dein Tag, darunter steht, was angekommen ist.",
      drag: "Zieh eine Mail in eine freie Lücke, und sie hat ihren Platz im Tag.",
      slots: "Oder öffne sie und nimm eine freie Zeit, die Daylane vorschlägt.",
      week: "Die ganze Woche in sieben Spuren, samt den eingeplanten Mails.",
      invitation: "Einladungen beantwortest du direkt neben der Woche.",
      habit: "Verschiebst du Mails immer gleich, schlägt Daylane eine Regel vor.",
      rule: "Kurz prüfen und speichern, ab jetzt sortiert Daylane sie ein.",
      accounts: "Alle Konten in einer Spur, auch geteilte Postfächer.",
    },
  },
  en: {
    locale: "en-GB",
    contract: "Approval for the Northlight contract",
    claim: "Your messages and events in one shared lane.",
    platform: "Microsoft 365 for Linux",
    promises: "Readable offline, encrypted locally, no telemetry.",
    free: "Free software for Linux",
    captions: {
      day: "Your day runs along the top, with what has arrived below it.",
      drag: "Drag a message into a free slot, and it has its place in the day.",
      slots: "Or open it and pick one of the free slots Daylane suggests.",
      week: "The whole week in seven lanes, including your scheduled messages.",
      invitation: "Answer invitations right next to your week.",
      habit: "Keep moving messages the same way, and Daylane suggests a rule.",
      rule: "Check it and save. From now on, Daylane files them for you.",
      accounts: "All accounts in one lane, shared mailboxes included.",
    },
  },
};
const WEBSITE = "bitshiftdev.de/daylane";

const args = process.argv.slice(2).filter((arg) => arg !== "--en");
const language = process.argv.includes("--en") ? "en" : "de";
const texts = TEXTS[language];
const folder = resolve(args[0] ?? fileURLToPath(new URL("../dist/video", import.meta.url)));
const origin = new URL(args[1] ?? "http://localhost:1420").origin;
const output = join(folder, `daylane-${language}`);

/** 1920 × 1080 mit Faktor 1,5; die Demo bekommt davon 1280 × 640. */
const SIZE = { width: 1280, height: 720 };
/** Darunter steht der Untertitel, siehe `demo-stage.html`. */
const STAGE_HEIGHT = 640;
const SCALE = 1.5;
const FPS = 30;
/** Länger sollte in der Demo nichts auf sich warten lassen. */
const WAIT_SECONDS = 5;

/** Der Ablauf. Zeiten in Sekunden; `click` und `drag` bewegen die Maus vorher dorthin. */
async function play(film) {
  const { app } = film;
  const row = (key) => app.locator("app-arrived-group .open").filter({ hasText: key });
  const area = (index) => app.locator("app-lane-header .areas button").nth(index);

  await film.card([texts.claim], [texts.platform], "winkt");
  await film.hold(2.6);

  await film.say("day");
  await film.hideCard();
  await film.hold(3);

  await film.say("drag");
  await film.hold(0.6);
  await film.drag(row(texts.contract), pointOnLane(await film.box(app.locator(".track")), "10:30"));
  await film.hold(1.4);
  film.poster();
  await film.hold(1);

  await film.say("slots");
  await film.click(app.locator("app-arrived-group .open").first());
  await film.shows(app.locator("app-plan-panel .slot").first());
  await film.hold(1.8);
  // Die zweite Zeit, 12 Uhr: Die erste läge gleich neben der gezogenen Mail.
  await film.click(app.locator("app-plan-panel .slot").nth(1));
  await film.hold(2.2);

  await film.say("week");
  await film.click(area(1));
  await film.hold(3);

  await film.say("invitation");
  const detail = app.locator("app-event-detail");
  await film.click(app.locator('app-lane-calendar [data-event-id="projektplan"]'));
  await film.shows(detail);
  await film.hold(1.2);
  await film.click(detail.locator(".respond button").first());
  await film.hold(0.6);
  await film.click(detail.locator("form.step button.primary"));
  await film.hold(2);

  await film.say("habit");
  await film.click(area(0));
  await film.hold(0.5);
  await film.click(app.locator("app-arrived-group").nth(1).locator("input").first());
  await film.hold(0.5);
  await film.click(app.locator("select").first());
  await film.click(app.locator('app-select-menu [role="option"]').nth(3));
  await film.shows(app.locator("app-rule-suggestion-note .primary"));
  await film.hold(2.4);

  await film.say("rule");
  await film.click(app.locator("app-rule-suggestion-note .primary"));
  const save = app.locator("app-rule-editor button[type=submit]");
  await film.hold(1.6);
  await film.scrollTo(save);
  await film.click(save);
  await film.hold(1.4);
  await film.click(app.locator("app-rule-dialog .saved .primary"));
  await film.hold(0.4);

  await film.say("accounts");
  await film.click(app.locator("app-account-switcher .trigger"));
  await film.hold(1.6);
  await film.click(app.locator("app-account-switcher .together"));
  await film.hold(3.2);

  await film.say(null);
  await film.card([texts.promises], [texts.free, WEBSITE], "freude");
  await film.hold(4);
}

/** Bühne und Demo kommen von derselben Adresse, damit die Bühne in die Demo sehen kann. */
async function openStage() {
  const context = await browser.newContext({
    viewport: SIZE,
    deviceScaleFactor: SCALE,
    locale: texts.locale,
    timezoneId: "Europe/Berlin",
    colorScheme: "light",
  });
  await context.addInitScript(installClock, Date.parse(NOW));
  await context.addInitScript(() => {
    const general = { layout: "lane", theme: "light", introSeen: true, startArea: "mail" };
    localStorage.setItem("daylane.demo.settings", JSON.stringify({ general }));
  });
  const page = await context.newPage();
  const serve = (name, file, contentType) =>
    page.route(`${origin}/${name}`, (route) =>
      route.fulfill({ contentType, body: readFileSync(new URL(file, import.meta.url), "utf8") }),
    );
  await serve("stage", "demo-stage.html", "text/html");
  await serve("stage-fonts.css", "../src/fonts.css", "text/css");
  await serve("stage-icon.svg", "../src-tauri/icons/icon.svg", "image/svg+xml");

  await page.goto(`${origin}/stage`);
  await page.evaluate(drawPointer);
  await page.evaluate(prepareStage, { captions: texts.captions, demo: `/?lang=${language}` });
  await page.frameLocator("iframe").getByText(texts.contract).first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  // Ab jetzt vergeht Zeit nur noch Bild für Bild.
  await page.evaluate(() => window.freeze());
  return page;
}

/**
 * Läuft in Bühne und Demo vor allem anderen: eine Uhr, die mit `freeze` stehen
 * bleibt und danach nur noch mit `runClock` weitergeht. Playwrights eigene Uhr
 * hängt sich auf, sobald die Demo eine Mail in ihrem abgeschotteten Rahmen öffnet.
 */
function installClock(start) {
  const RealDate = Date;
  let time = start;
  let next = 1;
  const timers = new Map();
  let frames = new Map();

  window.Date = class extends RealDate {
    constructor(...args) {
      super(...(args.length ? args : [time]));
    }
    static now() {
      return time;
    }
  };
  performance.now = () => time - start;

  const add = (run, delay, args, every) => {
    timers.set(next, { at: time + Math.max(1, delay || 0), every, run: () => run(...args) });
    return next++;
  };
  const pump = setInterval(() => window.runClock(10), 10);
  const stopPump = clearInterval.bind(window, pump);
  window.setTimeout = (run, delay, ...args) => add(run, delay, args, null);
  window.setInterval = (run, delay, ...args) => add(run, delay, args, Math.max(1, delay || 0));
  window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);
  window.requestAnimationFrame = (run) => {
    frames.set(next, run);
    return next++;
  };
  window.cancelAnimationFrame = (id) => void frames.delete(id);

  window.runClock = (ms) => {
    const end = time + ms;
    for (;;) {
      const due = [...timers].filter(([, t]) => t.at <= end).sort(([, a], [, b]) => a.at - b.at)[0];
      if (!due) break;
      const [id, timer] = due;
      time = Math.max(time, timer.at);
      if (timer.every) timer.at += timer.every;
      else timers.delete(id);
      timer.run();
    }
    time = end;
    const current = frames;
    frames = new Map();
    for (const run of current.values()) run(time - start);
  };
  window.freeze = () => {
    stopPump();
    for (const frame of document.querySelectorAll("iframe")) frame.contentWindow.freeze?.();
  };
}

/** Läuft in der Bühne: lädt die Demo und stellt die Funktionen für `Film` bereit. */
async function prepareStage({ captions, demo }) {
  const frame = document.querySelector("iframe");
  await new Promise((loaded) => {
    frame.addEventListener("load", loaded, { once: true });
    frame.src = demo;
  });
  const app = frame.contentDocument;

  for (const [name, text] of Object.entries(captions)) {
    const line = document.createElement("p");
    line.dataset.name = name;
    line.textContent = text;
    document.querySelector("#captions").append(line);
  }
  const sky = getComputedStyle(app.documentElement);
  for (let hour = 7; hour < 19; hour++) {
    const field = document.createElement("span");
    field.textContent = hour;
    field.style.background = sky.getPropertyValue(`--sky-${hour}`);
    document.querySelector("#card .lane").append(field);
  }

  let changed = true;
  new MutationObserver(() => (changed = true)).observe(app, {
    subtree: true,
    childList: true,
    attributes: true,
    characterData: true,
  });
  const elapsed = new WeakMap();

  /** Rückt Uhr und Animationen um `ms` vor; sagt, ob sich seit dem letzten Bild etwas geändert hat. */
  window.advance = (ms) => {
    window.runClock(ms);
    frame.contentWindow.runClock(ms);
    let moved = changed;
    changed = false;
    for (const animation of [...document.getAnimations(), ...app.getAnimations()]) {
      moved = true;
      const time = elapsed.has(animation) ? elapsed.get(animation) + ms : 0;
      elapsed.set(animation, time);
      if (time >= animation.effect.getComputedTiming().endTime) {
        animation.finish();
      } else {
        animation.pause();
        animation.currentTime = time;
      }
    }
    return moved;
  };
  window.showCaption = (name) => {
    for (const line of document.querySelectorAll("#captions p")) {
      line.classList.toggle("shown", line.dataset.name === name);
    }
  };
  window.showCard = async (lines, small, pose) => {
    const text = document.querySelector("#card .text");
    text.innerHTML = '<div class="brand"><img src="/stage-icon.svg" alt="">Daylane</div>';
    for (const [content, name] of [...lines.map((l) => [l, ""]), ...small.map((l) => [l, "small"])]) {
      const line = document.createElement("p");
      line.className = name;
      line.textContent = content;
      text.append(line);
    }
    await text.querySelector("img").decode();
    // Als Teil der Seite statt als Bild, damit `advance` auch Dayli bewegt.
    const dayli = await fetch(`/assets/mascot/dayli-gross-${pose}-animiert.svg`);
    document.querySelector("#card .mascot").innerHTML = await dayli.text();
    document.querySelector("#card").classList.remove("gone");
  };
  window.hideCard = () => document.querySelector("#card").classList.add("gone");
  /** Unsichtbar soll Dayli stillstehen, sonst gilt jedes Bild als neu. */
  window.clearCard = () => document.querySelector("#card .mascot").replaceChildren();
  window.showClick = (x, y) => {
    const ring = document.createElement("div");
    ring.className = "click";
    ring.style.cssText = `left:${x}px;top:${y}px`;
    ring.addEventListener("animationend", () => ring.remove());
    document.body.append(ring);
  };
}

function encoder() {
  const color = "scale=in_color_matrix=bt601:in_range=full:out_color_matrix=bt709:out_range=tv,format=yuv420p";
  return spawn(
    "ffmpeg",
    ["-v", "error", "-y", "-f", "image2pipe", "-c:v", "mjpeg", "-framerate", String(FPS), "-i", "-",
      "-vf", color, "-c:v", "libx264", "-preset", "slow", "-crf", "20", "-colorspace", "bt709",
      "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", `${output}.mp4`],
    { stdio: ["pipe", "inherit", "inherit"] },
  );
}

/** Maus, Untertitel und Einzelbilder. */
class Film {
  count = 0;
  at = { x: 1010, y: 560 };
  carried = null;
  image = null;

  constructor(page, sink) {
    this.page = page;
    this.sink = sink;
    this.app = page.frameLocator("iframe");
  }

  /** Ein Bild weiter; aufgenommen wird nur, wenn sich etwas geändert hat. */
  async frame(changed = false) {
    const moved = await this.page.evaluate(
      ([ms, x, y, carried]) => {
        window.showPointer(x, y, carried);
        return window.advance(ms);
      },
      [1000 / FPS, this.at.x, this.at.y, this.carried],
    );
    if (moved || changed || !this.image) {
      this.image = await this.page.screenshot({ type: "jpeg", quality: 95 });
    }
    this.count++;
    if (!this.sink.write(this.image)) await once(this.sink, "drain");
  }

  async hold(seconds) {
    for (let i = 0; i < Math.round(seconds * FPS); i++) await this.frame(i === 0);
  }

  /** Nimmt weiter auf, bis `target` zu sehen ist. */
  async shows(target) {
    for (let i = 0; i < WAIT_SECONDS * FPS; i++) {
      if (await target.isVisible()) return;
      await this.frame();
    }
    throw new Error(`Nicht zu sehen: ${target}`);
  }

  async box(target) {
    await this.shows(target.first());
    return target.first().boundingBox();
  }

  async glide(to) {
    const distance = Math.hypot(to.x - this.at.x, to.y - this.at.y);
    const seconds = 0.45 + distance / 1600;
    for (const point of path(this.at, to, Math.round(seconds * FPS))) {
      this.at = point;
      await this.page.mouse.move(point.x, point.y);
      await this.frame(true);
    }
  }

  async click(target) {
    const { x, y, width, height } = await this.box(target);
    await this.glide({ x: x + Math.min(width / 2, 120), y: y + height / 2 });
    await this.hold(0.2);
    await this.page.evaluate(([px, py]) => window.showClick(px, py), [this.at.x, this.at.y]);
    await this.page.mouse.down();
    await this.page.mouse.up();
    // Der Text einer Mail lädt in einem eigenen Rahmen, außerhalb der gestellten Uhr.
    await this.page.waitForTimeout(150);
    await this.hold(0.3);
  }

  async drag(target, to) {
    const { x, y, height } = await this.box(target);
    await this.glide({ x: x + 70, y: y + height / 2 });
    await this.hold(0.3);
    await this.page.mouse.down();
    this.carried = texts.contract;
    const start = this.at;
    for (const point of path(start, to, Math.round(1.8 * FPS))) {
      this.at = point;
      await this.page.mouse.move(point.x, point.y);
      await this.frame(true);
    }
    await this.hold(0.6);
    await this.page.mouse.up();
    this.carried = null;
  }

  /** Dreht am Mausrad, bis `target` ganz im Fenster der Demo steht. */
  async scrollTo(target) {
    for (let i = 0; i < WAIT_SECONDS * FPS; i++) {
      const { y, height } = await target.boundingBox();
      if (y + height < STAGE_HEIGHT) return;
      await this.page.mouse.wheel(0, 400 / FPS);
      await this.frame(true);
    }
    throw new Error(`Nicht zu erreichen: ${target}`);
  }

  say(name) {
    return this.page.evaluate((n) => window.showCaption(n), name);
  }

  card(lines, small, pose) {
    return this.page.evaluate((all) => window.showCard(...all), [lines, small, pose]);
  }

  async hideCard() {
    await this.page.evaluate(() => window.hideCard());
    await this.hold(0.6);
    await this.page.evaluate(() => window.clearCard());
  }

  /** Das zuletzt aufgenommene Bild wird zum Vorschaubild. */
  poster() {
    writeFileSync(`${output}.jpg`, this.image);
  }
}

const browser = await loadPlaywright().chromium.launch({ executablePath: process.env.CHROME });
try {
  mkdirSync(folder, { recursive: true });
  const page = await openStage();
  const video = encoder();
  const film = new Film(page, video.stdin);
  try {
    await play(film);
  } finally {
    // Auch nach einem Fehler: Das angefangene Video zeigt, wo es hakt.
    video.stdin.end();
  }
  const [code] = await once(video, "close");
  if (code !== 0) throw new Error(`ffmpeg endet mit ${code}`);
  console.log(`Geschrieben: ${output}.mp4 (${(film.count / FPS).toFixed(1)} s) und ${output}.jpg`);
} finally {
  await browser.close();
}

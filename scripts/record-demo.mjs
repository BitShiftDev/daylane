/**
 * Nimmt das GIF für README und Website im Demo-Modus auf: Eine Mail wird aus
 * „Angekommen“ in eine freie Lücke auf der Zeitspur gezogen.
 *
 *   npm run start:demo                                  (in einem zweiten Terminal)
 *   npm run record:demo -- [--en] [Ausgabe] [Adresse der Demo]
 *
 * Ohne Angaben: docs/screenshots/einplanen.gif und http://localhost:1420. Mit
 * `--en` auf Englisch, dann nach docs/screenshots/en/einplanen.gif.
 * Braucht ffmpeg und Playwright mit Chromium; Playwright ist keine Abhängigkeit
 * des Projekts, siehe docs/entwicklung.md. Einen vorhandenen Browser nennt die
 * Umgebungsvariable CHROME.
 *
 * Uhrzeit und Datum stehen fest, jeder Lauf zeigt also dieselben Mails und
 * Termine. Mauszeiger und gezogener Betreff fehlen in den Einzelbildern des
 * Browsers; das Skript zeichnet beide an der echten Position nach. Das Ziehen
 * selbst läuft über die normalen Ereignisse der App.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { NOW, drawPointer, loadPlaywright, path, pointOnLane } from "./demo-capture.mjs";

const root = fileURLToPath(new URL("..", import.meta.url));
/** Was auf dem Bildschirm steht und wonach das Skript sucht. */
const TEXTS = {
  de: { folder: "docs/screenshots", locale: "de-DE", understood: "Verstanden", subject: "Freigabe für den Nordlicht-Vertrag" },
  en: { folder: "docs/screenshots/en", locale: "en-GB", understood: "Got it", subject: "Approval for the Northlight contract" },
};

const args = process.argv.slice(2).filter((arg) => arg !== "--en");
const language = process.argv.includes("--en") ? "en" : "de";
const texts = TEXTS[language];
const output = resolve(args[0] ?? join(root, texts.folder, "einplanen.gif"));
const address = new URL(args[1] ?? "http://localhost:1420");
address.searchParams.set("lang", language);

const SUBJECT = texts.subject;
/** Hierhin fällt die Mail, zwischen „Stand-up“ und „Kundentermin“. */
const TARGET = "10:30";

const SIZE = { width: 1200, height: 640 };
const FPS = 20;

const { chromium } = loadPlaywright();
const frames = mkdtempSync(join(tmpdir(), "daylane-demo-"));
const browser = await chromium.launch({ executablePath: process.env.CHROME });
try {
  const page = await openDemo();
  await record(page);
  writeGif();
  console.log(`Geschrieben: ${output}`);
} finally {
  await browser.close();
  rmSync(frames, { recursive: true, force: true });
}

async function openDemo() {
  const context = await browser.newContext({
    viewport: SIZE,
    locale: texts.locale,
    timezoneId: "Europe/Berlin",
    colorScheme: "light",
  });
  const page = await context.newPage();
  await page.clock.setFixedTime(new Date(NOW));
  await page.goto(address.href);
  await page.getByRole("button", { name: texts.understood }).click();
  await page.getByText(SUBJECT).first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(drawPointer);
  return page;
}

async function record(page) {
  let count = 0;
  let at = { x: 1010, y: 540 };
  let carried = null;

  /** Hält das aktuelle Bild `seconds` lang. */
  const hold = async (seconds) => {
    await page.evaluate(([x, y, text]) => window.showPointer(x, y, text), [at.x, at.y, carried]);
    const image = await page.screenshot();
    for (let i = 0; i < Math.max(1, Math.round(seconds * FPS)); i++) {
      writeFileSync(join(frames, `${String(count++).padStart(4, "0")}.png`), image);
    }
  };
  /** Bewegt die Maus in `seconds` nach `to`, mit sanftem Anfang und Ende. */
  const glide = async (to, seconds) => {
    for (const point of path(at, to, Math.round(seconds * FPS))) {
      at = point;
      await page.mouse.move(at.x, at.y);
      await hold(0);
    }
  };

  const row = await page.getByText(SUBJECT).first().boundingBox();
  const lane = await page.locator(".track").first().boundingBox();
  const target = pointOnLane(lane, TARGET);

  await page.mouse.move(at.x, at.y);
  await hold(1.2);
  await glide({ x: row.x + 70, y: row.y + row.height / 2 }, 0.8);
  await hold(0.3);
  await page.mouse.down();
  carried = SUBJECT;
  await glide(target, 1.6);
  await hold(0.7);
  await page.mouse.up();
  carried = null;
  await page.getByText(SUBJECT).first().waitFor();
  await page.waitForTimeout(500);
  await hold(0.8);
  await glide({ x: 1010, y: 540 }, 0.8);
  await hold(2.2);
}

function writeGif() {
  mkdirSync(dirname(output), { recursive: true });
  const palette = "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle";
  const input = ["-framerate", String(FPS), "-i", join(frames, "%04d.png")];
  execFileSync("ffmpeg", ["-v", "error", "-y", ...input, "-vf", palette, "-loop", "0", output], {
    stdio: "inherit",
  });
}

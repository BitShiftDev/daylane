/** Was `record-demo.mjs` und `record-video.mjs` beim Aufnehmen der Demo gemeinsam haben. */
import { createRequire } from "node:module";

/** Beginn jeder Aufnahme: Dienstag, 22. Dezember 2026, 10:20 Uhr. */
export const NOW = "2026-12-22T10:20:00+01:00";

export function loadPlaywright() {
  try {
    return createRequire(import.meta.url)("playwright");
  } catch {
    console.error("Playwright fehlt: npm install --no-save playwright && npx playwright install chromium");
    process.exit(1);
  }
}

/**
 * Läuft in der Seite: Mauszeiger und gezogener Betreff als Ebene über allem, denn
 * beides fehlt in den Einzelbildern des Browsers.
 */
export function drawPointer() {
  const layer = document.createElement("div");
  layer.id = "pointer";
  layer.style.cssText = "position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none";
  layer.innerHTML = `
    <span hidden style="position:absolute;left:14px;top:16px;padding:6px 12px;border-radius:10px;
      background:var(--bg);color:var(--text);box-shadow:0 4px 16px var(--shadow);
      font-weight:700;white-space:nowrap"></span>
    <svg width="22" height="28" viewBox="0 0 22 28" style="position:absolute;left:-2px;top:-2px">
      <path d="M2 2v20l5-5 4 9 4-2-4-8h7z" fill="#000" stroke="#fff" stroke-width="1.6"
        stroke-linejoin="round"/>
    </svg>`;
  document.body.append(layer);
  window.showPointer = (x, y, carried) => {
    layer.style.transform = `translate(${x}px, ${y}px)`;
    const label = layer.querySelector("span");
    label.hidden = !carried;
    label.textContent = carried ?? "";
  };
}

/** Punkt auf der Tagesspur `lane` (Rechteck auf dem Bildschirm) zur Uhrzeit `time`, etwa „10:30“. */
export function pointOnLane(lane, time) {
  // Uhrzeit am linken Rand der Spur und Zahl der Stunden darauf.
  const from = 7;
  const hours = 12;
  const [hour, minute] = time.split(":").map(Number);
  const share = (hour + minute / 60 - from) / hours;
  // Ein paar Pixel hinter dem Strich, damit genau diese Viertelstunde gemeint ist.
  return { x: lane.x + lane.width * share + 6, y: lane.y + lane.height * 0.55 };
}

/** Punkte einer Bewegung in `steps` Schritten, mit sanftem Anfang und Ende. */
export function* path(from, to, steps) {
  for (let i = 1; i <= steps; i++) {
    const share = (1 - Math.cos((Math.PI * i) / steps)) / 2;
    yield { x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share };
  }
}

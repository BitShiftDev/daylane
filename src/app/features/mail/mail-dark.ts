import { type Rgb, parseHex, toHex } from "../../shared/contrast";
import {
  type DarkTheme,
  MAIL_GROUND,
  darkLine,
  darkSurface,
  darkText,
  over,
  parsePaint,
  sameColor,
} from "./mail-dark-colors";
import type { MailColors } from "./mail-html";

/**
 * Färbt eine geladene, bereits bereinigte Mail für das dunkle Design um.
 *
 * Ausgangspunkt ist ihre helle Fassung. Gelesen werden die berechneten Farben,
 * deshalb zählen Stylesheet, `style`, `bgcolor` und `<font color>` gleich. Die
 * neuen stehen als `style` mit `!important` am Element, gegen die der Mail
 * kommt dann nichts mehr an. Betroffen ist nur die Anzeige: Antworten,
 * Weiterleiten und Drucken gehen vom Mailtext aus, nicht von diesem Dokument.
 */

/** Worauf ein Element steht. */
interface Ground {
  /** In der hellen Fassung und nach dem Umfärben; `null` über einem Bild, dort bleibt alles. */
  colors: { before: Rgb; after: Rgb } | null;
  /** Das Element kann über etwas anderem liegen als seinem Vorfahren, etwa über einem Bild. */
  floating: boolean;
}

/** Neuer Wert einer Eigenschaft. */
type Change = [property: string, value: string];

const SIDES = ["top", "right", "bottom", "left"];

/** Elemente ohne eigene Darstellung. */
const INVISIBLE = new Set(["STYLE", "TEMPLATE", "TITLE", "BR"]);

/** Bilder, die die Richtlinie des Dokuments zulässt; alle anderen sind nicht zu sehen. */
const VISIBLE_IMAGE = /(?:^|[\s,])(?:url\(["']?(?:data|https):|[\w-]*(?:gradient|image-set|cross-fade|image)\()/i;

/** Ein Verlauf und sonst nichts. */
const GRADIENT = /^[\w-]*gradient\([^]*\)$/;

/** Linien mit Licht und Schatten, etwa von `<hr>` und `<table border>`; der Browser zeichnet eine Seite davon fast weiß. */
const RELIEF = /^(?:inset|outset|groove|ridge)$/;

const COLOR = /(?:rgba?|color)\([^)]*\)/g;

/**
 * Färbt die Mail um, und noch einmal, wenn in ihrem Stylesheet andere Regeln
 * gelten, etwa weil das Fenster schmaler ist.
 */
export function darkenMail(doc: Document, colors: MailColors): void {
  const view = doc.defaultView;
  const [bg, text, accent] = [colors.bg, colors.text, colors.accent].map(parseHex);
  if (!view || !bg || !text || !accent) {
    return;
  }
  const theme: DarkTheme = { bg, text, accent };
  let restore = recolor(doc, view, theme);
  for (const query of mediaQueries(doc)) {
    view.matchMedia(query).addEventListener("change", () => {
      restore();
      restore = recolor(doc, view, theme);
    });
  }
}

/** Alle Bedingungen aus `@media` und `<style media>`, jede einmal. */
function mediaQueries(doc: Document): Set<string> {
  const queries = new Set<string>();
  const collect = (rules: { media?: MediaList; cssRules?: CSSRuleList }) => {
    if (rules.media?.mediaText) {
      queries.add(rules.media.mediaText);
    }
    for (const rule of rules.cssRules ?? []) {
      collect(rule as CSSMediaRule);
    }
  };
  for (const sheet of doc.styleSheets) {
    collect(sheet);
  }
  return queries;
}

/** Setzt die neuen Farben. Der Rückgabewert stellt das Original wieder her. */
function recolor(doc: Document, view: Window, theme: DarkTheme): () => void {
  // Erst alles lesen, dann alles schreiben: Sonst berechnet der Browser die Stile jedes Mal neu.
  const changes = readChanges(doc, view, theme);
  const originals = changes.map(([element]) => element.getAttribute("style"));
  for (const [element, properties] of changes) {
    for (const [property, value] of properties) {
      element.style.setProperty(property, value, "important");
    }
  }
  return () =>
    changes.forEach(([element], i) => {
      const style = originals[i];
      if (style === null) {
        element.removeAttribute("style");
      } else {
        element.setAttribute("style", style);
      }
    });
}

function readChanges(doc: Document, view: Window, theme: DarkTheme): [HTMLElement, Change[]][] {
  const root = doc.documentElement;
  const page: Ground = { colors: { before: MAIL_GROUND, after: theme.bg }, floating: false };
  const grounds = new Map<Element | null, Ground>();
  const changes: [HTMLElement, Change[]][] = [];
  for (const element of [root, ...doc.querySelectorAll<HTMLElement>("body, body *")]) {
    if (INVISIBLE.has(element.tagName)) {
      continue;
    }
    const outer = grounds.get(element.parentElement) ?? page;
    const style = view.getComputedStyle(element);
    const { ground, change } = readSurface(style, outer, theme);
    grounds.set(element, ground);

    const own = [...change, ...readLines(style, outer, ground, theme), ...readText(style, ground, theme)];
    if (own.length > 0 && style.transitionDuration !== "0s") {
      // Ein Übergang aus der Mail zeigte sonst kurz die alten Farben.
      own.push(["transition", "none"]);
    }
    if (element === root) {
      // Für die Bildlaufleiste. Farben des Systems in der Mail bleiben hell, denn so sind sie gelesen.
      own.push(["color-scheme", "dark"]);
    } else if (element === doc.body) {
      own.push(["color-scheme", "light"]);
    }
    if (own.length > 0) {
      changes.push([element, own]);
    }
  }
  return changes;
}

/** Hintergrund eines Elements und der Grund, der daraus für seinen Inhalt folgt. */
function readSurface(
  style: CSSStyleDeclaration,
  outer: Ground,
  theme: DarkTheme,
): { ground: Ground; change: Change[] } {
  const floating = outer.floating || style.position !== "static";
  if (style.backgroundClip === "text") {
    // Der Hintergrund färbt hier nur die Buchstaben.
    return { ground: { colors: outer.colors, floating }, change: [] };
  }
  const image = style.backgroundImage;
  const flat = flatGradient(style, image);
  const paint = flat ?? (parsePaint(style.backgroundColor) || { rgb: MAIL_GROUND, alpha: 1 });
  const below = outer.colors;

  if (!flat && VISIBLE_IMAGE.test(image)) {
    // Das Bild kann durchsichtig sein oder nicht laden; darunter liegt dann weiter die helle Farbe.
    const light = below && paint.alpha < 1 ? over(paint, below.before) : null;
    return {
      ground: { colors: null, floating },
      change: light ? [["background-color", hex(light)]] : [],
    };
  }
  if (paint.alpha === 0 || (!below && paint.alpha < 1)) {
    return { ground: { colors: below, floating }, change: [] };
  }

  const before = below ? over(paint, below.before) : paint.rgb;
  const after = darkSurface(before, theme);
  const shown = below ? over(paint, below.after) : paint.rgb;
  const change: Change[] = [];
  if (!sameColor(after, shown)) {
    change.push(["background-color", hex(after)]);
    if (flat) {
      change.push(["background-image", "none"]);
    }
  }
  return { ground: { colors: { before, after }, floating: paint.alpha < 1 && floating }, change };
}

/** Verlauf aus einer einzigen Farbe; so wehren sich manche Newsletter gegen dunkle Darstellung. */
function flatGradient(style: CSSStyleDeclaration, image: string) {
  if (!GRADIENT.test(image) || !style.backgroundSize.startsWith("auto")) {
    return null;
  }
  const [first, ...others] = image.match(COLOR) ?? [];
  const paint = first && others.every((color) => color === first) ? parsePaint(first) : null;
  return paint?.alpha === 1 ? paint : null;
}

/** Rahmen. Auf einer Fläche, die bleibt, etwa um einen Knopf im farbigen Kopf, bleiben auch sie. */
function readLines(style: CSSStyleDeclaration, outer: Ground, inner: Ground, theme: DarkTheme): Change[] {
  const ground = [outer.colors, inner.colors].find((colors) => colors && !sameColor(colors.before, colors.after));
  if (!ground || !inner.colors) {
    return [];
  }
  return SIDES.flatMap((side): Change[] => {
    const name = `border-${side}-color`;
    const visible = parseFloat(style.getPropertyValue(`border-${side}-width`)) > 0;
    const paint = visible ? parsePaint(style.getPropertyValue(name)) : null;
    if (!paint?.alpha) {
      return [];
    }
    // Immer setzen: Ohne eigene Farbe folgte der Rahmen sonst der neuen Schrift.
    const change: Change[] = [[name, hex(darkLine(over(paint, ground.before), ground.after, theme))]];
    if (RELIEF.test(style.getPropertyValue(`border-${side}-style`))) {
      change.push([`border-${side}-style`, "solid"]);
    }
    return change;
  });
}

/** Schrift. Jedes Element bekommt seine eigene, sonst erbte es die neue seines Vorfahren. */
function readText(style: CSSStyleDeclaration, { colors, floating }: Ground, theme: DarkTheme): Change[] {
  const fill = style.getPropertyValue("-webkit-text-fill-color");
  const css = fill || style.color;
  const set = (value: string): Change[] => [
    ["color", value],
    ...(fill && fill !== style.color ? [["-webkit-text-fill-color", value] as Change] : []),
  ];
  if (!colors) {
    return set(css);
  }
  const paint = parsePaint(css) ?? { rgb: [0, 0, 0], alpha: 1 };
  const text = over(paint, colors.before);
  const dark = darkText(text, colors.before, colors.after, theme);
  if (dark === null) {
    return set(floating ? css : "transparent");
  }
  const change = set(hex(dark));
  if (!sameColor(dark, text) && style.textShadow !== "none") {
    // Ein heller Schein um dunkle Schrift verwischte die helle.
    change.push(["text-shadow", "none"]);
  }
  return change;
}

function hex(rgb: Rgb): string {
  return toHex(rgb.map(Math.round));
}

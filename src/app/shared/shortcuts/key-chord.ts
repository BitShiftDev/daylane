/**
 * Eine Tastenkombination wie `Ctrl+Shift+R`, `?` oder `Delete`. Die Taste
 * steht als Wert von `KeyboardEvent.key`, Buchstaben klein oder groß; die
 * Leertaste heißt `Space`.
 */
export type Chord = string;

interface ParsedChord {
  /** `KeyboardEvent.key`, Buchstaben klein. */
  key: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
}

const MODIFIERS = new Set(["Ctrl", "Shift", "Alt"]);

/** Tasten, die je nach Tastaturbelegung Umschalt brauchen; Umschalt zählt bei ihnen nicht. */
function isSymbol(key: string): boolean {
  return key.length === 1 && !/[\p{L}\p{N}]/u.test(key);
}

function isFunctionKey(key: string): boolean {
  return /^F\d{1,2}$/.test(key);
}

export function parseChord(chord: Chord): ParsedChord {
  // Das letzte Glied ist die Taste, davor stehen die Zusatztasten.
  const parts = chord.split("+");
  const key = parts.at(-1)!;
  const modifiers = new Set(parts.slice(0, -1));
  for (const m of modifiers) {
    if (!MODIFIERS.has(m)) {
      throw new Error(`Unbekannte Zusatztaste ${m} in ${chord}`);
    }
  }
  return {
    key: key === "Space" ? " " : key.length === 1 ? key.toLowerCase() : key,
    ctrl: modifiers.has("Ctrl"),
    shift: modifiers.has("Shift"),
    alt: modifiers.has("Alt"),
  };
}

/** Passt der Tastendruck zur Kombination? Die Super-Taste gehört dem Desktop. */
export function matchesChord(event: KeyboardEvent, chord: Chord): boolean {
  if (event.metaKey) {
    return false;
  }
  const c = parseChord(chord);
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  if (key !== c.key || event.ctrlKey !== c.ctrl || event.altKey !== c.alt) {
    return false;
  }
  return isSymbol(c.key) || event.shiftKey === c.shift;
}

/**
 * Darf die Kombination auch in Eingabefeldern und im Editor wirken? Nur mit
 * Strg und bei Funktionstasten; einzelne Buchstaben und Pfeile gehören dort
 * dem Text.
 */
export function worksWhileTyping(chord: Chord): boolean {
  const c = parseChord(chord);
  return c.ctrl || isFunctionKey(c.key);
}

/** Namen der Tasten für die Übersicht, wie sie auf deutschen Tastaturen stehen. */
const KEY_LABELS: Record<string, string> = {
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  PageUp: "Bild ↑",
  PageDown: "Bild ↓",
  Delete: "Entf",
  Insert: "Einfg",
  Escape: "Esc",
  Enter: "Enter",
  Home: "Pos1",
  End: "Ende",
  " ": "Leertaste",
};

/** Glieder der Kombination zum Anzeigen, etwa `["Strg", "Umschalt", "R"]`. */
export function chordLabel(chord: Chord): string[] {
  const c = parseChord(chord);
  const parts: string[] = [];
  if (c.ctrl) parts.push("Strg");
  if (c.alt) parts.push("Alt");
  if (c.shift) parts.push("Umschalt");
  parts.push(KEY_LABELS[c.key] ?? (c.key.length === 1 ? c.key.toUpperCase() : c.key));
  return parts;
}

/** Wert für `aria-keyshortcuts`, etwa `Control+Shift+R`. */
export function ariaChord(chord: Chord): string {
  const c = parseChord(chord);
  const parts: string[] = [];
  if (c.ctrl) parts.push("Control");
  if (c.alt) parts.push("Alt");
  if (c.shift) parts.push("Shift");
  parts.push(c.key === " " ? "Space" : c.key.length === 1 ? c.key.toUpperCase() : c.key);
  return parts.join("+");
}

/**
 * Schreibt man gerade Text? Dann wirken nur Kombinationen mit Strg.
 * Elemente aus dem Mail-iframe gehören zu einem anderen Fenster; deshalb
 * zählen Tag-Name und `isContentEditable`, nicht `instanceof`.
 */
export function isTypingTarget(target: EventTarget | null): boolean {
  const element = target as HTMLElement | null;
  if (!element || typeof element.tagName !== "string") {
    return false;
  }
  if (element.isContentEditable) {
    return true;
  }
  switch (element.tagName) {
    case "TEXTAREA":
    case "SELECT":
      return true;
    case "INPUT":
      return !NON_TEXT_INPUTS.has((element as HTMLInputElement).type);
    default:
      return false;
  }
}

/** Eingabefelder ohne Text; in ihnen wirken alle Kürzel. */
const NON_TEXT_INPUTS = new Set(["checkbox", "radio", "button", "submit", "reset", "color", "file"]);

import { inEnglish } from "../../testing/language";
import { texts } from "../../texts/texts";
import {
  ariaChord,
  chordLabel,
  isTypingTarget,
  matchesChord,
  worksWhileTyping,
} from "./key-chord";
import { SHORTCUTS, ShortcutDefinition, ShortcutGroup } from "./shortcut-catalog";

function key(key: string, init: KeyboardEventInit = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key, ...init });
}

describe("matchesChord", () => {
  it("unterscheidet Buchstaben mit und ohne Umschalt und Strg", () => {
    expect(matchesChord(key("r"), "R")).toBe(true);
    expect(matchesChord(key("R", { shiftKey: true }), "R")).toBe(false);
    expect(matchesChord(key("R", { shiftKey: true }), "Shift+R")).toBe(true);
    expect(matchesChord(key("r", { ctrlKey: true }), "R")).toBe(false);
    expect(matchesChord(key("R", { ctrlKey: true, shiftKey: true }), "Ctrl+Shift+R")).toBe(true);
  });

  it("übergeht Umschalt bei Zeichen, die je nach Belegung Umschalt brauchen", () => {
    // Auf deutschen Tastaturen liegen ? und / auf der Umschaltebene.
    expect(matchesChord(key("?", { shiftKey: true }), "?")).toBe(true);
    expect(matchesChord(key("/", { shiftKey: true }), "/")).toBe(true);
    expect(matchesChord(key(".", { ctrlKey: true }), "Ctrl+.")).toBe(true);
  });

  it("lässt Kombinationen mit der Super-Taste dem Desktop", () => {
    expect(matchesChord(key("e", { metaKey: true }), "E")).toBe(false);
  });

  it("erkennt benannte Tasten und Alt", () => {
    expect(matchesChord(key("Delete"), "Delete")).toBe(true);
    expect(matchesChord(key(" "), "Space")).toBe(true);
    expect(matchesChord(key(" ", { ctrlKey: true }), "Space")).toBe(false);
    expect(matchesChord(key("1", { ctrlKey: true, altKey: true }), "Ctrl+Alt+1")).toBe(true);
    expect(matchesChord(key("1", { ctrlKey: true }), "Ctrl+Alt+1")).toBe(false);
  });
});

describe("worksWhileTyping", () => {
  it("lässt in Feldern nur Strg-Kombinationen und Funktionstasten zu", () => {
    expect(worksWhileTyping("Ctrl+N")).toBe(true);
    expect(worksWhileTyping("F9")).toBe(true);
    expect(worksWhileTyping("N")).toBe(false);
    expect(worksWhileTyping("Delete")).toBe(false);
    expect(worksWhileTyping("?")).toBe(false);
  });
});

describe("isTypingTarget", () => {
  it("zählt Textfelder, Auswahllisten und den Editor, nicht aber Knöpfe und Kästchen", () => {
    const input = document.createElement("input");
    const checkbox = Object.assign(document.createElement("input"), { type: "checkbox" });
    const editor = document.createElement("div");
    Object.defineProperty(editor, "isContentEditable", { value: true });

    expect(isTypingTarget(input)).toBe(true);
    expect(isTypingTarget(document.createElement("textarea"))).toBe(true);
    expect(isTypingTarget(document.createElement("select"))).toBe(true);
    expect(isTypingTarget(editor)).toBe(true);
    expect(isTypingTarget(checkbox)).toBe(false);
    expect(isTypingTarget(document.createElement("button"))).toBe(false);
    expect(isTypingTarget(document)).toBe(false);
    expect(isTypingTarget(null)).toBe(false);
  });
});

describe("Beschriftung", () => {
  it("nennt die Tasten wie auf deutschen Tastaturen", () => {
    expect(chordLabel("Ctrl+Shift+R")).toEqual(["Strg", "Umschalt", "R"]);
    expect(chordLabel("Delete")).toEqual(["Entf"]);
    expect(chordLabel("Shift+ArrowDown")).toEqual(["Umschalt", "↓"]);
    expect(chordLabel("?")).toEqual(["?"]);
    expect(chordLabel("Space")).toEqual(["Leertaste"]);
  });

  it("schreibt aria-keyshortcuts nach der Spezifikation", () => {
    expect(ariaChord("Ctrl+Shift+R")).toBe("Control+Shift+R");
    expect(ariaChord("Insert")).toBe("Insert");
    expect(ariaChord("Space")).toBe("Space");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("nennt die Tasten wie auf englischen Tastaturen", () => {
      expect(chordLabel("Ctrl+Shift+R")).toEqual(["Ctrl", "Shift", "R"]);
      expect(chordLabel("Delete")).toEqual(["Delete"]);
      expect(chordLabel("Space")).toEqual(["Space"]);
    });
  });
});

describe("SHORTCUTS", () => {
  it("vergibt in einem Bereich (samt „Allgemein“) keine Taste doppelt", () => {
    const definitions = Object.entries(SHORTCUTS) as [string, ShortcutDefinition][];
    const groups: ShortcutGroup[] = ["mail", "calendar", "contacts"];
    for (const group of groups) {
      const seen = new Map<string, string>();
      for (const [id, d] of definitions) {
        if (d.group !== group && d.group !== "general") {
          continue;
        }
        for (const chord of d.keys) {
          expect(seen.get(chord), `${chord} in ${id}`).toBeUndefined();
          seen.set(chord, id);
        }
      }
    }
  });

  it("hat zu jedem Kürzel genau einen Text", () => {
    expect(Object.keys(texts.shortcuts.labels).sort()).toEqual(Object.keys(SHORTCUTS).sort());
  });

  it("nutzt Strg+Q nicht, das unter Linux beendet", () => {
    const chords = Object.values(SHORTCUTS).flatMap((d) => d.keys as readonly string[]);
    expect(chords).not.toContain("Ctrl+Q");
  });
});

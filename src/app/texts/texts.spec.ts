import { german } from "./de";
import { english } from "./en";
import { calendarLocale } from "./texts";
import { inEnglish } from "../testing/language";

/** Alle Texte mit ihrem Pfad; Funktionen mit Zahlen und Namen als Beispiel. */
function entries(value: unknown, path = ""): [path: string, value: unknown][] {
  if (typeof value === "object" && value !== null) {
    return Object.entries(value).flatMap(([key, v]) => entries(v, path ? `${path}.${key}` : key));
  }
  return [[path, value]];
}

describe("Textdateien", () => {
  const de = new Map(entries(german.texts));
  const en = new Map(entries(english.texts));

  it("haben in jeder Sprache dieselben Schlüssel", () => {
    expect([...en.keys()].sort()).toEqual([...de.keys()].sort());
  });

  // Weniger Parameter erlaubt TypeScript; dann fehlte im Satz die Zahl oder der Name.
  it("nutzen in jeder Sprache dieselben Angaben", () => {
    for (const [path, value] of de) {
      const other = en.get(path);
      expect(typeof other, path).toBe(typeof value);
      if (typeof value === "function") {
        expect((other as Function).length, path).toBe(value.length);
      }
    }
  });

  it("enthalten keinen leeren Text und auf Englisch keine deutschen Reste", () => {
    for (const [path, value] of [...de, ...en]) {
      expect(value, path).not.toBe("");
    }
    for (const [path, value] of en) {
      expect(String(value), path).not.toMatch(/[äöüßÄÖÜ„]/);
    }
  });
});

describe("Sprache für FullCalendar", () => {
  it("ist ohne weitere Angabe Deutsch", () => {
    expect(calendarLocale()).toMatchObject({ code: "de-DE", todayText: "Heute" });
  });

  describe("auf Englisch", () => {
    inEnglish("en-US");

    it("nimmt die Region für Uhrzeiten und Daten mit", () => {
      expect(calendarLocale()).toMatchObject({ code: "en-US", todayHint: "This $0" });
    });
  });
});

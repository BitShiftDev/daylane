import css from "../../../colors.css" with { loader: "text" };

import { COLOR_ROLES, DEFAULT_PALETTES, contrastProblems, palette, readColor } from "./color-roles";

/** Rollen, die bewusst nicht einstellbar sind. */
const FIXED = [
  "shadow",
  "label-bg",
  "label-fg",
  "ms-line",
  "ms-bg",
  "ms-fg",
  "google-line",
  "google-bg",
  "google-fg",
];

describe("Farbrollen", () => {
  it("bietet jede Rolle mit eigenem Wert für hell und dunkel an, samt Vorgabe", () => {
    const inCss = [...css.matchAll(/^ {2}--([\w-]+): light-dark\(#/gm)].map((match) => match[1]);
    const offered = COLOR_ROLES.map(({ id }) => id);
    expect([...offered, ...FIXED].sort()).toEqual(inCss.sort());

    for (const id of offered) {
      expect(DEFAULT_PALETTES.light[id], id).toMatch(/^#[0-9a-f]{6}$/);
      expect(DEFAULT_PALETTES.dark[id], id).toMatch(/^#[0-9a-f]{6}$/);
    }
  });

  it("hält die Schrift in den Vorgaben überall lesbar", () => {
    expect(contrastProblems("light", DEFAULT_PALETTES.light)).toEqual([]);
    expect(contrastProblems("dark", DEFAULT_PALETTES.dark)).toEqual([]);
  });

  it("nimmt nur brauchbare eigene Farben bekannter Rollen", () => {
    const colors = palette("light", { accent: "#0a7b5c", bg: "red", unbekannt: "#123456" });
    expect(colors).toEqual({ ...DEFAULT_PALETTES.light, accent: "#0a7b5c" });
  });

  it("nennt je Schrift nur die schlechteste Fläche", () => {
    const [problem, ...others] = contrastProblems("dark", palette("dark", { surface: "#f0ecf7", muted: "#ffffff" }));
    expect(problem).toMatchObject({ text: "text", on: "surface" });
    expect(problem.ratio).toBeCloseTo(1);
    expect(others.map(({ text, on }) => [text, on])).toEqual([["muted", "surface"]]);
  });

  it("prüft im hellen Design auch die Schrift auf dem Himmel", () => {
    const colors = palette("light", {
      text: "#ffffff",
      bg: "#101010",
      ground: "#101010",
      surface: "#101010",
      slip: "#101010",
    });
    expect(contrastProblems("light", colors)).toContainEqual(expect.objectContaining({ text: "text", on: null }));
  });

  it.each([
    ["#0A7B5C", "#0a7b5c"],
    [" 0a7b5c ", "#0a7b5c"],
    ["#abc", "#aabbcc"],
    ["grün", null],
    ["#12345", null],
    ["", null],
  ])("liest %j als %j", (input, color) => {
    expect(readColor(input)).toBe(color);
  });
});

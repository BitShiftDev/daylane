import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import { MockCommands, settingsState } from "../../testing/mock-commands";
import { DEFAULT_PALETTES } from "./color-roles";
import { ColorScheme } from "./color-scheme";
import { ColorSettings } from "./color-settings";
import { SettingsStore } from "./settings-store";

describe("ColorSettings", () => {
  let commands: MockCommands;

  beforeEach(() => (commands = new MockCommands()));

  afterEach(() => {
    commands.clear();
    document.documentElement.removeAttribute("style");
  });

  async function renderColors(colors = {}, dark = false) {
    commands.returns("settings", settingsState({ colors }));
    const result = await render(ColorSettings, {
      providers: [{ provide: ColorScheme, useValue: { dark: signal(dark) } }],
    });
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return result;
  }

  const field = (label: string) => screen.getByRole("textbox", { name: label, hidden: true }) as HTMLInputElement;
  const picker = (label: string) => screen.getByLabelText(`${label}, Farbwähler`) as HTMLInputElement;
  const variable = (name: string) => document.documentElement.style.getPropertyValue(name);

  function enter(input: HTMLInputElement, value: string, ...events: string[]): void {
    input.value = value;
    for (const event of events) {
      input.dispatchEvent(new Event(event));
    }
  }

  it("zeigt die Vorgaben und lässt die Seite dann unberührt", async () => {
    await renderColors();
    expect(field("Akzent").value).toBe(DEFAULT_PALETTES.light.accent);
    expect(picker("Akzent").value).toBe(DEFAULT_PALETTES.light.accent);
    expect(variable("--accent")).toBe("");
    expect(screen.queryByText(/Schlecht lesbar/)).toBeNull();
  });

  it("speichert eine getippte Farbe und setzt sie an die Seite, je Design getrennt", async () => {
    const { fixture } = await renderColors();
    enter(field("Akzent"), "0A7B5C", "input", "change");
    await fixture.whenStable();

    expect(commands.savedSettings()?.colors).toEqual({ light: { accent: "#0a7b5c" }, dark: {} });
    expect(variable("--accent")).toBe(`light-dark(#0a7b5c, ${DEFAULT_PALETTES.dark.accent})`);
    expect(field("Akzent").value).toBe("#0a7b5c");

    screen.getByRole("radio", { name: "Dunkel" }).click();
    await fixture.whenStable();
    expect(field("Akzent").value).toBe(DEFAULT_PALETTES.dark.accent);
    enter(field("Akzent"), "#7fe0c0", "input", "change");
    await fixture.whenStable();
    expect(variable("--accent")).toBe("light-dark(#0a7b5c, #7fe0c0)");
  });

  it("probiert im Farbwähler nur aus und speichert erst die fertige Wahl", async () => {
    const { fixture } = await renderColors();
    enter(picker("Akzent"), "#112233", "input");
    await fixture.whenStable();
    expect(variable("--accent")).toContain("#112233");
    expect(field("Akzent").value).toBe("#112233");
    expect(commands.count("update_settings")).toBe(0);

    enter(picker("Akzent"), "#223344", "input", "change");
    await fixture.whenStable();
    expect(commands.count("update_settings")).toBe(1);
    expect(commands.savedSettings()?.colors.light).toEqual({ accent: "#223344" });
  });

  it("nimmt eine nur ausprobierte Farbe beim Verlassen zurück", async () => {
    const { fixture } = await renderColors();
    enter(picker("Akzent"), "#112233", "input");
    await fixture.whenStable();
    fixture.destroy();
    TestBed.tick();
    expect(variable("--accent")).toBe("");
  });

  it("sagt, wenn die Eingabe keine Farbe ist, und behält die alte", async () => {
    const { fixture } = await renderColors();
    enter(field("Akzent"), "violett", "input", "change");
    await fixture.whenStable();
    expect(screen.getByRole("alert").textContent).toContain("keine Farbe");
    expect(field("Akzent").getAttribute("aria-invalid")).toBe("true");
    expect(field("Akzent").value).toBe("violett");
    expect(commands.count("update_settings")).toBe(0);
  });

  it("setzt eine einzelne Farbe zurück und behält den Fokus", async () => {
    const { fixture } = await renderColors({ light: { accent: "#0a7b5c" } });
    screen.getByRole("button", { name: "Akzent: Vorgabe wiederherstellen" }).click();
    await fixture.whenStable();
    expect(commands.savedSettings()?.colors.light).toEqual({});
    expect(variable("--accent")).toBe("");
    expect(document.activeElement).toBe(field("Akzent"));
    expect(screen.queryByRole("button", { name: /Vorgabe wiederherstellen/ })).toBeNull();
  });

  it("setzt alle Farben des Designs zurück und macht das auf Wunsch rückgängig", async () => {
    const own = { light: { accent: "#0a7b5c", line: "#dddddd" }, dark: { accent: "#7fe0c0" } };
    const { fixture } = await renderColors(own);
    screen.getByRole("button", { name: "Helle Farben zurücksetzen" }).click();
    await fixture.whenStable();
    expect(commands.savedSettings()?.colors).toEqual({ light: {}, dark: own.dark });

    screen.getByRole("button", { name: "Rückgängig" }).click();
    await fixture.whenStable();
    expect(commands.savedSettings()?.colors).toEqual(own);
    expect(screen.getByRole("button", { name: "Helle Farben zurücksetzen" })).toBeTruthy();
  });

  it("warnt vor schlecht lesbarer Schrift und stellt das Paar wieder her", async () => {
    const { fixture } = await renderColors({ light: { accent: "#ffee88", line: "#dddddd" } });
    const warning = within(screen.getByRole("status"));
    expect(warning.getByText(/„Schrift auf Akzent“ auf „Akzent“: 1,\d : 1/)).toBeTruthy();

    warning.getByRole("button", { name: "Vorgabe für „Schrift auf Akzent“ auf „Akzent“" }).click();
    await fixture.whenStable();
    expect(commands.savedSettings()?.colors.light).toEqual({ line: "#dddddd" });
    expect(screen.queryByText(/Schlecht lesbar/)).toBeNull();
  });

  it("beginnt mit dem sichtbaren Design", async () => {
    await renderColors({}, true);
    expect((screen.getByRole("radio", { name: "Dunkel" }) as HTMLInputElement).checked).toBe(true);
    expect(field("Akzent").value).toBe(DEFAULT_PALETTES.dark.accent);
  });
});

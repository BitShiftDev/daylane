import { Component, signal } from "@angular/core";
import { render, screen } from "@testing-library/angular";

import { MockCommands } from "../../testing/mock-commands";
import { PEOPLE_DELAY_MS, RecipientField, SUGGEST_DELAY_MS } from "./recipient-field";
import type { RecipientSuggestion } from "./suggestions-api";

@Component({
  imports: [RecipientField],
  template: `
    <label for="to">An</label>
    <app-recipient-field inputId="to" [(value)]="line" />
    <button type="button">Weiter</button>
  `,
})
class Host {
  readonly line = signal("");
}

const ANNA: RecipientSuggestion = {
  name: "Anna Berger",
  address: "anna.berger@example.org",
  source: "contact",
};
const ANDREAS: RecipientSuggestion = {
  name: "Andreas Vogt",
  address: "andreas@kunde.example",
  source: "recent",
};
const LEA: RecipientSuggestion = {
  name: "Lea Brandt",
  address: "lea.brandt@example.com",
  source: "directory",
};

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

describe("RecipientField", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .handles("suggest_recipients", ({ query }) =>
        String(query).toLowerCase().startsWith("an") ? [ANNA, ANDREAS] : [],
      )
      .returns("suggest_people", []);
  });

  afterEach(() => commands.clear());

  async function setup() {
    const result = await render(Host);
    const input = screen.getByRole("combobox", { name: "An" }) as HTMLInputElement;
    return { ...result, input, host: result.fixture.componentInstance };
  }

  async function typeInto(
    input: HTMLInputElement,
    value: string,
    fixture: { whenStable(): Promise<unknown> },
    delay = SUGGEST_DELAY_MS,
  ) {
    input.focus();
    input.value = value;
    input.setSelectionRange(value.length, value.length);
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await fixture.whenStable();
    await wait(delay + 30);
    await fixture.whenStable();
  }

  async function key(input: HTMLInputElement, key: string, fixture: { whenStable(): Promise<unknown> }) {
    input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    await fixture.whenStable();
  }

  it("schlägt zum getippten Empfänger Kontakte und Korrespondenten vor", async () => {
    const { input, fixture } = await setup();

    await typeInto(input, "ben@example.org, an", fixture);

    expect(commands.calls.find((c) => c.cmd === "suggest_recipients")?.args).toEqual({
      query: "an",
      limit: 8,
    });
    const options = screen.getAllByRole("option");
    expect(options.map((o) => o.getAttribute("aria-label"))).toEqual([
      "Anna Berger, anna.berger@example.org, Kontakt",
      "Andreas Vogt, andreas@kunde.example, aus deinen Mails",
    ]);
    expect(input.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("listbox", { name: "Adressvorschläge" })).toBeTruthy();
  });

  it("übernimmt mit Enter den ersten Vorschlag und schließt die Liste", async () => {
    const { input, fixture, host } = await setup();
    await typeInto(input, "ben@example.org, an", fixture);

    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    input.dispatchEvent(enter);
    await fixture.whenStable();
    await wait(0);
    await fixture.whenStable();

    expect(enter.defaultPrevented).toBe(true);
    expect(host.line()).toBe("ben@example.org, Anna Berger <anna.berger@example.org>, ");
    expect(input.value).toBe(host.line());
    expect(screen.queryByRole("option")).toBeNull();
    expect(input.getAttribute("aria-expanded")).toBe("false");
  });

  it("wählt mit den Pfeiltasten und übernimmt per Klick", async () => {
    const { input, fixture, host } = await setup();
    await typeInto(input, "an", fixture);

    await key(input, "ArrowDown", fixture);
    await wait(0);
    await fixture.whenStable();
    const active = input.getAttribute("aria-activedescendant");
    expect(active && document.getElementById(active)?.textContent).toContain("Andreas Vogt");

    screen.getByRole("option", { name: /Anna Berger/ }).click();
    await fixture.whenStable();
    expect(host.line()).toBe("Anna Berger <anna.berger@example.org>, ");
  });

  it("schließt mit Escape und schlägt nichts vor, was schon dasteht", async () => {
    const { input, fixture } = await setup();
    await typeInto(input, "anna.berger@example.org, an", fixture);
    expect(screen.getAllByRole("option").map((o) => o.id && o.textContent)).toHaveLength(1);
    expect(screen.getByRole("option").textContent).toContain("Andreas Vogt");

    await key(input, "Escape", fixture);
    expect(screen.queryByRole("option")).toBeNull();
  });

  it("hängt Vorschläge vom Anbieter hinten an", async () => {
    commands.handles("suggest_people", () => [LEA, ANNA]);
    const { input, fixture } = await setup();
    await typeInto(input, "an", fixture, PEOPLE_DELAY_MS);

    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      expect.stringContaining("Anna Berger"),
      expect.stringContaining("Andreas Vogt"),
      expect.stringContaining("Lea Brandt"),
    ]);
  });

  it("sendet mit Enter nichts ab, solange keine Liste offen ist", async () => {
    const { input, fixture } = await setup();
    await typeInto(input, "xyz", fixture);
    expect(screen.queryByRole("option")).toBeNull();

    expect(input.getAttribute("aria-expanded")).toBe("false");
    await key(input, "ArrowDown", fixture);
    expect(input.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("listbox")).toBeNull();

    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    input.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(true);
  });

  it("öffnet die Liste nicht ohne Fokus und fragt ohne Text nicht", async () => {
    const { input, fixture } = await setup();
    await typeInto(input, "an", fixture);
    screen.getByRole("button", { name: "Weiter" }).focus();
    await fixture.whenStable();
    await wait(0);
    await fixture.whenStable();
    expect(screen.queryByRole("option")).toBeNull();

    const before = commands.count("suggest_recipients");
    await typeInto(input, "an, ", fixture);
    expect(commands.count("suggest_recipients")).toBe(before);
  });
});

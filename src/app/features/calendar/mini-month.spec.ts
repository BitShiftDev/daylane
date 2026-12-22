import { render, screen } from "@testing-library/angular";

import { MiniMonth, monthGrid, weekdayLabels } from "./mini-month";

describe("monthGrid", () => {
  it("beginnt die Woche am Montag und lässt fremde Tage leer", () => {
    // Der 1. Dezember 2026 ist ein Dienstag.
    const weeks = monthGrid(new Date(2026, 11, 15), new Date(2026, 11, 11), null, null);
    expect(weeks[0][0]).toBeNull();
    expect(weeks[0][1]?.label).toBe(1);
    expect(weeks.at(-1)?.filter(Boolean).at(-1)?.label).toBe(31);
    expect(weeks.every((w) => w.length === 7)).toBe(true);
  });

  it("beginnt die Woche auf Wunsch am Sonntag", () => {
    const weeks = monthGrid(new Date(2026, 11, 1), new Date(2026, 11, 11), null, null, 0);
    expect(weeks[0].slice(0, 3).map((d) => d?.label ?? null)).toEqual([null, null, 1]);
    expect(weekdayLabels(0)).toEqual(["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"]);
    expect(weekdayLabels(6)[0]).toBe("Sa");
  });

  it("markiert heute und den sichtbaren Zeitraum", () => {
    const weeks = monthGrid(
      new Date(2026, 11, 1),
      new Date(2026, 11, 11),
      new Date(2026, 11, 7),
      new Date(2026, 11, 14),
    );
    const days = weeks.flat().filter((d) => d !== null);
    expect(days.filter((d) => d.today).map((d) => d.label)).toEqual([11]);
    expect(days.filter((d) => d.inRange).map((d) => d.label)).toEqual([7, 8, 9, 10, 11, 12, 13]);
  });
});

describe("MiniMonth", () => {
  it("zeigt den Monat des Ankers, blättert und meldet den gewählten Tag", async () => {
    const picked = vi.fn();
    await render(MiniMonth, {
      inputs: { anchor: new Date(2026, 11, 9), today: new Date(2026, 11, 11) },
      on: { picked },
    });

    expect(screen.getByRole("heading", { name: "Dezember 2026" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Freitag, 11. Dezember 2026" }).getAttribute("aria-current"),
    ).toBe("date");

    screen.getByRole("button", { name: "Nächster Monat" }).click();
    expect(await screen.findByRole("heading", { name: "Januar 2027" })).toBeTruthy();

    screen.getByRole("button", { name: "Freitag, 15. Januar 2027" }).click();
    expect(picked).toHaveBeenCalledWith(new Date(2027, 0, 15));
  });

  it("ist mit Tab ein einziger Halt, die Pfeiltasten gehen von Tag zu Tag", async () => {
    const { fixture } = await render(MiniMonth, {
      inputs: { anchor: new Date(2026, 11, 9), today: new Date(2026, 11, 30) },
    });
    const stops = () =>
      screen
        .getAllByRole("button", { name: /202\d$/ })
        .filter((b) => b.tabIndex === 0)
        .map((b) => b.getAttribute("aria-label"));
    expect(stops()).toEqual(["Mittwoch, 30. Dezember 2026"]);

    screen.getByRole("button", { name: "Mittwoch, 30. Dezember 2026" }).focus();
    for (const [key, label] of [
      ["ArrowLeft", "Dienstag, 29. Dezember 2026"],
      ["ArrowDown", "Dienstag, 5. Januar 2027"],
      ["PageUp", "Samstag, 5. Dezember 2026"],
    ]) {
      document.activeElement!.dispatchEvent(
        new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }),
      );
      await fixture.whenStable();
      expect(document.activeElement?.getAttribute("aria-label")).toBe(label);
      expect(stops()).toEqual([label]);
    }
  });
});

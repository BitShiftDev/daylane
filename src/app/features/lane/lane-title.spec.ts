import { dayTitle, weekTitle } from "./lane-title";

const TODAY = new Date(2026, 11, 22);

describe("Überschriften der Zeitspur", () => {
  it("nennt nahe Tage beim Namen, andere mit Datum", () => {
    expect(dayTitle(TODAY, TODAY)).toBe("Heute");
    expect(dayTitle(new Date(2026, 11, 23), TODAY)).toBe("Morgen");
    expect(dayTitle(new Date(2026, 11, 21), TODAY)).toBe("Gestern");
    expect(dayTitle(new Date(2026, 11, 24), TODAY)).toBe("Donnerstag, 24. Dezember");
    expect(dayTitle(new Date(2027, 0, 4), TODAY)).toBe("Montag, 4. Januar 2027");
  });

  it("fasst Wochen zusammen, mit Jahr nur außerhalb des laufenden", () => {
    expect(weekTitle(new Date(2026, 11, 21), new Date(2026, 11, 27), TODAY)).toBe("21.–27. Dezember");
    expect(weekTitle(new Date(2027, 0, 4), new Date(2027, 0, 10), TODAY)).toBe("4.–10. Januar 2027");
    expect(weekTitle(new Date(2026, 11, 28), new Date(2027, 0, 3), TODAY)).toMatch(/2026.*2027/);
  });
});

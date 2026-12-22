import { durationLabel, planLabel } from "./plan-format";

describe("planLabel", () => {
  const today = new Date(2026, 11, 22, 10);

  it("nennt nahe Tage beim Namen und ferne mit Datum", () => {
    expect(planLabel(new Date(2026, 11, 22, 12), today)).toBe("heute um 12:00");
    expect(planLabel(new Date(2026, 11, 23, 8), today)).toBe("morgen um 08:00");
    expect(planLabel(new Date(2026, 11, 28, 9, 30), today)).toBe("am Montag um 09:30");
    expect(planLabel(new Date(2026, 11, 29, 9), today)).toBe("am 29. Dezember um 09:00");
  });
});

describe("durationLabel", () => {
  it("lässt weg, was null ist", () => {
    expect([45, 60, 135].map(durationLabel)).toEqual(["45 Min.", "1 Std.", "2 Std. 15 Min."]);
  });
});

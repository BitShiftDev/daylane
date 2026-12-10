import { receivedLabel } from "./received-label";

describe("receivedLabel", () => {
  const now = new Date(2026, 11, 10, 15, 0);

  it("zeigt heute nur die Uhrzeit", () => {
    expect(receivedLabel(new Date(2026, 11, 10, 8, 5).toISOString(), now)).toBe(
      "08:05",
    );
  });

  it("zeigt in der letzten Woche den Wochentag", () => {
    // Mit oder ohne Punkt, je nach ICU-Version.
    expect(receivedLabel(new Date(2026, 11, 8, 23, 0).toISOString(), now)).toMatch(
      /^Di\.?$/,
    );
  });

  it("zeigt ältere Mails mit Datum", () => {
    expect(receivedLabel(new Date(2026, 10, 3, 9, 0).toISOString(), now)).toBe(
      "03.11.2026",
    );
  });

  it("bleibt ohne Zeitangabe leer", () => {
    expect(receivedLabel(null, now)).toBe("");
  });
});

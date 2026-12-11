import { addDays, splitWall, toCoreUtc, toWall, wallToUtc } from "./calendar-time";

const utc = (date: string, time: string, zone: string) => {
  const instant = wallToUtc(date, time, zone);
  return instant ? toCoreUtc(instant) : null;
};

describe("wallToUtc", () => {
  it("rechnet Berliner Winter- und Sommerzeit um", () => {
    expect(utc("2026-12-14", "09:00", "Europe/Berlin")).toBe("2026-12-14T08:00:00Z");
    expect(utc("2027-04-05", "09:00", "Europe/Berlin")).toBe("2027-04-05T07:00:00Z");
  });

  it("schiebt eine Uhrzeit in der Lücke der Sommerzeit nach hinten", () => {
    // 28.3.2027: Um 2 Uhr springt die Uhr auf 3 Uhr; 2:30 Uhr gibt es nicht.
    expect(utc("2027-03-28", "02:30", "Europe/Berlin")).toBe("2027-03-28T01:30:00Z");
    expect(toWall(new Date("2027-03-28T01:30:00Z"), "Europe/Berlin")).toBe("2027-03-28T03:30:00");
    expect(utc("2027-03-28", "01:59", "Europe/Berlin")).toBe("2027-03-28T00:59:00Z");
    expect(utc("2027-03-28", "03:00", "Europe/Berlin")).toBe("2027-03-28T01:00:00Z");
  });

  it("nimmt bei doppelter Stunde der Winterzeit die erste", () => {
    // 25.10.2026: 2:30 Uhr gibt es in Sommer- und in Winterzeit.
    expect(utc("2026-10-25", "02:30", "Europe/Berlin")).toBe("2026-10-25T00:30:00Z");
    expect(utc("2026-10-25", "03:30", "Europe/Berlin")).toBe("2026-10-25T02:30:00Z");
  });

  it("kennt fremde Zeitzonen samt ihrer eigenen Umstellung", () => {
    // New York stellt 2027 schon am 14.3. um, zwei Wochen vor Europa.
    expect(utc("2027-03-10", "09:00", "America/New_York")).toBe("2027-03-10T14:00:00Z");
    expect(utc("2027-03-15", "09:00", "America/New_York")).toBe("2027-03-15T13:00:00Z");
    expect(utc("2026-12-14", "09:00", "Asia/Kolkata")).toBe("2026-12-14T03:30:00Z");
    // Südhalbkugel: Im Januar ist in Sydney Sommerzeit (+11), der Tag beginnt früher.
    expect(utc("2027-01-10", "09:00", "Australia/Sydney")).toBe("2027-01-09T22:00:00Z");
    expect(utc("2027-01-10", "09:00", "UTC")).toBe("2027-01-10T09:00:00Z");
  });

  it("lehnt ungültige Daten und Uhrzeiten ab", () => {
    for (const [date, time] of [
      ["2027-02-29", "09:00"],
      ["2026-12-14", "24:00"],
      ["2026-12-14", "9:00"],
      ["14.12.2026", "09:00"],
    ]) {
      expect(wallToUtc(date, time, "Europe/Berlin")).toBeNull();
    }
  });
});

describe("toWall und splitWall", () => {
  it("zeigt denselben Zeitpunkt in verschiedenen Zonen", () => {
    const instant = new Date("2027-03-10T14:00:00Z");
    expect(toWall(instant, "Europe/Berlin")).toBe("2027-03-10T15:00:00");
    expect(toWall(instant, "America/New_York")).toBe("2027-03-10T09:00:00");
    expect(splitWall(instant, "Asia/Tokyo")).toEqual({ date: "2027-03-10", time: "23:00" });
  });

  it("findet für jede Ortszeit zurück", () => {
    for (const zone of ["Europe/Berlin", "America/New_York", "Australia/Sydney"]) {
      for (let hour = 0; hour < 24 * 400; hour += 7) {
        const instant = new Date(Date.UTC(2026, 9, 1) + hour * 3_600_000);
        const { date, time } = splitWall(instant, zone);
        const back = wallToUtc(date, time, zone)!;
        // In der doppelten Stunde gilt die erste; sonst derselbe Zeitpunkt.
        expect(splitWall(back, zone)).toEqual({ date, time });
      }
    }
  });
});

describe("addDays", () => {
  it("zählt über Monats- und Jahresgrenzen und Schalttage", () => {
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2028-02-28", 1)).toBe("2028-02-29");
    expect(addDays("2027-03-01", -1)).toBe("2027-02-28");
    // Kein Versatz am Tag der Zeitumstellung.
    expect(addDays("2027-03-28", 1)).toBe("2027-03-29");
  });
});

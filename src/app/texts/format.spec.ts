import { inEnglish } from "../testing/language";
import {
  collator,
  countOf,
  dateFormat,
  formatClock,
  formatClockOnAxis,
  formatHour,
  formatList,
  formatOpeningList,
  formatNumber,
  formatTime,
  narrowClockOptions,
  plural,
} from "./format";

const EVENING = new Date(2026, 11, 24, 18, 5);
const MAILS = { one: "Mail", other: "Mails" };
/** `Intl` trennt je nach Version mit schmalen Leerzeichen. */
const plain = (text: string) => text.replace(/\s/g, " ");

const day = () => plain(dateFormat({ dateStyle: "long" }).format(EVENING));
const time = () => plain(dateFormat({ timeStyle: "short" }).format(EVENING));

describe("Formate", () => {
  it("sind auf Deutsch wie bisher", () => {
    expect(day()).toBe("24. Dezember 2026");
    expect(time()).toBe("18:05");
    expect([formatTime(EVENING), formatClock(1440), formatClockOnAxis(545), formatHour(9)]).toEqual([
      "18:05",
      "24:00",
      "09:05",
      "9",
    ]);
    expect(narrowClockOptions()).toMatchObject({ hour: "2-digit", omitZeroMinute: false });
    expect(formatNumber(1234.5)).toBe("1.234,5");
    expect(formatNumber(1234.56, { maximumFractionDigits: 0 })).toBe("1.235");
    expect(formatList(["Anna", "Ben", "Cem"])).toBe("Anna, Ben und Cem");
    expect(formatList(["Anna", "Ben", "Cem"], "disjunction")).toBe("Anna, Ben oder Cem");
    expect(formatOpeningList(["Der Termin", "Die Regel"])).toBe("Der Termin und die Regel");
    expect(["Zoe", "Öner", "Paul", "anna"].sort(collator({ sensitivity: "base" }).compare)).toEqual([
      "anna",
      "Öner",
      "Paul",
      "Zoe",
    ]);
  });

  describe("auf Englisch ohne englisches System", () => {
    inEnglish("en-GB");

    it("sind britisch mit 24 Stunden", () => {
      expect(day()).toBe("24 December 2026");
      expect(time()).toBe("18:05");
      expect(formatNumber(1234.5)).toBe("1,234.5");
      expect(formatList(["Anna", "Ben", "Cem"])).toBe("Anna, Ben and Cem");
      expect(formatList(["Anna", "Ben", "Cem"], "disjunction")).toBe("Anna, Ben or Cem");
    });
  });

  describe("auf Englisch mit dänischer Region", () => {
    inEnglish("en-DK");

    it("trennen Stunden und Minuten überall gleich", () => {
      expect([formatTime(EVENING), formatClock(545), formatClock(0), formatClock(1440), formatClockOnAxis(545)]).toEqual([
        "18.05",
        "09.05",
        "00.00",
        "24.00",
        "09.05",
      ]);
    });
  });

  describe("auf Englisch mit amerikanischem System", () => {
    inEnglish("en-US");

    it("folgen der Region", () => {
      expect(day()).toBe("December 24, 2026");
      expect(time()).toBe("6:05 PM");
      expect(formatTime(new Date("2026-12-24T17:05:00Z"), "America/New_York").replace(/\s/g, " ")).toBe("12:05 PM");
      expect([formatClock(545), formatClock(1440), formatHour(12)].map(plain)).toEqual([
        "9:05 AM",
        "12:00 AM",
        "12 PM",
      ]);
      expect([5, 725].map(formatClockOnAxis)).toEqual(["12:05", "12:05"]);
      expect(narrowClockOptions()).toMatchObject({ hour: "numeric", omitZeroMinute: true });
    });
  });
});

describe("Mehrzahl", () => {
  it("nimmt die Einzahl nur bei genau eins", () => {
    expect([0, 1, 2, 1001].map((n) => countOf(n, MAILS))).toEqual([
      "0 Mails",
      "1 Mail",
      "2 Mails",
      "1.001 Mails",
    ]);
  });

  it("begnügt sich mit `other`, wenn eine Form fehlt", () => {
    expect(plural(1, { other: "Mails" })).toBe("Mails");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("gliedert große Zahlen englisch", () => {
      expect(countOf(1001, { one: "message", other: "messages" })).toBe("1,001 messages");
      expect(countOf(1, { one: "message", other: "messages" })).toBe("1 message");
      const th = { one: "st", two: "nd", few: "rd", other: "th" };
      expect([1, 2, 3, 4, 12, 23].map((n) => plural(n, th, "ordinal"))).toEqual(["st", "nd", "rd", "th", "th", "rd"]);
    });
  });
});

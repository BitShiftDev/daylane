import type { EventSummary } from "./calendar-api";
import {
  DEFAULT_CALENDAR_COLOR,
  calendarColor,
  describeReminder,
  describeWhen,
  eventColors,
  isPendingInvitation,
  responseLabel,
  toCalendarEntry,
} from "./calendar-format";

function event(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "evt-1",
    calendarId: "cal-default",
    subject: "Abstimmung Projektplan",
    start: "2026-12-09T13:00:00Z",
    end: "2026-12-09T14:00:00Z",
    isAllDay: false,
    location: null,
    showAs: "busy",
    responseStatus: "organizer",
    isCancelled: false,
    isRecurring: false,
    isOnlineMeeting: false,
    isOrganizer: true,
    isPrivate: false,
    isPending: false,
    ...overrides,
  };
}

describe("calendarColor", () => {
  it("nimmt die eigene Farbe vor dem Farbnamen", () => {
    expect(calendarColor({ color: "lightGreen", hexColor: "#e07a1f" })).toBe("#e07a1f");
    expect(calendarColor({ color: "lightGreen", hexColor: null })).toBe("#3f9b5a");
  });

  it("fällt bei auto, Unbekanntem und ungültigen Farben auf die Akzentfarbe zurück", () => {
    expect(calendarColor({ color: "auto", hexColor: null })).toBe(DEFAULT_CALENDAR_COLOR);
    expect(calendarColor({ color: "maxColor", hexColor: null })).toBe(DEFAULT_CALENDAR_COLOR);
    expect(calendarColor({ color: null, hexColor: "red;background:url(x)" })).toBe(
      DEFAULT_CALENDAR_COLOR,
    );
  });
});

describe("eventColors", () => {
  it("nimmt ohne eigene Kalenderfarbe die Farben der Auswahl statt des Akzents auf Grund", () => {
    const { color, contrastColor } = eventColors(DEFAULT_CALENDAR_COLOR);
    expect(color).toContain("var(--selected-bg)");
    expect(contrastColor).toBe("var(--selected-fg)");
  });
});

describe("toCalendarEntry", () => {
  it("gibt zeitgebundene Termine in UTC weiter und mischt die Farben", () => {
    const entry = toCalendarEntry(event(), "#3b7fd4");
    expect(entry).toMatchObject({
      id: "evt-1",
      title: "Abstimmung Projektplan",
      start: "2026-12-09T13:00:00Z",
      end: "2026-12-09T14:00:00Z",
      allDay: false,
      className: "",
    });
    expect(entry.color).toContain("#3b7fd4");
    expect(entry.contrastColor).toContain("var(--text)");
  });

  it("gibt ganztägigen Terminen nur Daten, damit sie in jeder Zeitzone auf ihren Tagen liegen", () => {
    const entry = toCalendarEntry(
      event({ isAllDay: true, start: "2026-12-17T00:00:00Z", end: "2026-12-19T00:00:00Z" }),
      "#3b7fd4",
    );
    expect(entry).toMatchObject({ start: "2026-12-17", end: "2026-12-19", allDay: true });
  });

  it("kennzeichnet offene Einladungen, Absagen und freie Zeit", () => {
    const pending = toCalendarEntry(
      event({ isOrganizer: false, responseStatus: "notResponded" }),
      "#000000",
    );
    expect(pending.className).toBe("dl-pending");

    const cancelled = toCalendarEntry(event({ isCancelled: true, showAs: "free" }), "#000000");
    expect(cancelled.title).toBe("Abgesagt: Abstimmung Projektplan");
    expect(cancelled.className).toBe("dl-cancelled dl-free");

    const declined = toCalendarEntry(
      event({ isOrganizer: false, responseStatus: "declined" }),
      "#000000",
    );
    expect(declined.className).toBe("dl-declined");
  });

  it("zeigt Termine ohne Betreff mit Platzhalter", () => {
    expect(toCalendarEntry(event({ subject: "  " }), "#000000").title).toBe("(Ohne Titel)");
  });
});

describe("isPendingInvitation und responseLabel", () => {
  it("zählt nur Einladungen anderer ohne Antwort als offen", () => {
    expect(isPendingInvitation({ isOrganizer: false, responseStatus: "none" })).toBe(true);
    expect(isPendingInvitation({ isOrganizer: false, responseStatus: "accepted" })).toBe(false);
    expect(isPendingInvitation({ isOrganizer: true, responseStatus: "notResponded" })).toBe(false);
  });

  it("beschriftet Antworten", () => {
    expect(responseLabel("tentativelyAccepted")).toBe("Mit Vorbehalt");
    expect(responseLabel("notResponded")).toBe("Ausstehend");
    expect(responseLabel(null)).toBe("Ausstehend");
  });
});

describe("describeWhen", () => {
  it("zeigt Datum und Uhrzeit in der gewählten Zeitzone", () => {
    expect(describeWhen(event(), "Europe/Berlin")).toEqual({
      date: "Mittwoch, 9. Dezember 2026",
      time: "14:00–15:00 Uhr",
    });
  });

  it("rechnet die Sommerzeit mit ein", () => {
    const summer = event({ start: "2027-07-01T07:00:00Z", end: "2027-07-01T08:30:00Z" });
    expect(describeWhen(summer, "Europe/Berlin").time).toBe("09:00–10:30 Uhr");
  });

  it("zeigt einen Termin aus New York in Berliner Zeit und umgekehrt", () => {
    // In der Woche, in der nur New York schon Sommerzeit hat: 5 statt 6 Stunden Abstand.
    const call = event({ start: "2027-03-15T13:00:00Z", end: "2027-03-15T14:00:00Z" });
    expect(describeWhen(call, "America/New_York").time).toBe("09:00–10:00 Uhr");
    expect(describeWhen(call, "Europe/Berlin").time).toBe("14:00–15:00 Uhr");
  });

  it("zeigt die Nacht der Zeitumstellung mit ihrer echten Dauer", () => {
    // 28.3.2027: 1:30 Uhr bis 3:30 Uhr Ortszeit ist nur eine Stunde.
    const night = event({ start: "2027-03-28T00:30:00Z", end: "2027-03-28T01:30:00Z" });
    expect(describeWhen(night, "Europe/Berlin")).toEqual({
      date: "Sonntag, 28. März 2027",
      time: "01:30–03:30 Uhr",
    });
  });

  it("zählt ein Ende um Mitternacht zum Vortag", () => {
    const late = event({ start: "2026-12-09T21:00:00Z", end: "2026-12-09T23:00:00Z" });
    expect(describeWhen(late, "Europe/Berlin")).toEqual({
      date: "Mittwoch, 9. Dezember 2026",
      time: "22:00–00:00 Uhr",
    });
  });

  it("zeigt mehrtägige Termine mit Anfangs- und Endtag", () => {
    const night = event({ start: "2026-12-09T21:00:00Z", end: "2026-12-10T01:00:00Z" });
    const when = describeWhen(night, "Europe/Berlin");
    expect(when.time).toBe("Mehrtägig");
    expect(when.date).toContain("9. Dez.");
    expect(when.date).toContain("10. Dez.");
  });

  it("zeigt ganztägige Termine ohne Uhrzeit, mehrtägige als Spanne", () => {
    const one = event({ isAllDay: true, start: "2026-12-12T00:00:00Z", end: "2026-12-13T00:00:00Z" });
    expect(describeWhen(one)).toEqual({ date: "Samstag, 12. Dezember 2026", time: "Ganztägig" });

    const two = event({ isAllDay: true, start: "2026-12-17T00:00:00Z", end: "2026-12-19T00:00:00Z" });
    const when = describeWhen(two);
    expect(when.time).toBe("Ganztägig");
    expect(when.date).toContain("17.");
    expect(when.date).toContain("18. Dezember 2026");
    expect(when.date).not.toContain("19.");
  });
});

describe("describeReminder", () => {
  it("nennt Minuten, Stunden und Tage", () => {
    expect(describeReminder(0)).toBe("Zu Beginn");
    expect(describeReminder(15)).toBe("15 Minuten vorher");
    expect(describeReminder(60)).toBe("1 Stunde vorher");
    expect(describeReminder(120)).toBe("2 Stunden vorher");
    expect(describeReminder(1440)).toBe("1 Tag vorher");
    expect(describeReminder(90)).toBe("90 Minuten vorher");
  });
});

describe("toCalendarEntry – wartende Änderungen", () => {
  it("markiert Termine, deren Änderung noch nicht beim Anbieter ist", () => {
    expect(toCalendarEntry(event({ isPending: true }), "#3b7fd4").className).toContain("dl-saving");
    expect(toCalendarEntry(event(), "#3b7fd4").className).not.toContain("dl-saving");
  });
});

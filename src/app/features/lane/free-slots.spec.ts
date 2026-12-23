import type { EventSummary } from "../calendar/calendar-api";
import type { VisibleEvent } from "../calendar/calendar-store";
import { SlotDay, SlotRules, findSlots, offerText } from "./free-slots";
import { atMinute, clockLabel, shiftDays } from "./lane-layout";

/** Ein Dienstag. */
const TODAY = new Date(2026, 11, 22);

function event(day: number, from: number, to: number, overrides: Partial<EventSummary> = {}): VisibleEvent {
  const date = shiftDays(TODAY, day);
  return {
    color: "#3b7fd4",
    event: {
      id: `${day}-${from}`,
      calendarId: "cal",
      subject: "Termin",
      start: atMinute(date, from * 60).toISOString(),
      end: atMinute(date, to * 60).toISOString(),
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
    },
  };
}

function slots(
  events: VisibleEvent[],
  rules: Partial<SlotRules> = {},
  slips: SlotDay["slips"] = [],
) {
  const days = Array.from({ length: 8 }, (_, i) => ({
    date: shiftDays(TODAY, i),
    events,
    slips: i === 0 ? slips : [],
  }));
  return findSlots(days, {
    today: TODAY,
    earliest: 10 * 60 + 20,
    dayStart: 7 * 60,
    minMinutes: 15,
    limit: 4,
    limitToday: 3,
    ...rules,
  });
}

const brief = (found: ReturnType<typeof slots>) =>
  found.map((s) => `${s.day.getDate()}. ${clockLabel(s.start)}–${clockLabel(s.end)} ${s.context}`);

describe("findSlots", () => {
  it("nennt Lücken ab jetzt mit ihrem Anschluss und danach die nächsten Werktage", () => {
    const events = [
      event(0, 9, 9.5),
      event(0, 11, 12, { subject: "Kundentermin" }),
      event(0, 14, 15, { subject: "Planung" }),
      event(1, 9, 10),
    ];
    expect(brief(slots(events))).toEqual([
      "22. 10:30–11:00 gleich jetzt",
      "22. 12:00–14:00 nach „Kundentermin“",
      "22. 15:00–18:00 nach „Planung“",
      "23. 08:00–09:00 vor dem ersten Termin",
    ]);
  });

  it("verrät von einem Termin in einem anderen Konto nur, wo er steht", () => {
    const elsewhere = { ...event(0, 11, 12), elsewhere: "post@example.com" };
    expect(brief(slots([elsewhere]))[1]).toBe("22. 12:00–18:00 nach einem Termin in post@example.com");
  });

  it("überspringt das Wochenende und nach Feierabend den heutigen Tag", () => {
    const found = slots([], { earliest: 19 * 60 });
    expect(found.map((s) => s.day.getDate())).toEqual([23, 24, 25, 28]);
  });

  it("beachtet überlappende Termine und eingeplante Mails", () => {
    const events = [event(0, 10, 13), event(0, 11, 12)];
    const slip = { id: "m", minute: 13 * 60, from: "Ben", subject: "Plan" };
    expect(brief(slots(events, { limit: 1 }, [slip]))).toEqual([
      "22. 13:15–18:00 nach der Mail von Ben",
    ]);
  });

  it("rundet krumme Enden auf und lässt zu kurze Lücken weg", () => {
    const events = [event(0, 10, 11 + 50 / 60), event(0, 12.25, 17)];
    expect(brief(slots(events, { limit: 2, minMinutes: 30 }))).toEqual([
      "22. 17:00–18:00 nach „Termin“",
      "23. 08:00–18:00 der Tag ist noch frei",
    ]);
  });

  it("hält nur belegte Zeiten für belegt", () => {
    const events = [
      event(0, 10, 18, { isCancelled: true }),
      event(0, 10, 18, { responseStatus: "declined" }),
      event(0, 10, 18, { showAs: "free" }),
    ];
    expect(brief(slots(events, { limit: 1 }))).toEqual(["22. 10:30–18:00 gleich jetzt"]);
  });

  it("schlägt an Urlaubstagen nichts vor, an Geburtstagen schon", () => {
    const allDay = (showAs: EventSummary["showAs"], day: number) =>
      event(0, 0, 0, {
        isAllDay: true,
        showAs,
        start: `2026-12-${day}T00:00:00Z`,
        end: `2026-12-${day + 1}T00:00:00Z`,
      });
    const found = slots([allDay("oof", 22), allDay("free", 23)], { limit: 1 });
    expect(found[0].day.getDate()).toBe(23);
  });

  it("beginnt nicht vor dem eingestellten Tagesanfang", () => {
    expect(slots([], { earliest: 0, dayStart: 9 * 60, limit: 1 })[0].start).toBe(9 * 60);
  });
});

describe("offerText", () => {
  it("nennt Datum und Uhrzeit", () => {
    const found = slots([event(0, 11, 18)], { limit: 2, limitToday: 2 });
    expect(offerText(found)).toBe(
      "Mir passt es am Dienstag, 22. Dezember, um 10:30 Uhr oder am Mittwoch, 23. Dezember, um 08:00 Uhr.",
    );
    expect(offerText([])).toBeNull();
  });
});

import type { EventDetail, EventSummary } from "./calendar-api";
import type { EventEditor } from "./calendar-store";
import {
  EventFormModel,
  bodyToHtml,
  describeSeries,
  initialModel,
  nextFullHour,
  repeatOptions,
  seriesDays,
  timeError,
  toEventInput,
} from "./event-form-model";

const BERLIN = "Europe/Berlin";

function summary(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "occ-0405",
    calendarId: "cal-default",
    subject: "Jour fixe",
    start: "2027-04-05T07:00:00Z",
    end: "2027-04-05T07:30:00Z",
    isAllDay: false,
    location: "Raum Rhein",
    showAs: "busy",
    responseStatus: "organizer",
    isCancelled: false,
    isRecurring: true,
    isOnlineMeeting: false,
    isOrganizer: true,
    isPrivate: false,
    isPending: false,
    ...overrides,
  };
}

const DETAIL: EventDetail = {
  organizer: { name: "Alex Neumann", address: "alex.neumann@example.org" },
  attendees: [
    { name: "Alex Neumann", address: "Alex.Neumann@example.org", kind: "required", response: "organizer" },
    { name: "Jana Köhler", address: "jana.koehler@example.org", kind: "required", response: "accepted" },
    { name: "Berger, Anna", address: "anna.berger@example.org", kind: "optional", response: "none" },
    { name: "Raum Rhein", address: "raum.rhein@example.org", kind: "resource", response: "accepted" },
  ],
  body: { contentType: "text", content: "Agenda:\n- Budget\n\nBis dann <3" },
  ownHtml: null,
  joinUrl: null,
  categories: [],
  responseRequested: true,
  reminderMinutes: 10,
};

function edit(event: EventSummary, detail: EventDetail | null = DETAIL): EventEditor {
  return { mode: "edit", event, detail, scope: "occurrence" };
}

describe("initialModel", () => {
  it("übernimmt den aufgezogenen Zeitraum in Ortszeit", () => {
    const model = initialModel(
      {
        mode: "create",
        start: new Date("2027-04-05T07:00:00Z"),
        end: new Date("2027-04-05T08:30:00Z"),
        allDay: false,
      },
      "cal-default",
      BERLIN,
    );
    expect(model).toMatchObject({
      calendarId: "cal-default",
      allDay: false,
      startDate: "2027-04-05",
      startTime: "09:00",
      endDate: "2027-04-05",
      endTime: "10:30",
      showAs: "busy",
      reminder: "15",
      repeat: "none",
    });
  });

  it("nimmt die eingestellten Erinnerungen", () => {
    const create = (allDay: boolean): EventEditor => ({
      mode: "create",
      start: new Date("2027-04-05T07:00:00Z"),
      end: new Date("2027-04-05T08:00:00Z"),
      allDay,
    });
    const reminders = { reminder: 30, allDayReminder: null };
    expect(initialModel(create(false), "", BERLIN, reminders).reminder).toBe("30");
    expect(initialModel(create(true), "", BERLIN, reminders).reminder).toBe("none");
  });

  it("macht aus einer ganztägigen Auswahl Tage einschließlich", () => {
    const model = initialModel(
      {
        mode: "create",
        start: new Date("2027-04-04T22:00:00Z"),
        end: new Date("2027-04-06T22:00:00Z"),
        allDay: true,
      },
      "cal-default",
      BERLIN,
    );
    expect(model).toMatchObject({
      allDay: true,
      startDate: "2027-04-05",
      endDate: "2027-04-06",
      showAs: "free",
      reminder: "1440",
    });
  });

  it("liest einen Termin samt Teilnehmenden, Erinnerung und Text", () => {
    const model = initialModel(edit(summary()), "", BERLIN);
    expect(model).toMatchObject({
      subject: "Jour fixe",
      startDate: "2027-04-05",
      startTime: "09:00",
      endTime: "09:30",
      location: "Raum Rhein",
      required: "Jana Köhler <jana.koehler@example.org>",
      optional: '"Berger, Anna" <anna.berger@example.org>',
      reminder: "10",
    });
    expect(model.body).toBe("<p>Agenda:<br>- Budget</p><p>Bis dann &lt;3</p>");
  });

  it("zeigt Zeiten in der gewählten Zone, auch über die Zeitumstellung", () => {
    // 28.3.2027, 23:30 Uhr in Berlin (Sommerzeit) bis 0:30 Uhr am Folgetag.
    const late = summary({ start: "2027-03-28T21:30:00Z", end: "2027-03-28T22:30:00Z" });
    expect(initialModel(edit(late), "", BERLIN)).toMatchObject({
      startDate: "2027-03-28",
      startTime: "23:30",
      endDate: "2027-03-29",
      endTime: "00:30",
    });
    expect(initialModel(edit(late), "", "America/New_York")).toMatchObject({
      startDate: "2027-03-28",
      startTime: "17:30",
      endTime: "18:30",
    });
  });

  it("bleibt bei ganztägigen Terminen auf ihren Tagen, gleich in welcher Zone", () => {
    const offsite = summary({
      isAllDay: true,
      start: "2027-03-27T00:00:00Z",
      end: "2027-03-29T00:00:00Z",
    });
    for (const zone of [BERLIN, "America/Los_Angeles", "Pacific/Auckland"]) {
      expect(initialModel(edit(offsite, null), "", zone)).toMatchObject({
        allDay: true,
        startDate: "2027-03-27",
        endDate: "2027-03-28",
        reminder: "none",
      });
    }
  });
});

function model(overrides: Partial<EventFormModel> = {}): EventFormModel {
  return {
    ...initialModel(edit(summary()), "", BERLIN),
    ...overrides,
  };
}

describe("toEventInput", () => {
  it("schickt Ortszeit samt Zone und UTC für die lokale Kopie", () => {
    const input = toEventInput(model({ startTime: "10:00", endTime: "11:15" }), BERLIN, "edit", model().body)!;
    expect(input).toMatchObject({
      calendarId: null,
      start: "2027-04-05T10:00:00",
      end: "2027-04-05T11:15:00",
      startUtc: "2027-04-05T08:00:00Z",
      endUtc: "2027-04-05T09:15:00Z",
      timeZone: BERLIN,
      bodyHtml: null,
      reminderMinutes: 10,
      recurrence: null,
    });
    expect(input.attendees).toEqual([
      { name: "Jana Köhler", address: "jana.koehler@example.org", optional: false },
      { name: "Berger, Anna", address: "anna.berger@example.org", optional: true },
    ]);
  });

  it("rückt eine Uhrzeit in der Lücke der Sommerzeit nach hinten", () => {
    const input = toEventInput(
      model({ startDate: "2027-03-28", startTime: "02:30", endDate: "2027-03-28", endTime: "04:00" }),
      BERLIN,
      "edit",
    )!;
    expect(input.start).toBe("2027-03-28T03:30:00");
    expect(input.startUtc).toBe("2027-03-28T01:30:00Z");
    expect(input.endUtc).toBe("2027-03-28T02:00:00Z");
  });

  it("rechnet in fremden Zonen mit deren Umstellung", () => {
    const input = toEventInput(
      model({ startDate: "2027-03-15", startTime: "09:00", endDate: "2027-03-15", endTime: "09:30" }),
      "America/New_York",
      "edit",
    )!;
    expect(input.startUtc).toBe("2027-03-15T13:00:00Z");
    expect(input.timeZone).toBe("America/New_York");
  });

  it("macht das Ende ganztägiger Termine ausschließlich und ohne Zeitzone", () => {
    const input = toEventInput(
      model({ allDay: true, startDate: "2027-03-27", endDate: "2027-03-28" }),
      BERLIN,
      "create",
    )!;
    expect(input).toMatchObject({
      isAllDay: true,
      start: "2027-03-27T00:00:00",
      end: "2027-03-29T00:00:00",
      startUtc: "2027-03-27T00:00:00Z",
      endUtc: "2027-03-29T00:00:00Z",
    });
  });

  it("nimmt Wiederholung und Kalender nur beim Anlegen mit", () => {
    const repeating = model({ repeat: "weekly", repeatEnd: "until", repeatUntil: "2027-06-30", calendarId: "cal-2", body: "" });
    expect(toEventInput(repeating, BERLIN, "create")).toMatchObject({
      calendarId: "cal-2",
      recurrence: { kind: "weekly", interval: 1, weekdays: ["monday"], until: "2027-06-30", count: null },
      bodyHtml: "",
    });
    expect(toEventInput(repeating, BERLIN, "edit")).toMatchObject({ calendarId: null, recurrence: null });
  });

  it("schickt eine geänderte Beschreibung und lässt doppelte Adressen weg", () => {
    const input = toEventInput(
      model({ body: "<p>Neu</p>", optional: "jana.koehler@example.org, marek@example.org", reminder: "none" }),
      BERLIN,
      "edit",
      model().body,
    )!;
    expect(input.bodyHtml).toBe("<p>Neu</p>");
    expect(input.reminderMinutes).toBeNull();
    expect(input.attendees.map((a) => [a.address, a.optional])).toEqual([
      ["jana.koehler@example.org", false],
      ["marek@example.org", true],
    ]);
  });
});

describe("timeError", () => {
  it("erkennt ein Ende vor dem Beginn", () => {
    expect(timeError(model(), BERLIN)).toBeUndefined();
    expect(timeError(model({ endTime: "08:00" }), BERLIN)).toBe("Das Ende liegt vor dem Beginn.");
    expect(timeError(model({ endDate: "" }), BERLIN)).toBe("Bitte Datum und Uhrzeit vollständig angeben.");
    // Ganztägig: Anfangs- und Endtag dürfen gleich sein, nicht umgekehrt.
    expect(timeError(model({ allDay: true, endDate: "2027-04-05" }), BERLIN)).toBeUndefined();
    expect(timeError(model({ allDay: true, endDate: "2027-04-04" }), BERLIN)).toBeDefined();
  });
});

describe("repeatOptions und Hilfen", () => {
  it("beschreibt die Wiederholung nach dem ersten Tag", () => {
    const labels = repeatOptions("2028-02-29").map((o) => o.label);
    expect(labels).toEqual([
      "Keine",
      "Täglich",
      "Wöchentlich",
      "Monatlich am 29.",
      "Jährlich am 29. Februar",
    ]);
  });

  it("nimmt den Wochentag des ersten Termins immer in die Serie auf", () => {
    expect(seriesDays({ startDate: "2027-04-04", repeatDays: ["friday", "tuesday"] })).toEqual([
      "tuesday",
      "friday",
      "sunday",
    ]);
    // Wandert der Beginn auf einen gewählten Tag, bleibt der nur einmal.
    expect(seriesDays({ startDate: "2027-04-06", repeatDays: ["tuesday"] })).toEqual(["tuesday"]);
    expect(seriesDays({ startDate: "", repeatDays: [] })).toEqual([]);
  });

  it("beschreibt eine Serie in Worten", () => {
    const text = (overrides: Partial<EventFormModel>) => describeSeries(model(overrides));
    expect(text({ repeat: "none" })).toBeNull();
    expect(text({ repeat: "daily" })).toBe("Jeden Tag");
    expect(text({ repeat: "weekly", repeatInterval: 2, repeatDays: ["friday", "wednesday"] })).toBe(
      "Alle 2 Wochen am Montag, Mittwoch und Freitag",
    );
    expect(text({ repeat: "monthly", repeatInterval: 3, repeatEnd: "count", repeatCount: 4 })).toBe(
      "Alle 3 Monate am 5., 4 Termine",
    );
    expect(text({ repeat: "yearly", repeatEnd: "until", repeatUntil: "2030-12-31" })).toBe(
      "Jedes Jahr am 5. April, bis 31. Dezember 2030",
    );
  });

  it("zeigt im Editor den Text ohne die Einwahl", () => {
    const detail: EventDetail = {
      ...DETAIL,
      body: { contentType: "html", content: "<p>Agenda</p><div>Teams</div>" },
      ownHtml: "<p>Agenda</p>",
    };
    expect(initialModel(edit(summary({ isOnlineMeeting: true }), detail), "", BERLIN)).toMatchObject({
      body: "<p>Agenda</p>",
      online: true,
    });
  });

  it("macht Text zu sicherem HTML", () => {
    expect(bodyToHtml({ contentType: "text", content: "<b>a</b>\nb" })).toBe("<p>&lt;b&gt;a&lt;/b&gt;<br>b</p>");
    expect(bodyToHtml({ contentType: "html", content: "<p>x</p>" })).toBe("<p>x</p>");
    expect(bodyToHtml(null)).toBe("");
  });

  it("schlägt die nächste volle Stunde vor", () => {
    const next = nextFullHour(new Date(2027, 3, 5, 9, 41, 12));
    expect([next.getHours(), next.getMinutes(), next.getSeconds()]).toEqual([10, 0, 0]);
  });
});

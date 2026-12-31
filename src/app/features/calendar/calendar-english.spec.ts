import { render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
import {
  type Invitee,
  dayScale,
  describeAvailability,
  describeSpan,
  inviteeTimes,
  summarize,
} from "./attendee-times-model";
import type { BusyTime, EventDetail, EventInput, EventSummary } from "./calendar-api";
import { describeWhen, eventTitle, responseLabel } from "./calendar-format";
import { calendarHints, viewButtons } from "./calendar-hints";
import type { EventEditor } from "./calendar-store";
import { EventDetailPanel } from "./event-detail";
import { EventForm } from "./event-form";
import { type EventFormModel, describeSeries, initialModel, repeatOptions } from "./event-form-model";
import { MiniMonth, weekdayLabels } from "./mini-month";

const BERLIN = "Europe/Berlin";
/** `Intl` trennt je nach Version mit schmalen Leerzeichen. */
const plain = (text: string) => text.replace(/\s+/g, " ").trim();

const CREATE: EventEditor = {
  mode: "create",
  start: new Date("2027-04-05T07:00:00Z"),
  end: new Date("2027-04-05T08:00:00Z"),
  allDay: false,
};

function event(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "evt-1",
    calendarId: "cal",
    subject: "Weekly",
    start: "2026-12-09T13:00:00Z",
    end: "2026-12-09T14:00:00Z",
    isAllDay: false,
    location: "Room 4",
    showAs: "busy",
    responseStatus: "notResponded",
    isCancelled: false,
    isRecurring: true,
    isOnlineMeeting: true,
    isOrganizer: false,
    isPrivate: true,
    isPending: true,
    ...overrides,
  };
}

const DETAIL: EventDetail = {
  organizer: { name: null, address: null },
  attendees: [
    { name: "Marek Nowak", address: "marek@example.org", kind: "optional", response: "tentativelyAccepted" },
    { name: "Room 4", address: "room4@example.org", kind: "resource", response: "accepted" },
  ],
  body: { contentType: "text", content: "Agenda" },
  ownHtml: null,
  joinUrl: null,
  categories: [],
  responseRequested: true,
  reminderMinutes: 0,
};

const series = (overrides: Partial<EventFormModel>) =>
  describeSeries({ ...initialModel(CREATE, "cal", BERLIN), ...overrides });

describe("Kalender auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("calendars", [
        { id: "cal", name: "Work", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
        { id: "cal-2", name: "", color: "auto", hexColor: null, isDefault: false, canEdit: true, teamsMeetings: false, isLocal: false },
      ])
      .returns("pending_changes", [])
      .returns("calendar_events", { events: [], syncedFrom: "2027-01-01T00:00:00Z", syncedUntil: "2028-05-01T00:00:00Z" })
      .returns("create_event", "local:op-1");
  });

  afterEach(() => commands.clear());

  async function renderForm() {
    const result = await render(EventForm, { inputs: { editor: CREATE, timeZone: BERLIN } });
    await result.fixture.whenStable();
    result.fixture.detectChanges();
    const fill = async (label: string, value: string) => {
      const field = screen.getByLabelText<HTMLInputElement>(label);
      field.value = value;
      ["input", "change", "blur"].forEach((name) => field.dispatchEvent(new Event(name)));
      result.fixture.detectChanges();
      await result.fixture.whenStable();
    };
    return { ...result, fill };
  }

  it("legt eine Serie an, ohne deutsche Reste im Formular", async () => {
    const { container, fill } = await renderForm();
    expect(screen.getByRole("heading", { name: "New event" })).toBeTruthy();
    await fill("Title", "Weekly");
    await fill("Repeat", "weekly");
    expect(container.querySelector("#event-repeat-unit")?.textContent).toBe("week");
    await fill("Interval", "2");
    expect(container.querySelector("#event-repeat-unit")?.textContent).toBe("weeks");
    screen.getByLabelText("Friday").click();
    await fill("Series ends", "count");
    await fill("Number of occurrences", "6");
    expect(screen.getByText("Every 2 weeks on Monday and Friday, 6 occurrences")).toBeTruthy();
    await fill("Attendees", "Jana <jana@example.org>");
    expect(screen.getByText("The attendees will receive an invitation.")).toBeTruthy();
    expect(germanIn(container)).toEqual([]);

    screen.getByRole("button", { name: "Save" }).click();
    await waitFor(() => expect(commands.count("create_event")).toBe(1));
    const sent = commands.calls.find((c) => c.cmd === "create_event")!.args["event"] as EventInput;
    expect(sent.recurrence).toMatchObject({ kind: "weekly", interval: 2, weekdays: ["monday", "friday"], count: 6 });
  });

  it("meldet Fehler im Formular auf Englisch", async () => {
    const { container, fill } = await renderForm();
    await fill("End time", "08:00");
    await fill("Repeat", "daily");
    await fill("Interval", "0");
    await fill("Series ends", "until");
    await fill("Last day of the series", "2027-01-01");
    await fill("Attendees", "nobody");
    const text = container.textContent!;
    expect(text).toContain("The end is before the start.");
    expect(text).toContain("Please enter a whole number from 1 to 99.");
    expect(text).toContain("The series ends before its first event.");
    expect(text).toContain("Not a valid email address: nobody");
  });

  it("beantwortet eine Einladung zu einer Serie", async () => {
    const respond = vi.fn();
    const { container, fixture } = await render(EventDetailPanel, {
      inputs: { event: event(), detail: DETAIL, canRespond: true },
      on: { respond },
    });
    expect(screen.getByText("Invitation · Awaiting your response")).toBeTruthy();
    expect(screen.getByText("Reminder: At the start")).toBeTruthy();
    expect(screen.getByText("Rooms: Room 4")).toBeTruthy();
    screen.getByRole("button", { name: "Decline" }).click();
    fixture.detectChanges();
    expect(germanIn(container)).toEqual([]);

    const form = screen.getByRole("form", { name: "Response" });
    expect(within(form).getByLabelText("Send response to the organiser")).toBeTruthy();
    within(form).getByLabelText("Whole series").click();
    within(form).getByRole("button", { name: "Decline" }).click();
    expect(respond).toHaveBeenCalledWith(expect.objectContaining({ scope: "series", response: "decline" }));
  });

  it("fragt vor dem Löschen in ganzen Sätzen", async () => {
    const { container, fixture } = await render(EventDetailPanel, {
      inputs: { event: event({ isOrganizer: true }), detail: DETAIL, canEdit: true },
    });
    screen.getByRole("button", { name: "Delete" }).click();
    fixture.detectChanges();
    expect(plain(screen.getByRole("group", { name: "Confirm deletion" }).querySelector("p")!.textContent)).toBe(
      "Delete this event or the whole series? The attendees will be told that it’s cancelled.",
    );
    expect(germanIn(container)).toEqual([]);
  });

  it("beschreibt Serien mit Ordnungszahlen und eigener Wortstellung", () => {
    expect(series({ repeat: "daily" })).toBe("Every day");
    expect(series({ repeat: "monthly", repeatInterval: 3, repeatEnd: "count", repeatCount: 1 })).toBe(
      "Every 3 months on the 5th, 1 occurrence",
    );
    expect(series({ repeat: "yearly", repeatEnd: "until", repeatUntil: "2030-12-31" })).toBe(
      "Every year on 5 April, until 31 December 2030",
    );
    const monthly = (day: string) => repeatOptions(`2027-01-${day}`)[3].label;
    expect(["01", "02", "03", "11", "22", "31"].map(monthly)).toEqual([
      "Monthly on the 1st",
      "Monthly on the 2nd",
      "Monthly on the 3rd",
      "Monthly on the 11th",
      "Monthly on the 22nd",
      "Monthly on the 31st",
    ]);
  });

  it("nennt Zeiten der Teilnehmenden in Sätzen", () => {
    const at = (from: string, to: string) => ({ start: new Date(from), end: new Date(to) });
    const slot = at("2027-04-05T07:00:00Z", "2027-04-05T08:00:00Z");
    const person = (name: string, self = false): Invitee => ({ address: `${name}@example.org`, name, self });
    const all = (...busy: (BusyTime[] | null)[]) =>
      inviteeTimes(
        [person("You", true), person("Jana"), person("Marek")],
        ["You", "Jana", "Marek"].map((name, i) => ({ address: `${name}@example.org`, busy: busy[i] })),
        slot,
        null,
      );
    const meeting: BusyTime = { start: "2027-04-05T07:00:00Z", end: "2027-04-05T09:30:00Z", status: "busy" };
    const away: BusyTime = { start: "2027-04-04T22:00:00Z", end: "2027-04-07T10:00:00Z", status: "oof" };
    expect(summarize(all([], [], []))).toBe("Everyone is available.");
    expect(summarize(all([meeting], [], []))).toBe("You’re not available.");
    expect(summarize(all([], [meeting], [meeting]))).toBe("Jana and Marek aren’t available.");
    expect(summarize(all([meeting], [meeting], []))).toBe("2 people aren’t available.");
    expect(summarize(all([], null, null))).toBe("The provider doesn’t show the attendees’ availability.");
    const text = (busy: BusyTime) => describeAvailability(all([], [busy], [])[1], slot, BERLIN);
    expect(text(meeting)).toBe("busy 09:00–11:30");
    expect(text(away)).toBe("out of office until Wed 07/04, 12:00");
  });

  it("nennt Zustand, Knöpfe und Kürzel", () => {
    expect(eventTitle({ subject: null, isCancelled: true })).toBe("Cancelled: (No title)");
    expect(responseLabel("tentativelyAccepted")).toBe("Tentative");
    // Das Komma hinter dem Wochentag setzt nicht jede Version von `Intl`.
    expect(describeWhen(event(), BERLIN)).toEqual({
      date: expect.stringMatching(/^Wednesday,? 9 December 2026$/),
      time: "14:00–15:00",
    });
    expect(viewButtons().map((b) => [b.label, b.hint.title])).toEqual([
      ["Day", "Day view (D)"],
      ["Week", "Week view (W)"],
      ["Month", "Month view (M)"],
    ]);
    expect(calendarHints().sync.title).toBe("Sync (F9)");
  });

  describe("mit amerikanischem System", () => {
    inEnglish("en-US");

    it("nennt Uhrzeiten mit AM und PM", () => {
      const span = { start: new Date("2027-04-05T07:00:00Z"), end: new Date("2027-04-05T11:30:00Z") };
      expect(plain(describeSpan(span, BERLIN))).toBe("Mon, 4/5, 9:00 AM–1:30 PM");
      expect(dayScale(span, BERLIN).hours.map((h) => plain(h.label))).toEqual(["8 AM", "10 AM", "12 PM", "2 PM", "4 PM"]);
      expect(plain(describeWhen(event(), BERLIN).time)).toBe("2:00 PM–3:00 PM");
    });

    it("beginnt die Woche mit dem eingestellten Tag, nicht mit dem der Region", async () => {
      expect(weekdayLabels(1)).toEqual(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]);
      const { container } = await render(MiniMonth, { inputs: { anchor: new Date(2026, 11, 9), firstDay: 1 } });
      expect(screen.getByRole("heading", { name: "December 2026" })).toBeTruthy();
      expect(container.querySelector("th")?.textContent).toBe("Mo");
      expect(screen.getByRole("button", { name: "Next month" })).toBeTruthy();
      expect(screen.getByRole("button", { name: "Tuesday, December 1, 2026" })).toBeTruthy();
    });
  });
});

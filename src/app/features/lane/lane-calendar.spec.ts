import { TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, within } from "@testing-library/angular";

import { ACCOUNT, MockCommands, settingsState, status } from "../../testing/mock-commands";
import type { EventSummary } from "../calendar/calendar-api";
import { CalendarStore } from "../calendar/calendar-store";
import { MailStore } from "../mail/mail-store";
import type { CalendarView } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { LaneCalendar } from "./lane-calendar";

const local = (day: number, hour: number, minute = 0) =>
  new Date(2026, 11, day, hour, minute).toISOString();

function event(overrides: Partial<EventSummary>): EventSummary {
  return {
    id: "evt-1",
    calendarId: "cal",
    subject: "Kundentermin",
    start: local(22, 11),
    end: local(22, 12),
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

const EVENTS = [
  event({}),
  event({ id: "evt-2", subject: "Review", start: local(23, 10), end: local(23, 11) }),
  event({
    id: "evt-3",
    subject: "Messe",
    isAllDay: true,
    start: "2026-12-22T00:00:00Z",
    end: "2026-12-23T00:00:00Z",
  }),
];

describe("LaneCalendar", () => {
  let commands: MockCommands;

  beforeEach(() => {
    vi.useFakeTimers({ now: new Date(2026, 11, 22, 10, 20), toFake: ["Date"] });
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [
        { id: "cal", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
      ])
      .returns("calendar_events", {
        events: EVENTS,
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("pending_changes", [])
      .returns("mail_plans", [
        {
          messageId: "msg-1",
          folderId: "inbox-id",
          conversationId: "conv-1",
          subject: "Projektplan",
          fromName: "Anna",
          fromAddress: "anna@example.org",
          start: local(23, 14),
        },
      ])
      .returns("event_detail", {
        organizer: null,
        attendees: [],
        body: null,
        ownHtml: null,
        joinUrl: null,
        categories: [],
        responseRequested: false,
        reminderMinutes: null,
      });
  });

  afterEach(() => {
    commands.clear();
    vi.useRealTimers();
  });

  async function open(view: CalendarView = "timeGridDay") {
    commands.returns("settings", settingsState({ general: { layout: "lane" }, calendar: { view } }));
    const result = await render(LaneCalendar);
    await TestBed.inject(SettingsStore).load();
    await screen.findByRole("button", { name: /Kundentermin/ });
    return result;
  }

  const monthTitle = () => document.getElementById("lane-title")!.textContent!.trim();
  const title = () => screen.getByRole("heading", { level: 2, name: /^(Heute|Morgen|\d|\w+tag)/ });

  it("zeigt den heutigen Tag mit Terminen, ganztägigen und Jetzt-Linie", async () => {
    const { container } = await open();
    expect(title().textContent).toBe("Heute");
    expect(screen.getByRole("button", { name: /^Kundentermin, 11:00–12:00 Uhr/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Review/ })).toBeNull();
    const allDay = screen.getByRole("group", { name: "Ganztägig" });
    expect(within(allDay).getByRole("button", { name: "Messe, Ganztägig" })).toBeTruthy();
    expect(container.querySelector(".now")?.textContent?.trim()).toBe("10:20");
    expect(screen.queryByRole("button", { name: "Heute" })).toBeNull();
  });

  it("nennt bei Terminen über Mitternacht erst die sichtbare Uhrzeit, dann den Zeitraum", async () => {
    commands.returns("calendar_events", {
      events: [...EVENTS, event({ id: "evt-4", subject: "Wartung", start: local(22, 22), end: local(23, 2) })],
      syncedFrom: "2026-09-01T00:00:00Z",
      syncedUntil: "2028-01-01T00:00:00Z",
    });
    await open();
    expect(screen.getByRole("button", { name: /^Wartung, 22:00, Di\., 22\. Dez\./ })).toBeTruthy();
  });

  it("hinterlegt einen Titel neben dem Block nur, wenn die Jetzt-Linie ihn kreuzen kann", async () => {
    commands.returns("calendar_events", {
      events: [
        ...EVENTS,
        event({ id: "evt-5", subject: "Kurz", start: local(22, 9), end: new Date(2026, 11, 22, 9, 15).toISOString() }),
        event({ id: "evt-6", subject: "Später", start: local(22, 14), end: new Date(2026, 11, 22, 14, 15).toISOString() }),
      ],
      syncedFrom: "2026-09-01T00:00:00Z",
      syncedUntil: "2028-01-01T00:00:00Z",
    });
    await open();
    const crossed = (name: RegExp) =>
      screen.getByRole("button", { name }).classList.contains("under-now");
    expect(crossed(/^Kurz/)).toBe(true);
    expect(crossed(/^Später/)).toBe(false);
  });

  it("blättert, lädt den neuen Zeitraum und kehrt zu heute zurück", async () => {
    const { container, fixture } = await open();
    fireEvent.click(screen.getByRole("button", { name: "Weiter" }));
    await screen.findByRole("button", { name: /^Review/ });
    expect(title().textContent).toBe("Morgen");
    expect(container.querySelector(".now")).toBeNull();
    expect(commands.calls.filter((c) => c.cmd === "calendar_events").at(-1)?.args).toEqual({
      start: local(23, 0),
      end: local(24, 0),
    });

    fireEvent.click(screen.getByRole("button", { name: "Heute" }));
    await fixture.whenStable();
    expect(title().textContent).toBe("Heute");
    expect(document.activeElement).toBe(title());
  });

  it("stapelt in der Woche sieben Spuren und öffnet von dort einen Tag", async () => {
    const { container, fixture } = await open("timeGridWeek");
    expect(title().textContent).toBe("21.–27. Dezember");
    expect(container.querySelectorAll("app-lane-track")).toHaveLength(7);
    const wednesday = screen.getByRole("group", { name: "Mittwoch, 23. Dezember 2026" });
    expect(within(wednesday).getByRole("button", { name: /^Review/ })).toBeTruthy();
    expect(container.querySelectorAll(".now")).toHaveLength(1);

    fireEvent.click(
      within(wednesday).getByRole("button", { name: "Mi 23. Dezember 2026, öffnen" }),
    );
    await fixture.whenStable();
    expect(title().textContent).toBe("Morgen");
    expect(commands.savedSettings()?.calendar.view).toBe("timeGridDay");
  });

  it("öffnet Details und gibt den Fokus beim Schließen zurück", async () => {
    const { fixture } = await open();
    const block = screen.getByRole("button", { name: /^Kundentermin/ });
    fireEvent.click(block);
    const close = await screen.findByRole("button", { name: "Details schließen" });
    expect(block.getAttribute("aria-current")).toBe("true");
    close.focus();
    fireEvent.click(close);
    await fixture.whenStable();
    expect(document.activeElement).toBe(block);
  });

  describe("Aufziehen", () => {
    /** Spur von 7 bis 19 Uhr, 1200 px breit: 100 px je Stunde. */
    async function track() {
      const { container, fixture } = await open();
      const element = container.querySelector<HTMLElement>(".track")!;
      element.getBoundingClientRect = () => new DOMRect(0, 0, 1200, 200);
      const pointer = (type: string, clientX: number, target: Element = element, pointerType = "mouse") => {
        const init = { bubbles: true, button: 0, clientX, pointerId: 1, pointerType };
        target.dispatchEvent(new PointerEvent(type, init));
      };
      return { container, fixture, pointer };
    }

    const editor = () => TestBed.inject(CalendarStore).editor();

    it("legt im aufgezogenen Zeitraum einen Termin an", async () => {
      const { container, fixture, pointer } = await track();
      pointer("pointerdown", 700);
      pointer("pointermove", 812);
      await fixture.whenStable();
      expect(container.querySelector(".ghost")?.textContent?.trim()).toBe("14:00–15:15");
      pointer("pointerup", 812);
      expect(editor()).toEqual({
        mode: "create",
        start: new Date(2026, 11, 22, 14),
        end: new Date(2026, 11, 22, 15, 15),
        allDay: false,
      });
    });

    it("reagiert nicht auf einfachen Klick, Finger oder einen Termin", async () => {
      const { container, pointer } = await track();
      pointer("pointerdown", 700);
      pointer("pointerup", 702);
      pointer("pointerdown", 700, undefined, "touch");
      pointer("pointermove", 900, undefined, "touch");
      pointer("pointerup", 900, undefined, "touch");
      const block = container.querySelector(".block")!;
      pointer("pointerdown", 450, block);
      pointer("pointermove", 600, block);
      pointer("pointerup", 600, block);
      expect(editor()).toBeNull();
    });
  });

  it("springt zum Tag eines Termins aus einer Erinnerung", async () => {
    const { fixture } = await open();
    TestBed.inject(CalendarStore).openEvent("evt-2", local(23, 10), false);
    await fixture.whenStable();
    expect(title().textContent).toBe("Morgen");
    expect(await screen.findByRole("heading", { name: "Review" })).toBeTruthy();
    expect(TestBed.inject(CalendarStore).focusDate()).toBeNull();
  });

  it("zeigt den Monat des gezeigten Tags und öffnet von dort einen Tag", async () => {
    const { container, fixture } = await open();
    fireEvent.click(screen.getByRole("button", { name: "Monat" }));
    await fixture.whenStable();
    expect(monthTitle()).toBe("Dezember 2026");
    // Ganze Wochen: vom 30. November bis zum 3. Januar.
    expect(container.querySelectorAll("app-lane-month .day")).toHaveLength(35);
    expect(commands.calls.filter((c) => c.cmd === "calendar_events").at(-1)?.args).toEqual({
      start: new Date(2026, 10, 30).toISOString(),
      end: new Date(2027, 0, 4).toISOString(),
    });

    const wednesday = screen.getByRole("group", { name: /^Mittwoch, 23/ });
    expect(within(wednesday).getByRole("button", { name: /^Review/ })).toBeTruthy();
    expect(within(wednesday).getByRole("button", { name: /^Mail von Anna: Projektplan/ })).toBeTruthy();
    fireEvent.click(within(wednesday).getByRole("button", { name: /1 Termin, 1 eingeplante Mail, öffnen/ }));
    await fixture.whenStable();
    expect(title().textContent).toBe("Morgen");
  });

  it("blättert monatsweise, auch vom 31. in einen kürzeren Monat", async () => {
    vi.setSystemTime(new Date(2027, 0, 31, 9));
    commands.returns("calendar_events", {
      events: [
        event({
          start: new Date(2027, 0, 29, 9).toISOString(),
          end: new Date(2027, 0, 29, 10).toISOString(),
        }),
      ],
      syncedFrom: "2026-09-01T00:00:00Z",
      syncedUntil: "2028-01-01T00:00:00Z",
    });
    const { fixture } = await open("dayGridMonth");
    fireEvent.click(screen.getByRole("button", { name: "Weiter" }));
    await fixture.whenStable();
    expect(monthTitle()).toBe("Februar 2027");
  });

  it("fasst volle Tage im Monat zusammen", async () => {
    commands.returns("calendar_events", {
      events: Array.from({ length: 5 }, (_, i) =>
        event({ id: `e${i}`, subject: i === 0 ? "Kundentermin" : `Nr. ${i}`, start: local(22, 9 + i), end: local(22, 10 + i) }),
      ),
      syncedFrom: "2026-09-01T00:00:00Z",
      syncedUntil: "2028-01-01T00:00:00Z",
    });
    await open("dayGridMonth");
    const today = screen.getByRole("group", { name: /heute$/ });
    expect(within(today).getByRole("button", { name: /^3 weitere am/ })).toBeTruthy();
    expect(within(today).queryByRole("button", { name: /^Nr. 2/ })).toBeNull();
  });

  it("zeigt eingeplante Mails an ihrem Tag und öffnet sie im Bereich Mail", async () => {
    const { fixture } = await open("timeGridWeek");
    const tomorrow = screen.getByRole("group", { name: /^Mittwoch, 23/ });
    (await within(tomorrow).findByRole("button", { name: /^Mail von Anna: Projektplan/ })).click();
    await fixture.whenStable();
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
    expect(TestBed.inject(MailStore).selectedKey()).toBe("conv-1");
  });
});

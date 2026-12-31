import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
import { CalendarStore } from "../calendar/calendar-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { LaneToday } from "./lane-today";

describe("LaneToday", () => {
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
        events: [
          {
            id: "evt-1",
            calendarId: "cal",
            subject: "Kundentermin",
            start: new Date(2026, 11, 22, 11).toISOString(),
            end: new Date(2026, 11, 22, 12).toISOString(),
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
          },
        ],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("pending_changes", [])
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
    localStorage.clear();
    vi.useRealTimers();
  });

  it("zeigt den heutigen Tag und öffnet einen Termin im Kalender", async () => {
    await render(LaneToday);
    (await screen.findByRole("button", { name: /Kundentermin/ })).click();

    const range = commands.calls.find((c) => c.cmd === "calendar_events")!.args;
    expect(new Date(range["start"] as string)).toEqual(new Date(2026, 11, 22));
    expect(TestBed.inject(WorkspaceStore).area()).toBe("calendar");
    expect(TestBed.inject(CalendarStore).selectedEventId()).toBe("evt-1");
  });
});

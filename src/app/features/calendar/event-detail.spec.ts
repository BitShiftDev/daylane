import { render, screen, within } from "@testing-library/angular";

import type { EventDetail, EventSummary } from "./calendar-api";
import { EventDetailPanel, initials } from "./event-detail";

function event(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "evt-1",
    calendarId: "cal-default",
    subject: "Abstimmung Projektplan",
    start: "2026-12-09T13:00:00Z",
    end: "2026-12-09T14:00:00Z",
    isAllDay: false,
    location: "Online-Besprechung",
    showAs: "tentative",
    responseStatus: "notResponded",
    isCancelled: false,
    isRecurring: true,
    isOnlineMeeting: true,
    isOrganizer: false,
    isPrivate: false,
    ...overrides,
  };
}

const DETAIL: EventDetail = {
  organizer: { name: "Jana Köhler", address: "jana.koehler@example.org" },
  attendees: [
    { name: "Jana Köhler", address: "Jana.Koehler@example.org", kind: "required", response: "organizer" },
    { name: "Marek Nowak", address: "marek.nowak@example.org", kind: "required", response: "accepted" },
    { name: "Sophie Wagner", address: "sophie.wagner@example.org", kind: "optional", response: "tentativelyAccepted" },
    { name: "Raum Rhein", address: "raum.rhein@example.org", kind: "resource", response: "accepted" },
  ],
  body: { contentType: "text", content: "Agenda folgt." },
  joinUrl: "https://teams.example.org/l/meetup/1",
  categories: [],
  responseRequested: true,
  reminderMinutes: 15,
};

describe("EventDetailPanel", () => {
  it("zeigt Einladung, Ort, Serie, Erinnerung und Teilnehmende", async () => {
    await render(EventDetailPanel, {
      inputs: {
        event: event(),
        calendar: { id: "cal-default", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true },
        detail: DETAIL,
      },
    });

    expect(screen.getByText("Einladung · Antwort ausstehend")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Abstimmung Projektplan" })).toBeTruthy();
    expect(screen.getByText("Online-Besprechung")).toBeTruthy();
    expect(screen.getByText("Teil einer Serie")).toBeTruthy();
    expect(screen.getByText("Erinnerung 15 Minuten vorher")).toBeTruthy();
    expect(screen.getByText("Räume: Raum Rhein")).toBeTruthy();

    const people = within(screen.getByRole("list")).getAllByRole("listitem");
    expect(
      people.map((p) => [...p.children].map((c) => c.textContent?.trim()).join(" | ")),
    ).toEqual([
      "JK | Jana Köhler | Organisiert",
      "MN | Marek Nowak | Zugesagt",
      "SW | Sophie Wagner | Mit Vorbehalt · optional",
    ]);
    expect(screen.getByRole("heading", { name: "Teilnehmende (3)" })).toBeTruthy();
  });

  it("öffnet den Besprechungslink und schließt", async () => {
    const linkOpened = vi.fn();
    const closed = vi.fn();
    await render(EventDetailPanel, {
      inputs: { event: event(), detail: DETAIL },
      on: { linkOpened, closed },
    });

    screen.getByRole("button", { name: "Besprechung beitreten" }).click();
    screen.getByRole("button", { name: "Details schließen" }).click();

    expect(linkOpened).toHaveBeenCalledWith("https://teams.example.org/l/meetup/1");
    expect(closed).toHaveBeenCalled();
  });

  it("zeigt Absagen und eigene Termine ohne Teilnehmerliste", async () => {
    await render(EventDetailPanel, {
      inputs: {
        event: event({ isCancelled: true, isOrganizer: true, responseStatus: "organizer" }),
        detail: { ...DETAIL, attendees: [], joinUrl: null, reminderMinutes: null },
      },
    });

    expect(screen.getByText("Abgesagt")).toBeTruthy();
    expect(screen.queryByRole("list")).toBeNull();
    expect(screen.queryByRole("button", { name: "Besprechung beitreten" })).toBeNull();
    expect(screen.queryByText(/Erinnerung/)).toBeNull();
  });

  it("meldet einen verschwundenen Termin", async () => {
    await render(EventDetailPanel, {
      inputs: { event: event(), detailError: { kind: "notFound", message: "weg" } },
    });
    expect(screen.getByRole("alert").textContent).toContain("Diesen Termin gibt es nicht mehr.");
  });
});

describe("initials", () => {
  it("nimmt die Anfangsbuchstaben von Namen oder Adresse", () => {
    expect(initials("Jana Köhler", null)).toBe("JK");
    expect(initials(null, "marek.nowak@example.org")).toBe("MN");
    expect(initials("Timo", null)).toBe("TI");
    expect(initials(null, null)).toBe("?");
  });
});

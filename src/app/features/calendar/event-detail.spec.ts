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
    isPending: false,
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
  ownHtml: null,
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
        calendar: { id: "cal-default", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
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

describe("EventDetailPanel – Aktionen", () => {
  it("antwortet auf ein Vorkommen oder die ganze Serie, mit Kommentar", async () => {
    const respond = vi.fn();
    const { fixture } = await render(EventDetailPanel, {
      inputs: { event: event(), detail: DETAIL, canRespond: true },
      on: { respond },
    });

    screen.getByRole("button", { name: "Mit Vorbehalt" }).click();
    fixture.detectChanges();
    const form = screen.getByRole("form", { name: "Antwort" });
    expect(within(form).getByLabelText(/Antwort an Jana Köhler senden/)).toHaveProperty("checked", true);
    within(form).getByLabelText("Ganze Serie").click();
    const comment = within(form).getByLabelText("Kommentar (optional)") as HTMLTextAreaElement;
    comment.value = "  Komme später  ";
    comment.dispatchEvent(new Event("input"));
    within(form).getByRole("button", { name: "Mit Vorbehalt" }).click();
    fixture.detectChanges();

    expect(respond).toHaveBeenCalledWith({
      scope: "series",
      response: "tentativelyAccept",
      comment: "Komme später",
      sendResponse: true,
    });
    expect(screen.queryByRole("form", { name: "Antwort" })).toBeNull();
  });

  it("markiert die eigene Antwort und bietet ohne Recht keine an", async () => {
    const { rerender } = await render(EventDetailPanel, {
      inputs: { event: event({ responseStatus: "accepted" }), detail: DETAIL, canRespond: true },
    });
    expect(screen.getByRole("button", { name: "Zusagen" }).getAttribute("aria-pressed")).toBe("true");
    await rerender({ inputs: { event: event(), detail: DETAIL, canRespond: false } });
    expect(screen.queryByRole("button", { name: "Zusagen" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Bearbeiten" })).toBeNull();
  });

  it("bearbeitet einzelne Termine direkt", async () => {
    const edit = vi.fn();
    await render(EventDetailPanel, {
      inputs: { event: event({ isRecurring: false, isOrganizer: true }), canEdit: true },
      on: { edit },
    });
    screen.getByRole("button", { name: "Bearbeiten" }).click();
    expect(edit).toHaveBeenCalledWith("occurrence");
  });

  it("fragt bei Serien, was bearbeitet werden soll", async () => {
    const edit = vi.fn();
    const { fixture } = await render(EventDetailPanel, {
      inputs: { event: event({ isOrganizer: true }), canEdit: true },
      on: { edit },
    });
    screen.getByRole("button", { name: "Bearbeiten" }).click();
    fixture.detectChanges();
    expect(edit).not.toHaveBeenCalled();
    expect(screen.getByText("Diesen Termin oder die ganze Serie bearbeiten?")).toBeTruthy();
    screen.getByRole("button", { name: "Ganze Serie" }).click();
    expect(edit).toHaveBeenCalledWith("series");
  });

  it("fragt vor dem Löschen und nennt die Absage an Teilnehmende", async () => {
    const remove = vi.fn();
    const { fixture } = await render(EventDetailPanel, {
      inputs: {
        event: event({ isRecurring: false, isOrganizer: true, responseStatus: "organizer" }),
        detail: DETAIL,
        canEdit: true,
      },
      on: { remove },
    });
    screen.getByRole("button", { name: "Löschen" }).click();
    fixture.detectChanges();
    const step = screen.getByRole("group", { name: "Löschen bestätigen" });
    expect(step.textContent).toContain("Die Teilnehmenden bekommen eine Absage.");
    within(step).getByRole("button", { name: "Abbrechen" }).click();
    fixture.detectChanges();
    expect(remove).not.toHaveBeenCalled();

    screen.getByRole("button", { name: "Löschen" }).click();
    fixture.detectChanges();
    within(screen.getByRole("group", { name: "Löschen bestätigen" }))
      .getByRole("button", { name: "Löschen" })
      .click();
    expect(remove).toHaveBeenCalledWith("occurrence");
  });

  it("zeigt wartende Änderungen und Fehler der letzten Aktion", async () => {
    await render(EventDetailPanel, {
      inputs: {
        event: event({ isPending: true }),
        actionError: { kind: "invalid", message: "Nur wer eingeladen hat, kann den Termin ändern." },
      },
    });
    expect(screen.getByRole("status").textContent).toContain("Wird abgeglichen");
    expect(screen.getByRole("alert").textContent).toContain("Nur wer eingeladen hat");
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

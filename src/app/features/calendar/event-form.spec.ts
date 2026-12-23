import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor } from "@testing-library/angular";

import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
import type { CalendarSummary, EventInput, EventSummary } from "./calendar-api";
import { CalendarStore, EventEditor } from "./calendar-store";
import { EventForm } from "./event-form";

const CALENDARS: CalendarSummary[] = [
  { id: "cal-default", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true },
  { id: "cal-team", name: "Team", color: "lightGreen", hexColor: null, isDefault: false, canEdit: true },
  { id: "cal-birthdays", name: "Geburtstage", color: "auto", hexColor: null, isDefault: false, canEdit: false },
];

const CREATE: EventEditor = {
  mode: "create",
  start: new Date("2027-04-05T07:00:00Z"),
  end: new Date("2027-04-05T08:00:00Z"),
  allDay: false,
};

function occurrence(): EventSummary {
  return {
    id: "occ-0405",
    calendarId: "cal-default",
    subject: "Jour fixe",
    start: "2027-04-05T07:00:00Z",
    end: "2027-04-05T07:30:00Z",
    isAllDay: false,
    location: null,
    showAs: "busy",
    responseStatus: "organizer",
    isCancelled: false,
    isRecurring: true,
    isOnlineMeeting: false,
    isOrganizer: true,
    isPrivate: false,
    isPending: false,
  };
}

function input(label: string): HTMLInputElement {
  return screen.getByLabelText(label) as HTMLInputElement;
}

function type(element: HTMLInputElement | HTMLSelectElement, value: string): void {
  element.value = value;
  element.dispatchEvent(new Event("input"));
  element.dispatchEvent(new Event("change"));
  element.dispatchEvent(new Event("blur"));
}

describe("EventForm", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("calendars", CALENDARS)
      .returns("calendar_changes", [])
      .returns("calendar_events", { events: [], syncedFrom: "2027-01-01T00:00:00Z", syncedUntil: "2028-05-01T00:00:00Z" })
      .returns("create_event", "local:op-1")
      .returns("update_event", null);
  });

  afterEach(() => commands.clear());

  async function renderForm(editor: EventEditor) {
    const result = await render(EventForm, { inputs: { editor, timeZone: "Europe/Berlin" } });
    await result.fixture.whenStable();
    result.fixture.detectChanges();
    return result;
  }

  function sent(cmd: string): Record<string, unknown> {
    return commands.calls.find((c) => c.cmd === cmd)!.args;
  }

  it("legt einen Termin in Ortszeit an; das Ende wandert mit dem Beginn", async () => {
    const { fixture } = await renderForm(CREATE);
    expect(input("Titel")).toBe(document.activeElement);
    expect(input("Uhrzeit Beginn").value).toBe("09:00");

    type(input("Titel"), "Zahnarzt");
    type(input("Uhrzeit Beginn"), "10:30");
    fixture.detectChanges();
    await fixture.whenStable();
    expect(input("Uhrzeit Ende").value).toBe("11:30");

    type(screen.getByLabelText("Kalender") as HTMLSelectElement, "cal-team");
    type(input("Teilnehmende"), "Jana Köhler <jana.koehler@example.org>");
    fixture.detectChanges();
    expect(screen.getByText("Die Teilnehmenden bekommen eine Einladung.")).toBeTruthy();
    // Nur beschreibbare Kalender stehen zur Wahl.
    expect(screen.queryByRole("option", { name: "Geburtstage" })).toBeNull();

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();

    const event = sent("create_event")["event"] as EventInput;
    expect(event).toMatchObject({
      calendarId: "cal-team",
      subject: "Zahnarzt",
      isAllDay: false,
      start: "2027-04-05T10:30:00",
      end: "2027-04-05T11:30:00",
      startUtc: "2027-04-05T08:30:00Z",
      endUtc: "2027-04-05T09:30:00Z",
      timeZone: "Europe/Berlin",
      reminderMinutes: 15,
      recurrence: null,
    });
    expect(event.attendees).toEqual([
      { name: "Jana Köhler", address: "jana.koehler@example.org", optional: false },
    ]);
    expect(TestBed.inject(CalendarStore).editor()).toBeNull();
  });

  it("schlägt beim Eintippen von Teilnehmenden Adressen vor", async () => {
    commands
      .returns("suggest_recipients", [
        { name: "Anna Berger", address: "anna.berger@example.org", source: "contact" },
      ])
      .returns("suggest_people", []);
    await renderForm(CREATE);
    const field = input("Teilnehmende");
    field.focus();
    field.value = "ann";
    field.dispatchEvent(new Event("input"));

    (await screen.findByRole("option", { name: /Anna Berger/ })).click();

    await waitFor(() => expect(field.value).toContain("Anna Berger <anna.berger@example.org>"));
  });

  it("sendet nichts, solange das Ende vor dem Beginn liegt", async () => {
    const { fixture } = await renderForm(CREATE);
    type(input("Uhrzeit Ende"), "08:00");
    fixture.detectChanges();
    expect(screen.getByText("Das Ende liegt vor dem Beginn.")).toBeTruthy();

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect(commands.count("create_event")).toBe(0);
  });

  it("legt eine Serie mit Ende an", async () => {
    const { fixture } = await renderForm(CREATE);
    type(screen.getByLabelText("Wiederholung") as HTMLSelectElement, "weekly");
    fixture.detectChanges();
    expect(screen.getByRole("option", { name: "Wöchentlich am Montag" })).toBeTruthy();
    type(input("bis"), "2027-06-28");
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).recurrence).toEqual({
      kind: "weekly",
      interval: 1,
      until: "2027-06-28",
    });
  });

  it("zeigt die Ablehnung des Kerns und bleibt offen", async () => {
    commands.fails("create_event", { kind: "invalid", message: "Unbekannte Zeitzone." });
    const { fixture } = await renderForm(CREATE);
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(screen.getByRole("alert").textContent).toContain("Unbekannte Zeitzone.");
    expect(screen.getByRole("heading", { name: "Neuer Termin" })).toBeTruthy();
  });

  it("ändert bei einer Serie nur Uhrzeit und Dauer", async () => {
    const { fixture } = await renderForm({
      mode: "edit",
      event: occurrence(),
      detail: null,
      scope: "series",
    });
    expect(screen.getByRole("heading", { name: "Serie bearbeiten" })).toBeTruthy();
    expect(input("Beginn").disabled).toBe(true);
    expect(input("Ende").disabled).toBe(true);
    expect(screen.queryByLabelText("Wiederholung")).toBeNull();

    type(input("Uhrzeit Beginn"), "10:00");
    fixture.detectChanges();
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();

    const args = sent("update_event");
    expect(args["eventId"]).toBe("occ-0405");
    expect(args["scope"]).toBe("series");
    expect(args["event"]).toMatchObject({
      start: "2027-04-05T10:00:00",
      end: "2027-04-05T10:30:00",
      startUtc: "2027-04-05T08:00:00Z",
      bodyHtml: null,
    });
  });
});

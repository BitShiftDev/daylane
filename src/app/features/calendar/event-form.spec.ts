import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor } from "@testing-library/angular";

import { ACCOUNT, MockCommands, status } from "../../testing/mock-commands";
import { UnsavedQuestionDialog } from "../../shared/unsaved-question";
import { SessionStore } from "../account/session-store";
import type { CalendarSummary, EventInput, EventSummary } from "./calendar-api";
import { CalendarStore, EventEditor } from "./calendar-store";
import { EventForm } from "./event-form";

const CALENDARS: CalendarSummary[] = [
  { id: "cal-default", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
  { id: "cal-team", name: "Team", color: "lightGreen", hexColor: null, isDefault: false, canEdit: true, teamsMeetings: false, isLocal: false },
  { id: "cal-birthdays", name: "Geburtstage", color: "auto", hexColor: null, isDefault: false, canEdit: false, teamsMeetings: false, isLocal: false },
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
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("calendars", CALENDARS)
      .returns("pending_changes", [])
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

  it("lädt aus dem lokalen Kalender niemanden ein", async () => {
    const local = { ...CALENDARS[1], id: "local-calendar:1", name: "Lokaler Kalender", isLocal: true };
    commands.returns("calendars", [CALENDARS[0], local]);
    const { fixture } = await renderForm(CREATE);
    type(input("Titel"), "Zahnarzt");
    type(input("Teilnehmende"), "Jana Köhler <jana.koehler@example.org>");
    type(screen.getByLabelText("Kalender") as HTMLSelectElement, "local-calendar:1");
    fixture.detectChanges();
    await fixture.whenStable();
    expect(screen.queryByLabelText("Teilnehmende")).toBeNull();
    expect(screen.queryByText("Die Teilnehmenden bekommen eine Einladung.")).toBeNull();

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    const event = sent("create_event")["event"] as EventInput;
    expect(event).toMatchObject({ calendarId: "local-calendar:1", attendees: [], isOnlineMeeting: false });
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

  it("zeigt, wer Zeit hat, und übernimmt eine Zeit, die allen passt", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-04-01T08:00:00Z") });
    try {
      commands.handles("attendee_times", (args) =>
        (args["addresses"] as string[]).map((address) => ({
          address,
          busy: address.startsWith("jana")
            ? [{ start: "2027-04-05T06:00:00Z", end: "2027-04-05T08:30:00Z", status: "busy" }]
            : [],
        })),
      );
      await renderForm(CREATE);
      expect(screen.queryByText("Zeiten der Teilnehmenden")).toBeNull();

      type(input("Teilnehmende"), "Jana Köhler <jana.koehler@example.org>");

      expect(await screen.findByText("Jana Köhler hat keine Zeit.", {}, { timeout: 3000 })).toBeTruthy();
      expect(screen.getByText("beschäftigt 08:00–10:30")).toBeTruthy();
      expect(sent("attendee_times")).toMatchObject({
        addresses: [ACCOUNT.email, "jana.koehler@example.org"],
        // Ganze Tage in Berlin, damit eine andere Uhrzeit keine neue Abfrage braucht.
        start: "2027-04-04T22:00:00.000Z",
        end: "2027-04-12T22:00:00.000Z",
      });

      screen.getByRole("button", { name: "Mo., 5.4., 10:30–11:30" }).click();

      expect(await screen.findByText("Alle haben Zeit.")).toBeTruthy();
      expect([input("Uhrzeit Beginn").value, input("Uhrzeit Ende").value]).toEqual(["10:30", "11:30"]);
      expect(commands.count("attendee_times")).toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("lässt sich ohne Verbindung trotzdem speichern", async () => {
    commands.fails("attendee_times", { kind: "network", message: "offline" });
    const { fixture } = await renderForm(CREATE);
    type(input("Teilnehmende"), "jana.koehler@example.org");
    await screen.findByText(/Keine Verbindung zum Anbieter/, {}, { timeout: 3000 });

    commands.returns("attendee_times", [{ address: "jana.koehler@example.org", busy: null }]);
    screen.getByRole("button", { name: "Erneut versuchen" }).click();
    await screen.findByText("Der Anbieter zeigt von dieser Person keine Zeiten.", {}, { timeout: 3000 });

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect(commands.count("create_event")).toBe(1);
  });

  it("schlägt bei einer ganzen Serie keine anderen Tage vor", async () => {
    commands.handles("attendee_times", (args) =>
      (args["addresses"] as string[]).map((address) => ({
        address,
        busy: [{ start: "2027-04-05T07:00:00Z", end: "2027-04-05T09:00:00Z", status: "busy" }],
      })),
    );
    await renderForm({
      mode: "edit",
      event: occurrence(),
      detail: {
        organizer: null,
        attendees: [{ name: "Jana", address: "jana@example.org", kind: "required", response: "accepted" }],
        body: null,
        ownHtml: null,
        joinUrl: null,
        categories: [],
        responseRequested: true,
        reminderMinutes: null,
      },
      scope: "series",
    });
    await screen.findByText("2 Personen haben keine Zeit.", {}, { timeout: 3000 });
    expect(screen.getByText(/nicht die ganze Serie/)).toBeTruthy();
    expect(screen.queryByText("Passt besser:")).toBeNull();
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
    type(screen.getByLabelText("Serie endet") as HTMLSelectElement, "until");
    fixture.detectChanges();
    type(input("Letzter Tag der Serie"), "2027-06-28");
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).recurrence).toEqual({
      kind: "weekly",
      interval: 1,
      weekdays: ["monday"],
      until: "2027-06-28",
      count: null,
    });
  });

  it("legt eine Serie alle zwei Wochen an zwei Tagen mit fester Anzahl an", async () => {
    const { fixture } = await renderForm(CREATE);
    type(screen.getByLabelText("Wiederholung") as HTMLSelectElement, "weekly");
    fixture.detectChanges();
    type(input("Abstand"), "2");
    // Der Tag des ersten Termins gehört fest dazu.
    expect([input("Montag").checked, input("Montag").disabled]).toEqual([true, true]);
    input("Mittwoch").click();
    type(screen.getByLabelText("Serie endet") as HTMLSelectElement, "count");
    fixture.detectChanges();
    type(input("Anzahl der Termine"), "8");
    fixture.detectChanges();
    expect(screen.getByText("Alle 2 Wochen am Montag und Mittwoch, 8 Termine")).toBeTruthy();

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).recurrence).toEqual({
      kind: "weekly",
      interval: 2,
      weekdays: ["monday", "wednesday"],
      until: null,
      count: 8,
    });
  });

  it("hält ungültige Angaben zur Serie auf, aber nur solange man sie sieht", async () => {
    const { fixture } = await renderForm(CREATE);
    const repeat = screen.getByLabelText("Wiederholung") as HTMLSelectElement;
    type(repeat, "daily");
    fixture.detectChanges();
    for (const wrong of ["0", "100", "1.5", ""]) {
      type(input("Abstand"), wrong);
      fixture.detectChanges();
      expect(screen.getByText("Bitte eine ganze Zahl von 1 bis 99 angeben."), wrong).toBeTruthy();
    }
    type(input("Abstand"), "3");
    type(screen.getByLabelText("Serie endet") as HTMLSelectElement, "until");
    fixture.detectChanges();
    const missing = () => screen.getByText("Bitte den letzten Tag der Serie angeben.");
    expect(missing().hidden).toBe(true);
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(missing().hidden).toBe(false);
    expect(commands.count("create_event")).toBe(0);

    type(repeat, "none");
    fixture.detectChanges();
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).recurrence).toBeNull();
  });

  it("legt eine Teams-Besprechung an, wo der Kalender es kann", async () => {
    const { fixture } = await renderForm(CREATE);
    input("Teams-Besprechung").click();
    fixture.detectChanges();
    const calendar = screen.getByLabelText("Kalender") as HTMLSelectElement;
    type(calendar, "cal-team");
    fixture.detectChanges();
    expect(screen.queryByLabelText("Teams-Besprechung")).toBeNull();
    type(calendar, "cal-default");
    fixture.detectChanges();
    expect(input("Teams-Besprechung").checked).toBe(true);
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).isOnlineMeeting).toBe(true);
  });

  it("schickt keinen Schalter mit, den der gewählte Kalender nicht kennt", async () => {
    const { fixture } = await renderForm(CREATE);
    input("Teams-Besprechung").click();
    type(screen.getByLabelText("Kalender") as HTMLSelectElement, "cal-team");
    fixture.detectChanges();
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect((sent("create_event")["event"] as EventInput).isOnlineMeeting).toBe(false);
  });

  it("lässt Teams nur für die ganze Serie einschalten und nie ab", async () => {
    const event = occurrence();
    const { fixture } = await renderForm({ mode: "edit", event, detail: null, scope: "occurrence" });
    expect(input("Teams-Besprechung").disabled).toBe(true);
    fixture.componentRef.setInput("editor", { mode: "edit", event, detail: null, scope: "series" });
    await fixture.whenStable();
    expect(input("Teams-Besprechung").disabled).toBe(false);
    fixture.componentRef.setInput("editor", {
      mode: "edit",
      event: { ...event, isOnlineMeeting: true },
      detail: null,
      scope: "series",
    });
    await fixture.whenStable();
    const teams = input("Teams-Besprechung");
    expect([teams.checked, teams.disabled]).toEqual([true, true]);
    expect(screen.getByText(/Die Besprechung bleibt online/)).toBeTruthy();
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

  it("fragt nach, bevor Eingaben verloren gehen", async () => {
    const question = await render(UnsavedQuestionDialog);
    const store = TestBed.inject(CalendarStore);
    TestBed.tick();
    await waitFor(() => expect(TestBed.inject(SessionStore).account()).toBeTruthy());
    store.startCreate(CREATE.start, CREATE.end, false);
    const editor = store.editor()!;
    const fixture = TestBed.createComponent(EventForm);
    fixture.componentRef.setInput("editor", editor);
    fixture.componentRef.setInput("timeZone", "Europe/Berlin");
    // TestBed räumt beim Erzeugen auf; das Fenster gehört wieder dazu.
    document.body.append(question.fixture.nativeElement, fixture.nativeElement);
    await fixture.whenStable();
    type(input("Titel"), "Zahnarzt");
    await fixture.whenStable();

    input("Titel").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    (await screen.findByRole("button", { name: "Weiter bearbeiten" })).click();
    await fixture.whenStable();
    expect(store.editor()).toBe(editor);
    expect(screen.queryByRole("dialog")).toBeNull();

    // Ein Klick auf einen anderen Termin.
    store.pick("ev-2");
    expect(store.selectedEventId()).toBeNull();
    (await screen.findByRole("button", { name: "Verwerfen" })).click();
    expect(store.editor()).toBeNull();
    expect(store.selectedEventId()).toBe("ev-2");
    fixture.destroy();
  });

  it("schließt ein unverändertes Formular ohne Rückfrage", async () => {
    const { fixture } = await renderForm(CREATE);
    const store = TestBed.inject(CalendarStore);
    store.startCreate(CREATE.start, CREATE.end, false);
    fixture.componentRef.setInput("editor", store.editor());
    await fixture.whenStable();

    screen.getAllByRole("button", { name: "Abbrechen" })[0].click();

    expect(store.editor()).toBeNull();
  });

  it("zeigt nach einem Wechsel des Bereichs die Eingaben wieder", async () => {
    const { fixture } = await renderForm(CREATE);
    type(input("Titel"), "Zahnarzt");
    await fixture.whenStable();
    fixture.destroy();

    const again = TestBed.createComponent(EventForm);
    again.componentRef.setInput("editor", CREATE);
    again.componentRef.setInput("timeZone", "Europe/Berlin");
    document.body.append(again.nativeElement);
    await again.whenStable();

    expect(input("Titel").value).toBe("Zahnarzt");
    again.destroy();
  });
});

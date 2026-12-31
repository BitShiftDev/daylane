import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  MockCommands,
  contactDetail,
  contactSummary,
  conversation,
  detail,
  folder,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { EventSummary } from "../calendar/calendar-api";
import type { CalendarView } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { offerText } from "./free-slots";
import { FolderStore } from "./folder-store";
import { LaneCalendar } from "./lane-calendar";
import { clockLabel, clockValue } from "./lane-layout";
import { LaneMail } from "./lane-mail";
import { LanePeople } from "./lane-people";
import { dayTitle, weekTitle } from "./lane-title";
import { durationLabel } from "./plan-format";

/** `Intl` trennt je nach Version mit schmalen Leerzeichen. */
const plain = (text: string | null | undefined) => (text ?? "").replace(/\s+/g, " ").trim();
const TODAY = new Date(2026, 11, 22, 10, 20);
const at = (day: number, hour: number) => new Date(2026, 11, day, hour).toISOString();

const MEETING: EventSummary = {
  id: "evt-1",
  calendarId: "cal",
  subject: "Client call",
  start: at(22, 11),
  end: at(22, 12),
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
};
const mail = (id: string, name: string, subject: string, fromPerson: boolean) =>
  conversation(
    message({
      id,
      conversationId: `conv-${id}`,
      subject,
      fromName: name,
      fromAddress: `${name.toLowerCase()}@example.org`,
      fromPerson,
      preview: "Hi there",
      receivedAt: at(22, 9),
      isRead: false,
    }),
  );
const FOLDERS = [
  folder({ id: "inbox-id", name: "Inbox", role: "inbox" }),
  folder({ id: "archive-id", name: "Archive", role: "archive" }),
];

describe("Zeitspur auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;
  let plans: object[];

  beforeEach(() => {
    vi.useFakeTimers({ now: TODAY, toFake: ["Date"] });
    localStorage.clear();
    plans = [];
    const inbox = [mail("plan", "Anna", "Project plan", true), mail("bill", "Accounts", "Invoice", false)];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("settings", settingsState({ general: { layout: "lane" } }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", inbox)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("message_detail", detail({ body: { contentType: "text", content: "Hi there" } }))
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [
        { id: "cal", name: "Work", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true, isLocal: false },
      ])
      .returns("calendar_events", {
        events: [MEETING],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .handles("mail_plans", () => plans)
      .returns("plan_mail", null)
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("contact_folders", [{ id: "cf", name: null, isDefault: true, contactCount: 1 }])
      .returns("contacts", [contactSummary({ name: "Anna Smith" })])
      .returns("contact_detail", contactDetail({ name: "Anna Smith", personalNotes: null, companyName: null, department: null, jobTitle: null, officeLocation: null }))
      .returns("person_history", {
        messages: [message({ id: "m1", conversationId: "c1", subject: "Project plan", preview: "Hi there" })],
        events: [{ ...MEETING, start: at(23, 11), end: at(23, 12) }],
      });
  });

  afterEach(() => {
    commands.clear();
    vi.useRealTimers();
    localStorage.clear();
  });

  const leftovers = (container: Element) => {
    return germanIn(container);
  };

  async function openMail() {
    const result = await render(LaneMail, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    await screen.findByRole("button", { name: /^Client call/ });
    await screen.findByRole("heading", { name: "From people 1" });
    await result.fixture.whenStable();
    return result;
  }

  it("plant eine Mail in eine Lücke ein", async () => {
    const { container } = await openMail();
    expect(screen.getByRole("heading", { name: "Automated 1" })).toBeTruthy();
    expect(leftovers(container)).toEqual([]);

    container.querySelector<HTMLElement>("[data-key]")!.click();
    const slots = await screen.findByRole("list", { name: "When will you deal with this?" });
    expect(within(slots).getAllByRole("button").map((b) => [...b.querySelectorAll("b, small")].map((e) => e.textContent))).toEqual([
      ["Today, 10:30", "right now, 30 min free"],
      ["Today, 12:00", "after “Client call”, 6 hr free"],
      ["Tomorrow, 08:00", "the day is still free, 10 hr free"],
      ["Thursday, 08:00", "the day is still free, 10 hr free"],
    ]);
    expect(leftovers(container)).toEqual([]);
    within(slots).getAllByRole("button")[1].click();
    expect(await screen.findByText("“Project plan” has a slot today at 12:00")).toBeTruthy();
  });

  it("zeigt Ordner und die Auswahl", async () => {
    const { container, fixture } = await openMail();
    TestBed.inject(FolderStore).show();
    await screen.findByRole("heading", { name: "Inbox" });
    await fixture.whenStable();
    screen.getByRole("checkbox", { name: "Select: Project plan" }).click();
    await fixture.whenStable();
    const bar = screen.getByRole("group", { name: "Actions for the selection" });
    expect(within(bar).getByRole("status").textContent).toBe("1 message selected");
    expect(within(bar).getByRole("button", { name: "Clear selection" }).title).toBe("Clear selection (Esc)");
    expect(leftovers(container)).toEqual([]);
  });

  async function openCalendar(view: CalendarView) {
    plans = [
      { messageId: "plan", folderId: "inbox-id", conversationId: "c", subject: "Project plan", fromName: "Anna", fromAddress: "a@example.org", start: at(22, 15) },
    ];
    commands.returns("settings", settingsState({ general: { layout: "lane" }, calendar: { view } }));
    const result = await render(LaneCalendar);
    await TestBed.inject(SettingsStore).load();
    await screen.findByRole("button", { name: /^Client call/ });
    await screen.findByRole("button", { name: /^Message from Anna: Project plan, scheduled for/ });
    return result;
  }

  it("zeigt Tag, Woche und Monat", async () => {
    const day = await openCalendar("timeGridDay");
    expect(screen.getByRole("heading", { name: "Today" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Client call, 11:00–12:00" })).toBeTruthy();
    expect(leftovers(day.container)).toEqual([]);

    screen.getByRole("button", { name: "Week" }).click();
    await day.fixture.whenStable();
    expect(screen.getByRole("button", { name: "Tue 22, open 22 December 2026" })).toBeTruthy();
    expect(leftovers(day.container)).toEqual([]);

    screen.getByRole("button", { name: "Month" }).click();
    await day.fixture.whenStable();
    expect(
      screen.getByRole("button", { name: /^Tuesday,? 22 December 2026, today, 1 event, 1 scheduled message, open$/ }),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Wednesday,? 23 December 2026, nothing planned, open$/ })).toBeTruthy();
    expect(leftovers(day.container)).toEqual([]);
  });

  it("zeigt Personen und was mit ihnen offen ist", async () => {
    const { container, fixture } = await render(LanePeople);
    (await screen.findByRole("button", { name: /Anna Smith/ })).click();
    await screen.findByRole("heading", { name: "Coming up 1" });
    await waitFor(() => expect(screen.getByRole("heading", { name: "Open 1" })).toBeTruthy());
    await fixture.whenStable();
    expect(screen.getByText("No slot yet")).toBeTruthy();
    expect(leftovers(container)).toEqual([]);
  });

  it("schreibt den Satz mit freien Zeiten für die Mail", () => {
    const slot = (day: number, start: number) => ({ day: new Date(2026, 11, day), start, end: start + 60, context: "" });
    expect(offerText([slot(22, 630), slot(23, 480)])).toBe(
      "I’m available on Tuesday 22 December at 10:30 or on Wednesday 23 December at 08:00.",
    );
  });

  it("nennt Tage, Wochen und Dauer", () => {
    expect(dayTitle(new Date(2026, 11, 21), TODAY)).toBe("Yesterday");
    expect(plain(weekTitle(new Date(2026, 11, 21), new Date(2026, 11, 27), TODAY))).toMatch(/^21 ?– ?27 December$/);
    expect([45, 60, 135].map(durationLabel)).toEqual(["45 min", "1 hr", "2 hr 15 min"]);
  });

  describe("mit amerikanischem System", () => {
    inEnglish("en-US");

    it("zeigt Uhrzeiten mit AM und PM, füllt Zeitfelder aber mit 24 Stunden", async () => {
      expect(plain(clockLabel(13 * 60 + 5))).toBe("1:05 PM");
      expect(clockValue(13 * 60 + 5)).toBe("13:05");
      const { container } = await openCalendar("timeGridDay");
      expect(plain(container.querySelector(".sky b")?.textContent)).toBe("7 AM");
      expect(container.querySelector(".now b")?.textContent).toBe("10:20");
      expect(plain(container.querySelector("app-lane-slips b")?.textContent)).toBe("3:00 PM Anna");
    });

    it("gibt den Stunden über der Woche mehr Platz", async () => {
      const { container } = await openCalendar("timeGridWeek");
      const axis = container.querySelector(".axis.day-period");
      expect(plain(axis?.querySelector("b")?.textContent)).toBe("7 AM");
    });
  });
});

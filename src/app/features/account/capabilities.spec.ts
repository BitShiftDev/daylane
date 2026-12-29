import { ApplicationRef } from "@angular/core";
import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  LOCAL_CALENDAR_ACCOUNT,
  MAIL_ACCOUNT,
  MockCommands,
  conversation,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { CalendarStore } from "../calendar/calendar-store";
import { FreeSlots, SLOT_DAYS } from "../lane/free-slots";
import { shiftDays, startOfDay } from "../lane/lane-layout";
import { RuleEditor } from "../rules/rule-editor";
import { newDraft } from "../rules/rule-draft";
import { SettingsPage } from "../settings/settings-page";
import type { Settings } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { SignedInAccount } from "./account-api";
import { CalendarAccount } from "./own-account";
import { SessionStore } from "./session-store";

/** Was es ohne Kalender und Kontakte nicht zu fragen gibt. */
const ELSEWHERE = [
  "sync_calendar",
  "calendars",
  "calendar_events",
  "sync_contacts",
  "contact_folders",
  "contacts",
  "auto_reply",
];

describe("Konto, das nur Mail hat", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("arrived_state", { since: null, groups: [], doneFolders: [] })
      .returns("mail_plans", [])
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  function has(accounts: SignedInAccount[], general: Partial<Settings["general"]> = {}): void {
    commands
      .returns("auth_status", status({ accounts }))
      .returns("settings", settingsState({ general }));
  }

  /** Lädt wie die App Einstellungen und Konten. */
  async function start(): Promise<void> {
    await TestBed.inject(SettingsStore).load();
    TestBed.inject(SessionStore);
    await TestBed.inject(ApplicationRef).whenStable();
  }

  function asked(): string[] {
    return commands.calls
      .filter((c) => c.accountId === MAIL_ACCOUNT.id && ELSEWHERE.includes(c.cmd))
      .map((c) => c.cmd);
  }

  it("zeigt nur Mail und Einstellungen, auch wenn zuletzt der Kalender offen war", async () => {
    has([MAIL_ACCOUNT], { layout: "classic", lastArea: "calendar" });
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await start();

    expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");
    expect(screen.queryByRole("button", { name: "Kalender" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Kontakte" })).toBeNull();

    // Auch über ein Kürzel oder einen Klick auf eine Meldung geht er nicht auf.
    TestBed.inject(WorkspaceStore).select("contacts");
    await fixture.whenStable();
    expect(screen.getByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(asked()).toEqual([]);
  });

  it("zeigt mit einem lokalen Kalender auch den Bereich Kalender, aber keine Kontakte", async () => {
    has([LOCAL_CALENDAR_ACCOUNT], { layout: "classic" });
    await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    await start();

    expect(await screen.findByRole("button", { name: "Kalender" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Kontakte" })).toBeNull();
    expect(TestBed.inject(CalendarAccount).account()?.id).toBe(MAIL_ACCOUNT.id);
  });

  it("bringt den Kalender zurück, sobald ein Konto mit Kalender zu sehen ist", async () => {
    has([ACCOUNT, MAIL_ACCOUNT], { lastArea: "calendar", lastAccount: MAIL_ACCOUNT.id });
    await start();
    const workspace = TestBed.inject(WorkspaceStore);
    expect(workspace.area()).toBe("mail");
    TestBed.inject(SessionStore).show(ACCOUNT.id);
    expect(workspace.area()).toBe("calendar");
  });

  it("nimmt unter „Alle Konten“ für Termine das Konto, das einen Kalender hat", async () => {
    has([ACCOUNT, MAIL_ACCOUNT], { allAccounts: true, lastAccount: MAIL_ACCOUNT.id });
    await start();
    expect(TestBed.inject(SessionStore).shownIds()).toEqual([ACCOUNT.id, MAIL_ACCOUNT.id]);

    const calendar = TestBed.inject(CalendarAccount);
    expect(calendar.shownIds()).toEqual([ACCOUNT.id]);
    expect(calendar.account()?.id).toBe(ACCOUNT.id);
    expect(calendar.requireAccountId()).toBe(ACCOUNT.id);
  });

  it("schlägt ohne Kalender trotzdem freie Zeiten vor", async () => {
    has([MAIL_ACCOUNT]);
    await start();
    const slots = TestBed.inject(FreeSlots);
    expect(slots.ready()).toBe(false);
    const today = startOfDay(new Date());
    TestBed.inject(CalendarStore).setRange({
      start: today,
      end: shiftDays(today, SLOT_DAYS),
      title: "",
      anchor: today,
    });
    await waitFor(() => expect(slots.ready()).toBe(true));
    expect(asked()).toEqual([]);
  });

  it("lässt in den Einstellungen weg, was es nicht gibt", async () => {
    has([MAIL_ACCOUNT]);
    const { fixture } = await render(SettingsPage);
    await start();
    TestBed.inject(WorkspaceStore).openSettings("settings-absence");
    await fixture.whenStable();

    const sections = within(screen.getByRole("navigation")).getAllByRole("button");
    expect(sections.map((b) => b.textContent.trim())).toEqual([
      "Konten",
      "Allgemein",
      "Farben",
      "Mail",
      "Regeln",
      "Benachrichtigungen",
      "Hintergrund",
    ]);
    expect(sections[0].getAttribute("aria-current")).toBe("page");
    expect(asked()).toEqual([]);
  });

  it("bietet Regeln ohne Kategorien und Kontakte an", async () => {
    has([MAIL_ACCOUNT]);
    await render(RuleEditor, { inputs: { initial: newDraft(), folders: FOLDERS } });
    await start();
    expect(screen.queryByLabelText("Kategorie")).toBeNull();
    const fields = [...document.querySelectorAll("app-rule-conditions option")];
    expect(fields.map((o) => (o as HTMLOptionElement).value)).toContain("from");
    expect(fields.map((o) => (o as HTMLOptionElement).value)).not.toContain("contact");
  });
});

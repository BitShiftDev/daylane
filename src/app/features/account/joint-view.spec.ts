import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  FOLDERS,
  MAILBOX,
  MockCommands,
  OTHER_ACCOUNT as OTHER,
  contactDetail,
  contactSummary,
  conversation,
  folder,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { AutoReplyNote } from "../auto-reply/auto-reply-note";
import type { CalendarSummary, EventInput, EventSummary } from "../calendar/calendar-api";
import { CalendarStore } from "../calendar/calendar-store";
import type { ContactInput } from "../contacts/contacts-api";
import { ContactsStore } from "../contacts/contacts-store";
import { ArrivedStore } from "../lane/arrived-store";
import { FreeSlots, SLOT_DAYS } from "../lane/free-slots";
import { atMinute, shiftDays, startOfDay } from "../lane/lane-layout";
import { LaneFinder } from "../lane/lane-finder";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailStore } from "../mail/mail-store";
import { SettingsStore } from "../settings/settings-store";
import { NotificationRouter } from "../workspace/notification-router";
import { AccountOverview } from "./account-overview";
import { AccountSwitcher } from "./account-switcher";
import { SessionStore } from "./session-store";

/** Beide Konten haben alles unter denselben IDs, wie ein Postfach, das über zwei Konten läuft. */
const TWINS = [
  message({ subject: "Aus dem ersten" }),
  message({ subject: "Aus dem zweiten", accountId: OTHER.id }),
];
const CALENDAR: CalendarSummary = {
  id: "cal",
  name: "Kalender",
  color: "auto",
  hexColor: null,
  isDefault: true,
  canEdit: true,
  teamsMeetings: false, isLocal: false,
};
const DETAIL = {
  organizer: null,
  attendees: [],
  body: null,
  ownHtml: null,
  joinUrl: null,
  categories: [],
  responseRequested: false,
  reminderMinutes: null,
};

function event(overrides: Partial<EventSummary> = {}): EventSummary {
  return {
    id: "evt",
    calendarId: "cal",
    subject: "Planung",
    start: "2026-12-09T13:00:00Z",
    end: "2026-12-09T14:00:00Z",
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

const eventsOf = (...events: EventSummary[]) => ({
  events,
  syncedFrom: "2026-09-01T00:00:00Z",
  syncedUntil: "2028-01-01T00:00:00Z",
});

describe("Alle Konten", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER, MAILBOX] }))
      .returns("settings", settingsState({ general: { allAccounts: true } }))
      .returns("mail_folders", FOLDERS)
      .returns("joint_conversations", TWINS.map((m) => conversation(m)))
      .returns("folder_conversations", [conversation()])
      .returns("conversation_messages", [message()])
      .returns("pending_changes", [])
      .returns("outbox_items", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", senders: [], doneFolderId: null })
      .returns("apply_mail_action", 1)
      .returns("calendars", [CALENDAR])
      .perAccount("calendar_events", {
        [ACCOUNT.id]: eventsOf(event()),
        [OTHER.id]: eventsOf(event({ subject: "Zahnarzt", start: "2026-12-09T08:00:00Z" })),
      })
      .returns("event_detail", DETAIL)
      .returns("contact_folders", CONTACT_FOLDERS)
      .perAccount("contacts", {
        [ACCOUNT.id]: [contactSummary(), contactSummary({ id: "ct-z", name: "Zoe Zander" })],
        [OTHER.id]: [contactSummary({ name: "Mia Mai", email: "mia@example.com" })],
      })
      .handles("contact_detail", (_, accountId) =>
        contactDetail({ displayName: accountId === ACCOUNT.id ? "Anna Berger" : "Mia Mai" }),
      );
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  /** Im Programm sind die Einstellungen immer schon gelesen. */
  const settle = async () => {
    if (commands.count("settings") === 0) {
      await TestBed.inject(SettingsStore).load();
    }
    await TestBed.inject(ApplicationRef).whenStable();
  };
  const callsOf = (cmd: string) =>
    commands.calls.filter((c) => c.cmd === cmd).map(({ accountId, args }) => ({ accountId, args }));
  const accountsOf = (cmd: string) => callsOf(cmd).map((c) => c.accountId);

  describe("im Umschalter", () => {
    beforeEach(() => commands.returns("settings", settingsState()));

    it("stehen über den Konten, mit dem Ungelesenen aller, die dazugehören", async () => {
      const { fixture } = await render(AccountSwitcher);
      const session = TestBed.inject(SessionStore);
      await waitFor(() => expect(TestBed.inject(AccountOverview).unread(OTHER.id)).toBe(2));
      screen.getByRole("button", { name: /^Konto wechseln/ }).click();
      await fixture.whenStable();

      const item = screen.getByRole("menuitem", { name: /Alle Konten/ });
      // Das geteilte Postfach zählt erst mit, wenn es eingeschaltet ist.
      expect(item.textContent).toContain("4 ungelesen");
      item.click();
      await fixture.whenStable();

      expect(session.joint()).toBe(true);
      expect(session.shownIds()).toEqual([ACCOUNT.id, OTHER.id]);
      expect(commands.savedSettings()?.general.allAccounts).toBe(true);
      expect(screen.getByRole("button", { name: /gezeigt werden alle Konten/ })).toBeTruthy();

      session.show(OTHER.id);
      expect(session.shownIds()).toEqual([OTHER.id]);
      expect(session.joint()).toBe(false);
    });

    it("fehlen, solange es neben dem einen Konto nur sein geteiltes Postfach gibt", async () => {
      commands.returns("auth_status", status({ accounts: [ACCOUNT, MAILBOX] }));
      const { fixture } = await render(AccountSwitcher);
      await waitFor(() => screen.getByRole("button", { name: /^Konto wechseln/ }).click());
      await fixture.whenStable();
      expect(screen.queryByRole("menuitem", { name: /Alle Konten/ })).toBeNull();
    });
  });

  it("zeigt geteilte Postfächer erst, wenn sie eingeschaltet sind", async () => {
    const joined = { ...MAILBOX, mailbox: { ...MAILBOX.mailbox!, joint: true } };
    commands.returns("auth_status", status({ accounts: [ACCOUNT, OTHER, joined] }));
    const session = TestBed.inject(SessionStore);
    await settle();
    expect(session.shownIds()).toEqual([ACCOUNT.id, MAILBOX.id, OTHER.id]);
    // Kalender und Kontakte hat es keine.
    TestBed.inject(CalendarStore);
    await settle();
    expect(accountsOf("calendars")).toEqual([ACCOUNT.id, OTHER.id]);
  });

  it("zeigt nach dem Abmelden des vorletzten wieder das eine Konto", async () => {
    const mail = TestBed.inject(MailStore);
    const session = TestBed.inject(SessionStore);
    await settle();
    commands
      .returns("sign_out", null)
      .returns("auth_status", status({ accounts: [OTHER] }));
    await session.signOut(ACCOUNT.id);
    await settle();
    expect(session.joint()).toBe(false);
    expect(session.account()).toEqual(OTHER);
    expect(mail.selectedFolder()?.id).toBe("inbox-id");
  });

  describe("bei Mails", () => {
    it("hält Mails mit derselben ID auseinander und öffnet die richtige", async () => {
      const mail = TestBed.inject(MailStore);
      const actions = TestBed.inject(MailActionsStore);
      await settle();
      const entries = mail.listEntries()!;
      expect(entries.map((e) => e.latest.subject)).toEqual(["Aus dem ersten", "Aus dem zweiten"]);
      expect(new Set(entries.map((e) => e.key)).size).toBe(2);
      expect(mail.selectedFolder()?.unreadCount).toBe(4);

      actions.open(entries[1].key);
      await settle();
      expect(mail.selectedEntry()?.latest.subject).toBe("Aus dem zweiten");
      // Gelesen ist sie damit nur in ihrem Konto.
      expect(callsOf("apply_mail_action")).toMatchObject([
        { accountId: OTHER.id, args: { messageIds: ["msg-1"], action: { action: "markRead" } } },
      ]);
    });

    it("schickt eine Aktion für mehrere Zeilen an jedes Konto einzeln", async () => {
      commands.perAccount("mail_folders", {
        [ACCOUNT.id]: FOLDERS,
        [OTHER.id]: [folder({ id: "inbox-2" }), folder({ id: "archive-2", role: "archive" })],
        [MAILBOX.id]: [],
      });
      commands.returns("joint_conversations", [
        conversation(TWINS[0]),
        conversation({ ...TWINS[1], folderId: "inbox-2" }),
      ]);
      const mail = TestBed.inject(MailStore);
      await settle();
      await TestBed.inject(MailActionsStore).applyTo(mail.listEntries()!, { action: "archive" });

      expect(callsOf("apply_mail_action")).toMatchObject([
        { accountId: ACCOUNT.id, args: { folderId: "inbox-id", messageIds: ["msg-1"] } },
        { accountId: OTHER.id, args: { folderId: "inbox-2", messageIds: ["msg-1"] } },
      ]);
    });

    it("fragt bei jedem Konto, ab wann etwas angekommen ist", async () => {
      commands.perAccount("arrived_state", {
        [ACCOUNT.id]: { since: "2026-12-10T00:00:00Z", senders: [], doneFolderId: null },
        [OTHER.id]: { since: "2026-12-01T00:00:00Z", senders: [], doneFolderId: null },
      });
      const arrived = TestBed.inject(ArrivedStore);
      await settle();
      await waitFor(() => expect(arrived.entries()).not.toBeNull());
      expect(arrived.entries()!.map((e) => e.latest.accountId)).toEqual([OTHER.id]);
    });

    it("wartet beim ersten Abruf auf jedes Konto", async () => {
      let answer!: () => void;
      const summary = { foldersChanged: 0, messagesChanged: 0 };
      commands.handles("sync_mail", (_, accountId) =>
        accountId === ACCOUNT.id
          ? summary
          : new Promise((resolve) => (answer = () => resolve(summary))),
      );
      const mail = TestBed.inject(MailStore);
      await settle();
      const sync = mail.syncAll();
      expect(mail.syncState()).toBe("loading");
      await waitFor(() => expect(mail.lastSync()).not.toBeNull());
      await settle();
      expect(mail.syncState()).toBe("loading");

      answer();
      await sync;
      await settle();
      expect(mail.syncState()).toBe("known");
    });

    it("bleibt nach einer Meldung bei allen Konten, für andere Ordner beim einen", async () => {
      commands.returns("sync_folder", 0);
      const session = TestBed.inject(SessionStore);
      const router = TestBed.inject(NotificationRouter);
      const mail = TestBed.inject(MailStore);
      await settle();
      router.open(
        { kind: "message", folderId: "inbox-id", messageId: "msg-1", conversationId: "conv-1" },
        OTHER.id,
      );
      await settle();
      expect(session.joint()).toBe(true);
      expect(mail.selectedEntry()?.latest.accountId).toBe(OTHER.id);

      router.open({ kind: "folder", folderId: "news-id" }, OTHER.id);
      await settle();
      expect(session.account()).toEqual(OTHER);
      expect(session.joint()).toBe(false);
      expect(mail.selectedFolderId()).toBe("news-id");
    });
  });

  describe("im Kalender", () => {
    const range = (start: Date, end: Date) => ({ start, end, title: "", anchor: start });
    const WEEK = range(new Date("2026-12-07T00:00:00Z"), new Date("2026-12-14T00:00:00Z"));

    async function store() {
      const calendar = TestBed.inject(CalendarStore);
      await settle();
      calendar.setRange(WEEK);
      await settle();
      return calendar;
    }

    it("stehen die Termine zusammen, und eine Änderung geht an ihr Konto", async () => {
      commands.returns("delete_event", null);
      const calendar = await store();
      const dentist = calendar.visibleEvents().find((e) => e.event.subject === "Zahnarzt")!;
      expect(calendar.visibleEvents()).toHaveLength(2);
      expect(dentist.account).toBe(OTHER.email);

      calendar.select(dentist.event.id);
      await settle();
      expect(calendar.selectedEvent()?.subject).toBe("Zahnarzt");
      expect(calendar.selectedCalendar()?.accountId).toBe(OTHER.id);
      expect(callsOf("event_detail").at(-1)).toEqual({
        accountId: OTHER.id,
        args: { eventId: "evt" },
      });

      await calendar.deleteEvent(dentist.event.id, "occurrence");
      expect(callsOf("delete_event")).toEqual([
        { accountId: OTHER.id, args: { eventId: "evt", scope: "occurrence" } },
      ]);
      expect(calendar.selectedEventId()).toBeNull();
      await settle();
    });

    it("entsteht ein Termin im Konto seines Kalenders", async () => {
      commands.returns("create_event", "neu");
      const calendar = await store();
      const target = calendar.editableCalendars().find((c) => c.accountId === OTHER.id)!;
      await calendar.createEvent({ calendarId: target.id, subject: "Neu" } as EventInput);
      expect(callsOf("create_event")).toMatchObject([
        { accountId: OTHER.id, args: { event: { calendarId: "cal" } } },
      ]);
      await settle();
    });

    it("bleibt ein offenes Formular liegen, während man ein Konto für sich ansieht", async () => {
      const calendar = await store();
      const session = TestBed.inject(SessionStore);
      calendar.startCreate(WEEK.start, WEEK.end, false);
      session.show(OTHER.id);
      await settle();
      expect(calendar.editor()).toBeNull();
      session.showAll();
      await settle();
      expect(calendar.editor()?.mode).toBe("create");
    });

    it("nennt freie Zeiten auch dann richtig, wenn nur ein Konto zu sehen ist", async () => {
      const today = startOfDay(new Date());
      // Den ganzen Zeitraum über ist im anderen Konto alles belegt.
      const busy = event({
        start: today.toISOString(),
        end: shiftDays(today, SLOT_DAYS).toISOString(),
      });
      commands
        .returns("settings", settingsState())
        .perAccount("calendar_events", { [ACCOUNT.id]: eventsOf(), [OTHER.id]: eventsOf(busy) });
      const calendar = TestBed.inject(CalendarStore);
      const slots = TestBed.inject(FreeSlots);
      await settle();
      calendar.setRange(range(today, atMinute(shiftDays(today, SLOT_DAYS), 0)));
      await waitFor(() => expect(slots.ready()).toBe(true));
      expect(calendar.visibleEvents()).toEqual([]);
      expect(slots.suggestionsFor("msg-1")).toEqual([]);
    });
  });

  describe("bei Kontakten", () => {
    it("steht eine Liste nach Namen, und der gewählte kommt aus seinem Konto", async () => {
      commands.returns("delete_contact", null);
      const contacts = TestBed.inject(ContactsStore);
      await settle();
      expect(contacts.list()?.map((c) => c.name)).toEqual(["Anna Berger", "Mia Mai", "Zoe Zander"]);

      contacts.select(contacts.list()![1].id);
      await settle();
      expect(contacts.detail.value()?.displayName).toBe("Mia Mai");
      await contacts.deleteContact(contacts.detail.value()!.id);
      expect(callsOf("delete_contact")).toEqual([
        { accountId: OTHER.id, args: { contactId: "ct-anna" } },
      ]);
      await settle();
    });

    it("zeigt ein Ordner nur sein Konto, und ein neuer Kontakt landet dort", async () => {
      commands.returns("create_contact", "neu");
      const contacts = TestBed.inject(ContactsStore);
      await settle();
      const home = contacts.folders.value()!.find((f) => f.accountId === OTHER.id && f.isDefault)!;
      contacts.selectFolder(home.id);
      await settle();
      expect(callsOf("contacts").at(-1)).toMatchObject({
        accountId: OTHER.id,
        args: { folderId: "cf-default" },
      });

      contacts.startCreate();
      const editor = contacts.editor();
      expect(editor?.mode === "create" && editor.folderId).toBe(home.id);
      await contacts.createContact({ folderId: home.id } as ContactInput);
      // Den Standardordner nennt der Kern nicht beim Namen.
      expect(callsOf("create_contact")).toMatchObject([
        { accountId: OTHER.id, args: { contact: { folderId: null } } },
      ]);
      await settle();
    });
  });

  it("findet im Suchfeld in jedem Konto und zeigt einen Ordner bei seinem", async () => {
    commands
      .returns("sync_folder", 0)
      .returns("suggest_recipients", [
        { name: "Anna Berger", address: "anna.berger@example.org", source: "contact" },
      ])
      .handles("search_messages", (_, accountId) => TWINS.filter((m) => m.accountId === accountId));
    const { fixture } = await render(LaneFinder);
    await settle();
    await waitFor(() => expect(TestBed.inject(MailStore).folders.hasValue()).toBe(true));
    const field = screen.getByRole<HTMLInputElement>("combobox");
    const type = async (text: string) => {
      field.focus();
      field.value = text;
      field.dispatchEvent(new Event("input", { bubbles: true }));
      await fixture.whenStable();
    };
    await type("dem");
    const mails = within(await screen.findByRole("group", { name: "Mails" }));
    expect(mails.getByRole("option", { name: new RegExp(`Konto ${ACCOUNT.email}$`) })).toBeTruthy();
    expect(mails.getByRole("option", { name: new RegExp(`Konto ${OTHER.email}$`) })).toBeTruthy();
    // Wer in beiden Konten steht, ist trotzdem nur eine Person.
    const people = within(screen.getByRole("group", { name: "Personen" }));
    expect(people.getAllByRole("option")).toHaveLength(1);

    await type("newsletter");
    screen.getByRole("option", { name: new RegExp(`^Newsletter.*${OTHER.email}$`) }).click();
    await fixture.whenStable();
    expect(TestBed.inject(SessionStore).account()).toEqual(OTHER);
    expect(TestBed.inject(MailStore).selectedFolderId()).toBe("news-id");
  });

  it("nennt jede Abwesenheitsnotiz mit ihrem Konto und schaltet nur sie aus", async () => {
    const note = {
      mode: "always",
      start: null,
      end: null,
      internalMessage: "",
      externalMessage: "",
      externalAudience: "all",
    };
    commands
      .returns(
        "settings",
        settingsState({
          general: { allAccounts: true },
          mail: { autoReplyAccounts: [ACCOUNT.id, OTHER.id] },
        }),
      )
      .returns("auto_reply", note)
      .handles("save_auto_reply", (args) => args["reply"]);
    const { fixture } = await render(AutoReplyNote);
    await settle();
    await waitFor(() => expect(screen.getAllByRole("group")).toHaveLength(2));
    const second = screen.getByText(OTHER.email).closest<HTMLElement>('[role="group"]')!;
    within(second).getByRole("button", { name: "Ausschalten" }).click();
    await waitFor(() => expect(screen.getAllByRole("group")).toHaveLength(1));
    await fixture.whenStable();
    expect(accountsOf("save_auto_reply")).toEqual([OTHER.id]);
  });

  it("gilt mit nur einem Konto nicht, auch wenn der Schalter noch steht", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    const session = TestBed.inject(SessionStore);
    await settle();
    expect(TestBed.inject(SettingsStore).settings().general.allAccounts).toBe(true);
    expect(session.joint()).toBe(false);
    expect(session.keyOf(ACCOUNT.id, "x")).toBe("x");
    expect(session.resolve("x")).toEqual({ accountId: ACCOUNT.id, id: "x" });
  });
});

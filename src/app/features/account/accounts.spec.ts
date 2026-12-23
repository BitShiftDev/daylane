import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  message,
  status,
} from "../../testing/mock-commands";
import {
  CALENDAR_CHANGES_EVENT,
  CALENDAR_SYNCED_EVENT,
  CALENDAR_SYNC_FAILED_EVENT,
  CalendarStore,
} from "../calendar/calendar-store";
import {
  CONTACTS_SYNCED_EVENT,
  CONTACTS_SYNC_FAILED_EVENT,
  CONTACT_CHANGES_EVENT,
  ContactsStore,
} from "../contacts/contacts-store";
import { MailUndo } from "../lane/mail-undo";
import { ComposeStore } from "../mail/compose-store";
import { FolderChanges } from "../mail/folder-changes";
import { MailActionsStore } from "../mail/mail-actions-store";
import {
  MAIL_CHANGES_EVENT,
  MAIL_SYNCED_EVENT,
  MAIL_SYNC_FAILED_EVENT,
  MailStore,
} from "../mail/mail-store";
import { OUTBOX_CHANGED_EVENT, OutboxStore } from "../mail/outbox-store";
import { RuleJobStore } from "../rules/rule-job-store";
import { RULE_JOB_EVENT } from "../rules/rules-api";
import { RulesStore } from "../rules/rules-store";
import { NOTIFICATION_OPENED_EVENT, NotificationRouter } from "../workspace/notification-router";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { Account } from "./account-api";
import { SessionStore } from "./session-store";

const OTHER: Account = { id: "user-2", email: "post@example.com", displayName: null };

const RULE = { id: "r-1", name: "Regel", enabled: true, definition: null, problem: null };

/**
 * Der Rust-Kern hält mehrere Konten; die Oberfläche zeigt eines davon. Hier
 * steht, dass nichts vom einen beim anderen ankommt.
 */
describe("Mehrere Konten", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("mail_changes", [])
      .returns("outbox_items", [])
      .returns("mail_plans", [])
      .returns("calendars", [])
      .returns("calendar_changes", [])
      .returns("contact_folders", [])
      .returns("contacts", [])
      .returns("contact_changes", []);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  const settle = () => TestBed.inject(ApplicationRef).whenStable();
  const accountsOf = (cmd: string) =>
    commands.calls.filter((c) => c.cmd === cmd).map((c) => c.accountId);

  /** Ab jetzt zeigt die Oberfläche das andere Konto. */
  async function switchAccount(): Promise<void> {
    commands.returns("auth_status", status({ accounts: [OTHER, ACCOUNT] }));
    const session = TestBed.inject(SessionStore);
    session.status.reload();
    await vi.waitFor(() => expect(session.account()).toEqual(OTHER));
  }

  it("zeigt das zuerst angemeldete und fragt nur nach ihm", async () => {
    TestBed.inject(MailStore);
    await settle();

    expect(TestBed.inject(SessionStore).account()).toEqual(ACCOUNT);
    expect(new Set(accountsOf("mail_folders"))).toEqual(new Set([ACCOUNT.id]));
    expect(new Set(accountsOf("folder_conversations"))).toEqual(new Set([ACCOUNT.id]));
  });

  it("überhört Ereignisse eines anderen Kontos", async () => {
    const mail = TestBed.inject(MailStore);
    const calendar = TestBed.inject(CalendarStore);
    const contacts = TestBed.inject(ContactsStore);
    const jobs = TestBed.inject(RuleJobStore);
    TestBed.inject(MailActionsStore);
    TestBed.inject(OutboxStore);
    TestBed.inject(NotificationRouter);
    const workspace = TestBed.inject(WorkspaceStore);
    workspace.select("contacts");
    await settle();
    const before = commands.calls.length;

    const expired = { kind: "reauthRequired", message: "abgelaufen" };
    const events: [string, object][] = [
      [MAIL_SYNCED_EVENT, { foldersChanged: 1, messagesChanged: 1 }],
      [MAIL_SYNC_FAILED_EVENT, expired],
      [MAIL_CHANGES_EVENT, {}],
      [OUTBOX_CHANGED_EVENT, {}],
      [CALENDAR_SYNCED_EVENT, { calendarsChanged: 1, eventsChanged: 1 }],
      [CALENDAR_SYNC_FAILED_EVENT, expired],
      [CALENDAR_CHANGES_EVENT, {}],
      [CONTACTS_SYNCED_EVENT, { foldersChanged: 1, contactsChanged: 1 }],
      [CONTACTS_SYNC_FAILED_EVENT, expired],
      [CONTACT_CHANGES_EVENT, { created: [] }],
      [RULE_JOB_EVENT, { runId: "run-1", kind: "sort", status: "running" }],
      [NOTIFICATION_OPENED_EVENT, { kind: "folder", folderId: "news-id" }],
    ];
    for (const [event, content] of events) {
      await commands.emit(event, content, OTHER.id);
    }
    await settle();

    expect(commands.calls.slice(before)).toEqual([]);
    expect(mail.lastSync()).toBeNull();
    expect(mail.error()).toBeNull();
    expect(calendar.lastSync()).toBeNull();
    expect(calendar.error()).toBeNull();
    expect(contacts.lastSync()).toBeNull();
    expect(contacts.error()).toBeNull();
    expect(jobs.job()).toBeNull();
    expect(workspace.area()).toBe("contacts");

    // Dieselben Ereignisse zum gezeigten Konto kommen an.
    for (const [event, content] of events) {
      await commands.emit(event, content);
    }
    expect(mail.lastSync()).toEqual({ foldersChanged: 1, messagesChanged: 1 });
    expect(mail.error()?.kind).toBe("reauthRequired");
    expect(calendar.error()?.kind).toBe("reauthRequired");
    expect(contacts.error()?.kind).toBe("reauthRequired");
    expect(jobs.job()?.runId).toBe("run-1");
    expect(workspace.area()).toBe("mail");
    await settle();
  });

  it("übernimmt nach einem Wechsel nichts aus einem laufenden Abgleich", async () => {
    const mail = TestBed.inject(MailStore);
    await settle();
    mail.selectedFolderId.set("news-id");
    await settle();
    const sync = commands.waits("sync_mail");
    commands.returns("sync_folder", 0);

    const done = mail.syncAll();
    await switchAccount();
    sync.resolve({ foldersChanged: 0, messagesChanged: 0 });
    await done;

    expect(accountsOf("sync_mail")).toEqual([ACCOUNT.id]);
    expect(commands.count("sync_folder")).toBe(0);
    expect(mail.lastSync()).toBeNull();
    await settle();
  });

  it("nimmt eine Mail-Aktion bei dem Konto zurück, zu dem sie gehört", async () => {
    commands.returns("apply_mail_action", null);
    const mail = TestBed.inject(MailStore);
    await settle();
    const undo = await TestBed.inject(MailUndo).prepare(
      mail.listEntries()!,
      { action: "archive" },
      "inbox-id",
    );

    await switchAccount();
    await undo!();

    expect(accountsOf("apply_mail_action")).toEqual([ACCOUNT.id]);
    await settle();
  });

  it("holt einen gelöschten Ordner in sein Konto zurück", async () => {
    const origin = { name: "Newsletter", parentId: null };
    commands.returns("trash_mail_folder", origin).returns("restore_mail_folder", null);
    const changes = TestBed.inject(FolderChanges);
    await settle();
    changes.start({ kind: "delete", folder: FOLDERS[4], forever: false });
    await changes.finish("");
    const undo = changes.undoStep()!;

    await switchAccount();
    await undo.run();

    expect(accountsOf("restore_mail_folder")).toEqual([ACCOUNT.id]);
    await settle();
  });

  it("löscht einen verworfenen Entwurf bei seinem Konto, auch nach einem Wechsel", async () => {
    commands.returns("discard_outbox_item", null);
    const compose = TestBed.inject(ComposeStore);
    await settle();
    compose.openNew();
    const draft = compose.draft()!;
    expect(draft.accountId).toBe(ACCOUNT.id);
    compose.discard({ ...draft, outboxId: "d-1" });

    await switchAccount();
    await settle();

    expect(accountsOf("discard_outbox_item")).toEqual([ACCOUNT.id]);
    expect(localStorage.getItem("daylane.discardedDraft")).toBeNull();
  });

  it("speichert eine wartende Änderung an Regeln bei ihrem Konto", async () => {
    commands.returns("mail_rules", [RULE]).returns("delete_mail_rule", null);
    const rules = TestBed.inject(RulesStore);
    await settle();
    const enable = commands.waits("enable_mail_rule");

    void rules.enable("r-1", false);
    const deleted = rules.delete("r-1");
    await switchAccount();
    enable.resolve(null);
    await deleted;

    expect(accountsOf("delete_mail_rule")).toEqual([ACCOUNT.id]);
    await settle();
  });

  it("meldet das gezeigte Konto ab", async () => {
    commands.returns("sign_out", null);
    const session = TestBed.inject(SessionStore);
    await settle();

    await session.signOut();

    expect(accountsOf("sign_out")).toEqual([ACCOUNT.id]);
    await settle();
  });
});

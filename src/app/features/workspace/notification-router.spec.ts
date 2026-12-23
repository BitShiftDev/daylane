import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { ACCOUNT, FOLDERS, MockCommands, conversation, message, status } from "../../testing/mock-commands";
import { CalendarStore } from "../calendar/calendar-store";
import { MailStore } from "../mail/mail-store";
import { NOTIFICATION_OPENED_EVENT, NotificationRouter } from "./notification-router";
import { WorkspaceStore } from "./workspace-store";

describe("NotificationRouter", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("calendars", [])
      .returns("calendar_changes", [])
      .returns("mail_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  function settle(): Promise<void> {
    return TestBed.inject(ApplicationRef).whenStable();
  }

  it("führt nach einem Klick auf eine Mail in den Mailbereich zu ihrer Konversation", async () => {
    TestBed.inject(NotificationRouter);
    const workspace = TestBed.inject(WorkspaceStore);
    workspace.select("contacts");
    const mail = TestBed.inject(MailStore);
    await settle();

    await commands.emit(NOTIFICATION_OPENED_EVENT, {
      kind: "message",
      folderId: "inbox-id",
      messageId: "msg-1",
      conversationId: "conv-1",
    });
    await settle();

    expect(workspace.area()).toBe("mail");
    expect(mail.selectedFolderId()).toBe("inbox-id");
    expect(mail.selectedKey()).toBe("conv-1");
    expect(commands.savedSettings()?.general.lastArea).toBe("mail");
    // Geöffnet wie mit einem Klick: Die ungelesene Konversation gilt als gelesen.
    await vi.waitFor(() => expect(commands.count("apply_mail_action")).toBe(1));
    expect(commands.calls.find((c) => c.cmd === "apply_mail_action")?.args).toMatchObject({
      folderId: "inbox-id",
      messageIds: ["msg-1"],
      action: { action: "markRead" },
    });
  });

  it("zeigt nach einer Sammelmeldung den Ordner", async () => {
    const router = TestBed.inject(NotificationRouter);
    const workspace = TestBed.inject(WorkspaceStore);
    workspace.select("settings");
    const mail = TestBed.inject(MailStore);
    await settle();

    router.open({ kind: "folder", folderId: "inbox-id" }, ACCOUNT.id);

    expect(workspace.area()).toBe("mail");
    expect(mail.selectedFolderId()).toBe("inbox-id");
    expect(mail.selectedKey()).toBeNull();
  });

  it("öffnet einen Termin im Kalender an seinem Tag", async () => {
    const router = TestBed.inject(NotificationRouter);
    const workspace = TestBed.inject(WorkspaceStore);

    router.open({ kind: "event", eventId: "evt-1", start: "2026-12-17T09:00:00Z", allDay: false }, ACCOUNT.id);

    const calendar = TestBed.inject(CalendarStore);
    expect(workspace.area()).toBe("calendar");
    expect(calendar.selectedEventId()).toBe("evt-1");
    expect(calendar.focusDate()).toBe("2026-12-17T09:00:00Z");

    // Ganztägig zählt der Tag, nicht Mitternacht in UTC.
    router.open({ kind: "event", eventId: "evt-2", start: "2026-12-18T00:00:00Z", allDay: true }, ACCOUNT.id);
    expect(calendar.focusDate()).toBe("2026-12-18");
    calendar.focusReached();
    expect(calendar.focusDate()).toBeNull();
  });
});

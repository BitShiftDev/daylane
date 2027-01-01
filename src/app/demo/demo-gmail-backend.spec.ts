import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import type { MailAction, MessageSummary } from "../features/mail/mail-api";
import { settingsState } from "../testing/mock-commands";
import { googleAccount } from "./demo-accounts";
import { DemoGmailBackend } from "./demo-gmail-backend";

describe("Mails bei Gmail in der Demo", () => {
  let backend: DemoGmailBackend;

  beforeEach(async () => {
    vi.useFakeTimers();
    mockIPC(() => null, { shouldMockEvents: true });
    backend = new DemoGmailBackend(googleAccount(), false, () => settingsState().settings.mail);
    const synced = backend.handle("sync_mail", {});
    await vi.advanceTimersByTimeAsync(60_000);
    await synced;
    const opened = backend.handle("sync_folder", { folderId: "TRASH" });
    await vi.advanceTimersByTimeAsync(60_000);
    await opened;
  });
  afterEach(() => {
    vi.useRealTimers();
    clearMocks();
  });

  const apply = (folderId: string, id: string, action: MailAction) =>
    backend.handle("apply_mail_action", {
      folderId,
      messageIds: [id],
      wholeConversations: false,
      action,
    });
  const mails = (folderId: string) =>
    (backend.handle("folder_messages", { folderId, limit: 100 }) as MessageSummary[]).map(
      (m) => m.id,
    );

  it("legt Archiviertes an sich selbst zu „Gesendet“", () => {
    expect(mails("INBOX")).toContain("gmail-einkauf");
    expect(apply("INBOX", "gmail-einkauf", { action: "archive" })).toBe(1);
    expect(mails("SENT")).toContain("gmail-einkauf");
    expect(apply("SENT", "gmail-einkauf", { action: "archive" })).toBe(0);
    expect(apply("INBOX", "gmail-chor", { action: "archive" })).toBe(1);
    expect(mails("#archive")).toContain("gmail-chor");
  });

  it("holt Gesendetes aus dem Papierkorb zurück, löscht dort aber nichts", async () => {
    await expect(apply("TRASH", "gmail-absage", { action: "delete" })).rejects.toMatchObject({
      kind: "invalid",
    });
    const sent: MailAction = { action: "move", folderId: "SENT" };
    expect(apply("TRASH", "gmail-absage", sent)).toBe(1);
    expect(mails("SENT")).toContain("gmail-absage");
    await expect(apply("TRASH", "gmail-katalog", sent)).rejects.toMatchObject({ kind: "invalid" });
  });

  it("plant Mails aus dem Posteingang ein", () => {
    backend.handle("plan_mail", { messageId: "gmail-chor", start: "2027-01-04T09:00:00Z" });
    expect(backend.handle("mail_plans", {})).toMatchObject([
      { messageId: "gmail-chor", isFlagged: true },
    ]);
  });
});

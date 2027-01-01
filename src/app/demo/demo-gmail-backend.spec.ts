import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import type { MailAction, MessageSummary } from "../features/mail/mail-api";
import type { PendingChange } from "../features/areas/pending-changes-api";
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

  const all = () =>
    ["INBOX", "SENT", "#archive"].flatMap(
      (folderId) => backend.handle("folder_messages", { folderId, limit: 100 }) as MessageSummary[],
    );
  const labelsOf = (id: string) => all().find((m) => m.id === id)?.labels;

  it("gibt und nimmt Labels, einer Konversation samt den eigenen Antworten", () => {
    const action: MailAction = {
      action: "label",
      add: ["Label_7"],
      remove: ["Label_4"],
      folderId: null,
    };
    const messageIds = ["gmail-umzug"];
    const args = { folderId: "INBOX", messageIds, wholeConversations: true, action };
    expect(backend.handle("apply_mail_action", args)).toBe(2);
    expect(labelsOf("gmail-umzug")).toEqual(["Label_7"]);
    expect(labelsOf("gmail-umzug-antwort")).toEqual(["Label_7"]);
    expect(mails("INBOX")).toContain("gmail-umzug");
    expect(backend.handle("apply_mail_action", args), "ändert nichts mehr").toBe(0);
    const changes = backend.handle("pending_changes", { area: "mail" }) as PendingChange[];
    expect(changes.at(-1)).toMatchObject({
      action: "label",
      addedLabels: ["Reisen"],
      removedLabels: ["Umzug"],
    });
  });

  it("verschiebt in ein Label, eigene Mails bleiben dabei in „Gesendet“", () => {
    const into: MailAction = { action: "label", add: ["Label_7"], remove: [], folderId: "#archive" };
    expect(apply("INBOX", "gmail-chor", into)).toBe(1);
    expect(mails("#archive")).toContain("gmail-chor");
    expect(labelsOf("gmail-chor")).toContain("Label_7");
    expect(apply("SENT", "gmail-wohnung", into)).toBe(1);
    expect(mails("SENT")).toContain("gmail-wohnung");
  });

  it("trifft aus der Ansicht eines Labels alle, die es tragen", () => {
    const give: MailAction = { action: "label", add: ["Label_4"], remove: [], folderId: null };
    apply("INBOX", "gmail-umzug", give);
    const rows = backend.handle("label_conversations", { labelId: "Label_4", limit: 100 });
    expect(rows).toMatchObject([{ latest: { id: "gmail-umzug" }, folderIds: ["INBOX", "SENT"] }]);
    const args = {
      folderId: "SENT",
      labelId: "Label_4",
      messageIds: ["gmail-umzug-antwort"],
      wholeConversations: true,
    };
    const act = (action: MailAction) => backend.handle("apply_mail_action", { ...args, action });
    expect(act({ action: "archive" })).toBe(1);
    expect(mails("#archive")).toContain("gmail-umzug");
    expect(mails("SENT")).toContain("gmail-umzug-antwort");
    expect(act({ action: "delete" })).toBe(2);
    expect(mails("TRASH")).toEqual(
      expect.arrayContaining(["gmail-umzug", "gmail-umzug-antwort"]),
    );
  });

  it("plant Mails aus dem Posteingang ein", () => {
    backend.handle("plan_mail", { messageId: "gmail-chor", start: "2027-01-04T09:00:00Z" });
    expect(backend.handle("mail_plans", {})).toMatchObject([
      { messageId: "gmail-chor", isFlagged: true },
    ]);
  });
});

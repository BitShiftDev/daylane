import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import type {
  DraftDetail,
  DraftInput,
  LabelEdit,
  LabelPlace,
  LabelSummary,
  MailAction,
  MessageSummary,
  OutboxItem,
} from "../features/mail/mail-api";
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

  /** Wartet auf die Antwort von „Gmail“. */
  async function ask(cmd: string, args: Record<string, unknown>): Promise<unknown> {
    const answer = Promise.resolve(backend.handle(cmd, args));
    answer.catch(() => {});
    await vi.advanceTimersByTimeAsync(1000);
    return answer;
  }
  const create = (place: LabelPlace) =>
    ask("create_mail_label", { label: { place, color: null, sidebar: "show", inLists: true } });
  const change = (labelId: string, edit: LabelEdit) => ask("change_mail_label", { labelId, edit });
  const names = () =>
    (backend.handle("mail_labels", {}) as LabelSummary[]).map((l) => [l.id, l.name]);

  it("legt Labels an, benennt sie samt denen darunter um und lehnt vergebene Namen ab", async () => {
    const id = (await create({ parentId: "Label_1", name: "Garten" })) as string;
    await expect(create({ parentId: null, name: "REISEN" })).rejects.toMatchObject({
      kind: "invalid",
    });
    await change("Label_1", { place: { parentId: null, name: "Club" }, removesColor: true });
    expect(names()).toEqual(
      expect.arrayContaining([
        ["Label_1", "Club"],
        ["Label_2", "Club/Chor"],
        [id, "Club/Garten"],
      ]),
    );
    await expect(
      change("Label_2", { place: { parentId: null, name: "Umzug" } }),
    ).rejects.toMatchObject({ kind: "invalid" });
    const labels = backend.handle("mail_labels", {}) as LabelSummary[];
    expect(labels.find((l) => l.id === "Label_1")?.backgroundColor).toBeNull();
  });

  it("löscht ein Label samt denen darunter und lässt die Mails", async () => {
    const before = all().length;
    const loss = (await ask("mail_label_loss", { labelId: "Label_1" })) as { mails: number };
    expect(loss).toMatchObject({ below: ["Label_2"] });
    expect(loss.mails).toBeGreaterThan(0);
    await ask("delete_mail_label", { labelId: "Label_1", knownBelow: ["Label_2"] });
    expect(names().map(([id]) => id)).not.toEqual(expect.arrayContaining(["Label_2"]));
    expect(all()).toHaveLength(before);
    expect(labelsOf("gmail-chor")).toEqual(["Label_3"]);
  });

  it("plant Mails aus dem Posteingang ein", () => {
    backend.handle("plan_mail", { messageId: "gmail-chor", start: "2027-01-04T09:00:00Z" });
    expect(backend.handle("mail_plans", {})).toMatchObject([
      { messageId: "gmail-chor", isFlagged: true },
    ]);
  });

  const write = (draft: Partial<DraftInput>, address: string) => {
    const mail = {
      id: null,
      kind: "new",
      sourceMessageId: null,
      subject: "Kuchen",
      cc: [],
      bcc: [],
      bodyHtml: "<p>Ich bringe Kuchen mit.</p>",
      ...draft,
      to: [{ name: null, address }],
      sendAt: null,
    };
    return backend.handle("queue_mail", { mail }) as OutboxItem;
  };
  const outbox = () => backend.handle("outbox_items", {}) as OutboxItem[];
  const sent = () =>
    backend.handle("folder_messages", { folderId: "SENT", limit: 100 }) as MessageSummary[];

  it("legt eine Antwort zu „Gesendet“ und in ihre Unterhaltung", async () => {
    const { id } = write({ kind: "reply", sourceMessageId: "gmail-umzug" }, "lena@vogt.example");
    expect(outbox()).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(outbox()).toEqual([]);
    expect(sent()[0]).toMatchObject({ id, conversationId: "gmail-conv-umzug" });
    expect(backend.handle("message_detail", { messageId: id })).toMatchObject({
      toRecipients: [{ address: "lena@vogt.example" }],
    });
  });

  it("setzt einen im Browser begonnenen Entwurf fort und räumt ihn nach dem Senden weg", async () => {
    const opened = backend.handle("sync_folder", { folderId: "DRAFT" });
    await vi.advanceTimersByTimeAsync(60_000);
    await opened;
    expect(mails("DRAFT")).toEqual(["gmail-entwurf"]);
    const adopted = backend.handle("adopt_draft", { messageId: "gmail-entwurf" }) as DraftDetail;
    expect(adopted).toMatchObject({ subject: "Geschenk für Mira", kind: "new" });
    expect(adopted.bodyHtml).toContain("Karten für die Oper");
    write({ id: adopted.id, subject: adopted.subject }, "lena@vogt.example");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(mails("DRAFT")).toEqual([]);
    expect(sent()[0].subject).toBe("Geschenk für Mira");
  });

  it("fragt nach, wenn offen ist, ob die Mail hinausging", async () => {
    const { id } = write({}, "test@unklar.example");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(outbox()).toMatchObject([{ id, status: "unclear" }]);
    backend.handle("confirm_outbox_item", { id });
    await vi.advanceTimersByTimeAsync(60_000);
    expect(outbox()).toEqual([]);
    expect(sent().filter((m) => m.id === id)).toHaveLength(1);
  });

  it("wartet am Sendelimit und sendet danach von selbst", async () => {
    const { id } = write({}, "test@limit.example");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(outbox()).toMatchObject([{ id, status: "queued", attempts: 1, atSendLimit: true }]);
    expect(Date.parse(outbox()[0].nextAttemptAt)).toBeGreaterThan(Date.now() + 3_600_000);
    await vi.advanceTimersByTimeAsync(2 * 3_600_000);
    expect(outbox()).toEqual([]);
    expect(sent().filter((m) => m.id === id)).toHaveLength(1);
  });
});

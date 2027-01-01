import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import {
  FOLDER_MESSAGE_STEP,
  MAIL_SYNCED_EVENT,
  MAIL_SYNC_FAILED_EVENT,
  MailStore,
} from "./mail-store";

/** Anfrage, Antwort aus Gesendet und Rückfrage in einer Konversation. */
const THREAD = [
  message({ id: "frage", isRead: true, receivedAt: "2026-12-07T08:00:00Z" }),
  message({ id: "antwort", folderId: "sent-id", isRead: true, receivedAt: "2026-12-07T09:00:00Z" }),
  message({ id: "msg-1" }),
];

describe("MailStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands();
  });

  afterEach(() => commands.clear());

  async function createStore(): Promise<MailStore> {
    const store = TestBed.inject(MailStore);
    await settle();
    return store;
  }

  function settle(): Promise<void> {
    return TestBed.inject(ApplicationRef).whenStable();
  }

  function signedIn(): MockCommands {
    return commands
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()]);
  }

  function keys(store: MailStore): string[] | undefined {
    return store.entries.value()?.map((e) => e.key);
  }

  it("lädt nichts, solange niemand angemeldet ist", async () => {
    commands.returns("auth_status", status());

    const store = await createStore();

    expect(store.selectedFolderId()).toBeNull();
    expect(commands.count("mail_folders")).toBe(0);
    expect(commands.count("folder_conversations")).toBe(0);
  });

  it("wählt den Posteingang und lädt seine Konversationen aus der Datenbank", async () => {
    signedIn();

    const store = await createStore();

    expect(store.selectedFolder()?.name).toBe("Posteingang");
    expect(store.threaded()).toBe(true);
    expect(store.entries.value()).toEqual([
      {
        key: "conv-1",
        latest: message(),
        messageCount: 1,
        unreadCount: 1,
        hasAttachments: false,
        isFlagged: false,
        labels: [],
        folderIds: ["inbox-id"],
      },
    ]);
    expect(commands.calls.find((c) => c.cmd === "folder_conversations")?.args).toEqual({
      folderId: "inbox-id",
      limit: FOLDER_MESSAGE_STEP,
    });
    expect(commands.count("folder_messages")).toBe(0);
  });

  it("lädt ältere Mails nach, bis der Ordner zu Ende ist, und beginnt je Ordner neu", async () => {
    const all = Array.from({ length: FOLDER_MESSAGE_STEP + 5 }, (_, i) =>
      conversation(message({ id: `m-${i}`, conversationId: `c-${i}` })),
    );
    signedIn().handles("folder_conversations", (args) => all.slice(0, args["limit"] as number));
    const limits = () =>
      commands.calls.filter((c) => c.cmd === "folder_conversations").map((c) => c.args["limit"]);
    const store = await createStore();
    expect(store.listEntries()).toHaveLength(FOLDER_MESSAGE_STEP);
    expect(store.hasMore()).toBe(true);

    store.loadMore();
    store.loadMore();
    // Die Liste verschwindet beim Nachladen nicht.
    expect(store.listEntries()).toHaveLength(FOLDER_MESSAGE_STEP);
    await settle();

    expect(store.listEntries()).toHaveLength(FOLDER_MESSAGE_STEP + 5);
    expect(store.hasMore()).toBe(false);
    expect(limits()).toEqual([FOLDER_MESSAGE_STEP, 2 * FOLDER_MESSAGE_STEP]);
    store.loadMore();
    await settle();
    expect(limits()).toHaveLength(2);

    commands.returns("sync_folder", 0);
    await store.selectFolder("archive-id");
    await settle();
    expect(limits().at(-1)).toBe(FOLDER_MESSAGE_STEP);
  });

  it("gibt Mails ohne Konversation einen eigenen Schlüssel", async () => {
    signedIn().returns("folder_conversations", [
      conversation(message({ id: "solo", conversationId: null })),
    ]);

    const store = await createStore();

    expect(keys(store)).toEqual(["#solo"]);
  });

  it("zeigt ungruppiert jede Mail einzeln und merkt sich die Wahl", async () => {
    signedIn().returns("folder_messages", [message({ id: "a" }), message({ id: "b", isRead: true })]);
    const store = await createStore();
    store.selectEntry("conv-1");

    store.setThreaded(false);
    await settle();

    expect(keys(store)).toEqual(["a", "b"]);
    expect(store.entries.value()?.map((e) => e.unreadCount)).toEqual([1, 0]);
    expect(store.selectedKey()).toBeNull();
    expect(commands.savedSettings()?.mail.threaded).toBe(false);
  });

  it("startet ungruppiert, wenn das zuletzt so gewählt war", async () => {
    commands.returns("settings", settingsState({ mail: { threaded: false } }));
    await TestBed.inject(SettingsStore).load();
    signedIn();

    const store = await createStore();

    expect(store.threaded()).toBe(false);
    expect(commands.count("folder_messages")).toBe(1);
    expect(commands.count("folder_conversations")).toBe(0);
  });

  it("zeigt beim Ordnerwechsel sofort den lokalen Stand und gleicht dann ab", async () => {
    signedIn();
    const store = await createStore();
    const sync = commands.waits("sync_folder");
    commands.returns("folder_conversations", [conversation(message({ id: "alt", conversationId: "c-alt" }))]);

    const done = store.selectFolder("news-id");
    await settle();

    expect(keys(store)).toEqual(["c-alt"]);
    expect(store.syncing()).toBe(true);

    commands.returns("folder_conversations", [
      conversation(message({ id: "alt", conversationId: "c-alt" })),
      conversation(message({ id: "neu", conversationId: "c-neu" })),
    ]);
    sync.resolve(1);
    await done;
    await settle();

    expect(store.syncing()).toBe(false);
    expect(keys(store)).toEqual(["c-alt", "c-neu"]);
    expect(commands.calls.filter((c) => c.cmd === "sync_folder")[0].args).toEqual({
      folderId: "news-id",
    });
  });

  it("hebt die Auswahl beim Ordnerwechsel auf", async () => {
    signedIn().returns("sync_folder", 0);
    const store = await createStore();
    store.selectEntry("conv-1");
    expect(store.selectedEntry()?.latest.id).toBe("msg-1");

    await store.selectFolder("archive-id");

    expect(store.selectedKey()).toBeNull();
  });

  describe("aus einer Benachrichtigung", () => {
    it("öffnet die Konversation der Mail im Posteingang und beendet die Suche", async () => {
      signedIn().returns("sync_folder", 0).returns("search_messages", []).returns("drafts", []);
      const store = await createStore();
      await store.selectFolder("archive-id");
      store.search("Zahlen");
      await vi.waitFor(() => expect(store.searching()).toBe(true));
      const reads = commands.count("folder_conversations");

      store.openMessage({ accountId: ACCOUNT.id, folderId: "inbox-id", id: "msg-1", conversationId: "conv-1" });
      await settle();

      expect(store.searching()).toBe(false);
      expect(store.searchText()).toBe("");
      expect(store.selectedFolderId()).toBe("inbox-id");
      expect(store.selectedKey()).toBe("conv-1");
      expect(store.selectedEntry()?.latest.id).toBe("msg-1");
      expect(commands.count("folder_conversations")).toBeGreaterThan(reads);
    });

    it("wählt ungruppiert die Mail selbst, ohne Konversation ihren eigenen Schlüssel", async () => {
      signedIn();
      const store = await createStore();
      store.openMessage({ accountId: ACCOUNT.id, folderId: "inbox-id", id: "msg-1", conversationId: null });
      expect(store.selectedKey()).toBe("#msg-1");

      TestBed.inject(SettingsStore).update("mail", { threaded: false });
      store.openMessage({ accountId: ACCOUNT.id, folderId: "inbox-id", id: "msg-1", conversationId: "conv-1" });
      await settle();
      expect(store.selectedKey()).toBe("msg-1");
      expect(store.selectedEntry()?.latest.id).toBe("msg-1");
    });

    it("zeigt nach einer Sammelmeldung den Ordner ohne Auswahl", async () => {
      signedIn().returns("sync_folder", 0);
      const store = await createStore();
      await store.selectFolder("archive-id");
      store.selectEntry("conv-1");

      store.openFolder("inbox-id");
      await settle();

      expect(store.selectedFolderId()).toBe("inbox-id");
      expect(store.selectedKey()).toBeNull();
    });
  });

  it("ruft beim Abrufen Ordner, Posteingang, Gesendete und den gewählten Ordner ab", async () => {
    signedIn()
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 1, messagesChanged: 4 });
    const store = await createStore();
    await store.selectFolder("news-id");
    const loadsBefore = commands.count("folder_conversations");

    await store.syncAll();
    await settle();

    expect(store.lastSync()).toEqual({ foldersChanged: 1, messagesChanged: 4 });
    expect(commands.count("sync_folder")).toBe(2);
    expect(commands.count("mail_folders")).toBe(2);
    expect(commands.count("folder_conversations")).toBeGreaterThan(loadsBefore);
    expect(store.selectedFolderId()).toBe("news-id");
  });

  it.each([["inbox-id"], ["sent-id"]])(
    "gleicht %s beim Abrufen nicht doppelt ab",
    async (folderId) => {
      signedIn()
        .returns("sync_folder", 0)
        .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 });
      const store = await createStore();
      await store.selectFolder(folderId);
      const before = commands.count("sync_folder");

      await store.syncAll();

      expect(commands.count("sync_folder")).toBe(before);
    },
  );

  it("meldet Fehler beim Abrufen", async () => {
    signedIn().fails("sync_mail", { kind: "reauthRequired", message: "abgelaufen" });
    const store = await createStore();

    await store.syncAll();

    expect(store.error()?.kind).toBe("reauthRequired");
    expect(store.syncing()).toBe(false);
    expect(store.lastSync()).toBeNull();
  });

  it("traut einem leeren Ordner erst nach einem geglückten Abruf", async () => {
    let answer!: () => void;
    signedIn()
      .returns("folder_conversations", [])
      .handles(
        "sync_mail",
        () => new Promise((resolve) => (answer = () => resolve({ foldersChanged: 0, messagesChanged: 0 }))),
      );
    const store = await createStore();
    expect(store.listState()).toBe("unsure");

    const first = store.syncAll();
    expect(store.syncState()).toBe("loading");
    expect(store.listState()).toBe("loading");
    await vi.waitFor(() => answer());
    await first;
    await settle();
    expect(store.listState()).toBe("known");

    const second = store.syncAll();
    expect(store.syncing()).toBe(true);
    expect(store.syncState()).toBe("known");
    answer();
    await second;

    commands.fails("sync_mail", { kind: "network", message: "offline" });
    await store.syncAll();
    await settle();
    expect(store.listState()).toBe("unsure");

    // Auch ein neuer Versuch zählt erst, wenn er geglückt ist.
    commands.handles("sync_mail", () => new Promise(() => {}));
    void store.syncAll();
    expect(store.error()).toBeNull();
    expect(store.syncState()).toBe("unsure");
  });

  it("hält den ersten Abruf für unfertig, bis die Liste neu gelesen ist", async () => {
    let read!: () => void;
    signedIn()
      .returns("folder_conversations", [])
      .returns("sync_mail", { foldersChanged: 1, messagesChanged: 1 });
    const store = await createStore();
    commands.handles(
      "folder_conversations",
      () => new Promise((resolve) => (read = () => resolve([conversation()]))),
    );

    const sync = store.syncAll();
    expect(store.syncState()).toBe("loading");
    await sync;
    expect(store.syncing()).toBe(false);
    expect(store.syncState()).toBe("loading");

    await vi.waitFor(() => read());
    await settle();
    expect(store.syncState()).toBe("known");
    expect(keys(store)).toEqual(["conv-1"]);
  });

  it("zeigt neue Mails aus dem Abruf im Hintergrund ohne Zutun", async () => {
    signedIn();
    const store = await createStore();
    commands.returns("folder_conversations", [
      conversation(message({ id: "neu", conversationId: "c-neu" })),
      conversation(),
    ]);

    await commands.emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
    await settle();

    expect(keys(store)).toEqual(["c-neu", "conv-1"]);
    expect(commands.count("mail_folders")).toBe(2);
    expect(store.lastSync()).toEqual({ foldersChanged: 0, messagesChanged: 1 });
  });

  it("lädt nach einem Abruf ohne Änderungen nichts neu", async () => {
    signedIn();
    await createStore();
    const loads = commands.count("folder_conversations");

    await commands.emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 0 });
    await settle();

    expect(commands.count("folder_conversations")).toBe(loads);
  });

  it("meldet aus dem Hintergrund nur eine abgelaufene Anmeldung", async () => {
    signedIn();
    const store = await createStore();

    await commands.emit(MAIL_SYNC_FAILED_EVENT, { kind: "network", message: "offline" });
    expect(store.error()).toBeNull();

    await commands.emit(MAIL_SYNC_FAILED_EVENT, { kind: "reauthRequired", message: "abgelaufen" });
    expect(store.error()?.kind).toBe("reauthRequired");
  });

  describe("Verlauf", () => {
    it("besteht bei einer einzelnen Mail aus ihr, ohne Abfrage", async () => {
      signedIn();
      const store = await createStore();

      store.selectEntry("conv-1");
      await settle();

      expect(store.threadMessages()).toEqual([message()]);
      expect(commands.count("conversation_messages")).toBe(0);
    });

    it("lädt alle Mails einer Konversation aus Sicht des Ordners", async () => {
      signedIn()
        .returns("folder_conversations", [conversation(message(), { messageCount: 3 })])
        .returns("conversation_messages", THREAD);
      const store = await createStore();

      store.selectEntry("conv-1");
      await settle();

      expect(store.threadMessages()?.map((m) => m.id)).toEqual(["frage", "antwort", "msg-1"]);
      expect(commands.calls.find((c) => c.cmd === "conversation_messages")?.args).toEqual({
        folderId: "inbox-id",
        messageId: "msg-1",
      });
    });

    it("bleibt stehen, bis eine neue Mail der Konversation geladen ist", async () => {
      signedIn()
        .returns("folder_conversations", [conversation(message(), { messageCount: 3 })])
        .returns("conversation_messages", THREAD);
      const store = await createStore();
      store.selectEntry("conv-1");
      await settle();
      // Wie der Lesebereich: Er liest den Verlauf, solange er ihn zeigt.
      expect(store.threadMessages()).toHaveLength(3);

      const reply = message({ id: "msg-2", receivedAt: "2026-12-08T10:00:00Z" });
      commands.returns("folder_conversations", [conversation(reply, { messageCount: 4 })]);
      const pending = commands.waits("conversation_messages");
      await commands.emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
      await new Promise((r) => setTimeout(r));

      expect(store.threadMessages()?.map((m) => m.id)).toEqual(["frage", "antwort", "msg-1"]);

      pending.resolve([...THREAD, reply]);
      await settle();

      expect(store.threadMessages()?.map((m) => m.id)).toEqual([
        "frage",
        "antwort",
        "msg-1",
        "msg-2",
      ]);
      expect(store.selectedKey()).toBe("conv-1");
    });

    it("gibt den Fehler beim Laden als CommandError weiter", async () => {
      signedIn()
        .returns("folder_conversations", [conversation(message(), { messageCount: 2 })])
        .fails("conversation_messages", { kind: "notFound", message: "weg" });
      const store = await createStore();

      store.selectEntry("conv-1");
      await settle();

      expect(store.threadError()).toEqual({ kind: "notFound", message: "weg" });
    });
  });
});

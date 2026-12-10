import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  detail,
  message,
  status,
} from "../../testing/mock-commands";
import {
  FOLDER_MESSAGE_LIMIT,
  MAIL_SYNCED_EVENT,
  MAIL_SYNC_FAILED_EVENT,
  MailStore,
} from "./mail-store";

describe("MailStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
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
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_messages", [message()]);
  }

  it("lädt nichts, solange niemand angemeldet ist", async () => {
    commands.returns("auth_status", status());

    const store = await createStore();

    expect(store.selectedFolderId()).toBeNull();
    expect(commands.count("mail_folders")).toBe(0);
    expect(commands.count("folder_messages")).toBe(0);
  });

  it("wählt den Posteingang und lädt seine Mails aus der Datenbank", async () => {
    signedIn();

    const store = await createStore();

    expect(store.selectedFolder()?.name).toBe("Posteingang");
    expect(store.messages.value()).toEqual([message()]);
    expect(commands.calls.find((c) => c.cmd === "folder_messages")?.args).toEqual({
      folderId: "inbox-id",
      limit: FOLDER_MESSAGE_LIMIT,
    });
  });

  it("zeigt beim Ordnerwechsel sofort den lokalen Stand und gleicht dann ab", async () => {
    signedIn();
    const store = await createStore();
    const sync = commands.waits("sync_folder");
    commands.returns("folder_messages", [message({ id: "alt" })]);

    const done = store.selectFolder("news-id");
    await settle();

    expect(store.messages.value()).toEqual([message({ id: "alt" })]);
    expect(store.syncing()).toBe(true);

    commands.returns("folder_messages", [message({ id: "alt" }), message({ id: "neu" })]);
    sync.resolve(1);
    await done;
    await settle();

    expect(store.syncing()).toBe(false);
    expect(store.messages.value()?.map((m) => m.id)).toEqual(["alt", "neu"]);
    expect(commands.calls.filter((c) => c.cmd === "sync_folder")[0].args).toEqual({
      folderId: "news-id",
    });
  });

  it("hebt die Auswahl einer Mail beim Ordnerwechsel auf", async () => {
    signedIn().returns("sync_folder", 0);
    const store = await createStore();
    store.selectMessage("msg-1");
    expect(store.selectedMessage()?.id).toBe("msg-1");

    await store.selectFolder("sent-id");

    expect(store.selectedMessageId()).toBeNull();
  });

  it("ruft beim Abrufen Ordner, Posteingang und den gewählten Ordner ab", async () => {
    signedIn()
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 1, messagesChanged: 4 });
    const store = await createStore();
    await store.selectFolder("sent-id");
    const loadsBefore = commands.count("folder_messages");

    await store.syncAll();
    await settle();

    expect(store.lastSync()).toEqual({ foldersChanged: 1, messagesChanged: 4 });
    expect(commands.count("sync_folder")).toBe(2);
    expect(commands.count("mail_folders")).toBe(2);
    expect(commands.count("folder_messages")).toBeGreaterThan(loadsBefore);
    expect(store.selectedFolderId()).toBe("sent-id");
  });

  it("gleicht den Posteingang beim Abrufen nicht doppelt ab", async () => {
    signedIn().returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 });
    const store = await createStore();

    await store.syncAll();

    expect(commands.count("sync_folder")).toBe(0);
  });

  it("meldet Fehler beim Abrufen", async () => {
    signedIn().fails("sync_mail", { kind: "reauthRequired", message: "abgelaufen" });
    const store = await createStore();

    await store.syncAll();

    expect(store.error()?.kind).toBe("reauthRequired");
    expect(store.syncing()).toBe(false);
    expect(store.lastSync()).toBeNull();
  });

  it("zeigt neue Mails aus dem Abruf im Hintergrund ohne Zutun", async () => {
    signedIn();
    const store = await createStore();
    commands.returns("folder_messages", [message({ id: "neu" }), message()]);

    await commands.emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 1 });
    await settle();

    expect(store.messages.value()?.map((m) => m.id)).toEqual(["neu", "msg-1"]);
    expect(commands.count("mail_folders")).toBe(2);
    expect(store.lastSync()).toEqual({ foldersChanged: 0, messagesChanged: 1 });
  });

  it("lädt nach einem Abruf ohne Änderungen nichts neu", async () => {
    signedIn();
    await createStore();
    const loads = commands.count("folder_messages");

    await commands.emit(MAIL_SYNCED_EVENT, { foldersChanged: 0, messagesChanged: 0 });
    await settle();

    expect(commands.count("folder_messages")).toBe(loads);
  });

  it("meldet aus dem Hintergrund nur eine abgelaufene Anmeldung", async () => {
    signedIn();
    const store = await createStore();

    await commands.emit(MAIL_SYNC_FAILED_EVENT, { kind: "network", message: "offline" });
    expect(store.error()).toBeNull();

    await commands.emit(MAIL_SYNC_FAILED_EVENT, { kind: "reauthRequired", message: "abgelaufen" });
    expect(store.error()?.kind).toBe("reauthRequired");
  });

  it("lädt Empfänger und Text der gewählten Mail", async () => {
    signedIn().returns("message_detail", detail());
    const store = await createStore();

    store.selectMessage("msg-1");
    await settle();

    expect(store.detail.value()?.body.contentType).toBe("html");
    expect(store.detailError()).toBeNull();
  });

  it("gibt den Fehler beim Laden des Texts als CommandError weiter", async () => {
    signedIn().fails("message_detail", { kind: "notFound", message: "weg" });
    const store = await createStore();

    store.selectMessage("msg-1");
    await settle();

    expect(store.detailError()).toEqual({ kind: "notFound", message: "weg" });
  });
});

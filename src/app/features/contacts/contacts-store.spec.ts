import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  status,
} from "../../testing/mock-commands";
import {
  CONTACTS_SYNCED_EVENT,
  CONTACTS_SYNC_FAILED_EVENT,
  CONTACT_SEARCH_DELAY_MS,
  ContactsStore,
} from "./contacts-store";

const ANNA = contactSummary();
const MAMA = contactSummary({ id: "ct-mama", folderId: "cf-family", name: "Mama", email: null });

describe("ContactsStore", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("contact_folders", CONTACT_FOLDERS)
      .handles("contacts", (args) =>
        [ANNA, MAMA].filter((c) => !args["folderId"] || c.folderId === args["folderId"]),
      )
      .returns("contact_detail", contactDetail())
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 });
  });

  afterEach(() => commands.clear());

  function settle(): Promise<void> {
    return TestBed.inject(ApplicationRef).whenStable();
  }

  async function createStore(): Promise<ContactsStore> {
    const store = TestBed.inject(ContactsStore);
    await settle();
    return store;
  }

  it("lädt Ordner und alle Kontakte und zählt sie zusammen", async () => {
    const store = await createStore();

    expect(store.list()?.map((c) => c.id)).toEqual(["ct-anna", "ct-mama"]);
    expect(store.totalCount()).toBe(3);
    expect(commands.calls.find((c) => c.cmd === "contacts")?.args).toEqual({
      folderId: null,
      query: null,
    });
  });

  it("zeigt die Kontakte eines Ordners", async () => {
    const store = await createStore();

    store.selectFolder("cf-family");
    await settle();

    expect(store.selectedFolder()?.name).toBe("Familie");
    expect(store.list()?.map((c) => c.id)).toEqual(["ct-mama"]);
  });

  it("sucht erst nach einer kurzen Pause und nur mit Text", async () => {
    const store = await createStore();
    vi.useFakeTimers();
    try {
      store.search("  ann ");
      vi.advanceTimersByTime(CONTACT_SEARCH_DELAY_MS - 1);
      expect(store.searching()).toBe(false);
      vi.advanceTimersByTime(1);
      expect(store.query()).toBe("ann");
      expect(store.searching()).toBe(true);

      store.clearSearch();
      expect(store.searching()).toBe(false);
      expect(store.searchText()).toBe("");
    } finally {
      vi.useRealTimers();
    }
  });

  it("übergibt den Suchbegriff mit dem gewählten Ordner", async () => {
    const store = await createStore();
    store.selectFolder("cf-default");
    store.search("berg");
    await new Promise((r) => setTimeout(r, CONTACT_SEARCH_DELAY_MS + 10));
    await settle();

    expect(commands.calls.filter((c) => c.cmd === "contacts").at(-1)?.args).toEqual({
      folderId: "cf-default",
      query: "berg",
    });
  });

  it("zeigt alle Kontakte, wenn der gewählte Ordner verschwunden ist", async () => {
    const store = await createStore();
    store.selectFolder("cf-family");
    await settle();

    commands.returns("contact_folders", [CONTACT_FOLDERS[0]]);
    await commands.emit(CONTACTS_SYNCED_EVENT, { foldersChanged: 1, contactsChanged: 1 });
    await settle();

    expect(store.selectedFolder()).toBeNull();
    expect(commands.calls.filter((c) => c.cmd === "contacts").at(-1)?.args["folderId"]).toBeNull();
  });

  it("lädt die Details des gewählten Kontakts", async () => {
    const store = await createStore();
    store.select("ct-anna");
    await settle();

    expect(store.detail.value()?.surname).toBe("Berger");
    expect(commands.calls.find((c) => c.cmd === "contact_detail")?.args).toEqual({
      contactId: "ct-anna",
    });
  });

  it("meldet, wenn es den gewählten Kontakt nicht mehr gibt", async () => {
    commands.fails("contact_detail", { kind: "notFound", message: "Den Kontakt gibt es nicht mehr." });
    const store = await createStore();
    store.select("ct-weg");
    await settle();

    expect(store.detailError()?.kind).toBe("notFound");
  });

  it("gleicht ab und lädt danach neu; Fehler bleiben stehen", async () => {
    const store = await createStore();
    const before = commands.count("contacts");

    await store.sync.syncAll();
    await settle();
    expect(store.sync.lastSync()).toEqual({ foldersChanged: 0, contactsChanged: 0 });
    expect(commands.count("contacts")).toBe(before + 1);

    commands.fails("sync_contacts", { kind: "network", message: "offline" });
    await store.sync.syncAll();
    expect(store.sync.errors.shown()?.kind).toBe("network");
    expect(store.sync.syncing()).toBe(false);
  });

  it("lädt nach einem Abgleich im Hintergrund nur bei Änderungen neu", async () => {
    const store = await createStore();
    const before = commands.count("contacts");

    await commands.emit(CONTACTS_SYNCED_EVENT, { foldersChanged: 0, contactsChanged: 0 });
    await settle();
    expect(commands.count("contacts")).toBe(before);
    expect(store.sync.lastSync()).not.toBeNull();

    await commands.emit(CONTACTS_SYNCED_EVENT, { foldersChanged: 0, contactsChanged: 2 });
    await settle();
    expect(commands.count("contacts")).toBe(before + 1);
  });

  it("meldet aus dem Hintergrund nur eine abgelaufene Anmeldung", async () => {
    const store = await createStore();

    await commands.emit(CONTACTS_SYNC_FAILED_EVENT, { kind: "network", message: "offline" });
    expect(store.sync.errors.shown()).toBeNull();

    await commands.emit(CONTACTS_SYNC_FAILED_EVENT, { kind: "reauthRequired", message: "abgelaufen" });
    expect(store.sync.errors.shown()?.kind).toBe("reauthRequired");
  });
});

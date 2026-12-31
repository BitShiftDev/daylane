import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  FOLDERS,
  GOOGLE_ACCOUNT as GMAIL,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { FolderStore } from "../lane/folder-store";
import { ArrivedStore } from "../lane/arrived-store";
import { RulesSection } from "../rules/rules-section";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { FolderSummary } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";

const NOTES = message({
  accountId: GMAIL.id,
  id: "g-1",
  folderId: "INBOX",
  conversationId: "g-conv-1",
  subject: "Noten fürs Konzert",
  fromName: "Mira Falke",
  preview: "Anbei die Noten für die ersten drei Stücke.",
});
const DRAFT = message({
  accountId: GMAIL.id,
  id: "g-2",
  folderId: "DRAFT",
  conversationId: "g-conv-2",
  subject: "Geschenk für Mira",
  fromName: "Alex Neumann",
  isRead: true,
});
const PLAN = message({ subject: "Projektplan" });

const gmailFolders = (inbox: Partial<FolderSummary> = {}) => [
  folder({ id: "INBOX", unreadCount: 1, totalCount: 1, ...inbox }),
  folder({ id: "DRAFT", name: "Entwürfe", role: "drafts", totalCount: 1 }),
  folder({ id: "#archive", name: "Archiv", role: "archive" }),
  folder({ id: "TRASH", name: "Gelöschte Elemente", role: "deleteditems" }),
];

/** Was etwas ändert, sendet oder den Mailtext braucht. */
const CHANGES = [
  "apply_mail_action",
  "plan_mail",
  "unplan_mail",
  "create_mail_folder",
  "rename_mail_folder",
  "trash_mail_folder",
  "restore_mail_folder",
  "delete_mail_folder",
  "adopt_draft",
  "save_draft",
  "queue_mail",
  "print_mail",
  "save_mail_pdf",
];
/** Alle Tasten für Mails, samt den Ziffern zum Einplanen. */
const KEYS: [string, KeyboardEventInit?][] = [
  ["e"],
  ["Delete"],
  ["Insert"],
  ["q"],
  ["u"],
  ["v"],
  ["r"],
  ["R", { shiftKey: true }],
  ["F", { shiftKey: true }],
  ["p", { ctrlKey: true }],
  ["n"],
  ["1"],
];
const LOADING_OLDER = "Ältere Mails werden noch geladen …";
const NO_TEXT = "Texte und Anhänge von Gmail zeigt Daylane noch nicht.";
const READ_ONLY = "Mails von Gmail kann Daylane bisher nur anzeigen.";

describe.each<Layout>(["classic", "lane"])("Gmail-Postfach (%s)", (layout) => {
  let commands: MockCommands;
  let folders: FolderSummary[];

  beforeEach(() => {
    localStorage.clear();
    folders = gmailFolders();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_folders", (_, id) => (id === GMAIL.id ? folders : FOLDERS))
      .handles("folder_conversations", ({ folderId }) =>
        [NOTES, DRAFT].filter((m) => m.folderId === folderId).map((m) => conversation(m)),
      )
      .returns("joint_conversations", [conversation(NOTES), conversation(PLAN)])
      .handles("conversation_messages", ({ conversationId }) =>
        [NOTES, DRAFT, PLAN].filter((m) => m.conversationId === conversationId),
      )
      .returns("message_detail", detail())
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("drafts", [])
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("apply_mail_action", 1);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(folderId?: string) {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (folderId) {
      if (layout === "lane") {
        TestBed.inject(FolderStore).show(folderId);
      } else {
        await TestBed.inject(MailStore).selectFolder(folderId);
      }
      await fixture.whenStable();
    }
    return fixture;
  }
  type Fixture = Awaited<ReturnType<typeof open>>;

  const row = (subject: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(subject),
    )!;
  async function read(subject: string, fixture: Fixture) {
    await waitFor(() => expect(row(subject)).toBeTruthy());
    row(subject).click();
    await fixture.whenStable();
  }
  async function pressAll(fixture: Fixture) {
    for (const [key, init] of KEYS) {
      fireEvent.keyDown(document.activeElement ?? document.body, { key, ...init });
      await fixture.whenStable();
    }
  }
  const changes = () => commands.calls.filter((c) => CHANGES.includes(c.cmd));
  /** Beschriftungen aller Schaltflächen und Menüeinträge. */
  const buttons = () =>
    [...document.querySelectorAll("button, [role=menuitem]")].map(
      (el) => el.getAttribute("aria-label") ?? el.textContent!.trim(),
    );
  const OFFERS =
    /Archiv(ieren)?$|Erledigt|Löschen|Verschieben|Als (un)?gelesen|ennzeichn|Antworten|Weiterleiten|Drucken|PDF|Neue Mail|Neuer Ordner|Aktionen für/;
  /** Der Ordner „Archiv“ ist keine Aktion. */
  const offers = () => buttons().filter((name) => name !== "Archiv" && OFFERS.test(name));

  it("öffnet eine Mail, ohne etwas zu ändern oder anzubieten", async () => {
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);

    expect(await screen.findByText(NO_TEXT)).toBeTruthy();
    const reading = document.querySelector("app-thread-message")!;
    expect(reading.textContent).toContain("Mira Falke");
    expect(reading.textContent).toContain(NOTES.preview!);
    expect(screen.queryByRole("button", { name: /Erneut versuchen/ })).toBeNull();
    expect(commands.count("message_detail") + commands.count("message_attachments")).toBe(0);
    expect(offers()).toEqual([]);

    await pressAll(fixture);
    expect(changes()).toEqual([]);
    expect(document.querySelector("app-compose-form")).toBeNull();
    // Der Kern bleibt auch dann außen vor, wenn eine Ansicht es doch versucht.
    const actions = TestBed.inject(MailActionsStore);
    const entries = TestBed.inject(MailStore).listEntries()!;
    expect(await actions.applyTo(entries, { action: "delete" })).toBe(false);
    expect(changes()).toEqual([]);
    expect(actions.error()).toBeNull();
  });

  it("bietet auch in der Liste und an Ordnern nichts an", async () => {
    const fixture = await open("INBOX");
    await waitFor(() => expect(row("Noten fürs Konzert")).toBeTruthy());
    const mail = row("Noten fürs Konzert");
    expect(mail.closest("[draggable=true]")).toBeNull();
    expect(document.querySelector("app-message-list .quick")).toBeNull();
    expect(offers()).toEqual([]);

    mail.focus();
    await pressAll(fixture);
    expect(changes()).toEqual([]);
  });

  it("zeigt Entwürfe zum Lesen statt im Formular", async () => {
    const fixture = await open("DRAFT");
    await read("Geschenk für Mira", fixture);
    expect(await screen.findByText(NO_TEXT)).toBeTruthy();
    expect(document.querySelector("app-compose-form")).toBeNull();
    expect(changes()).toEqual([]);
  });

  it("sagt am Ende der Liste, dass ältere Mails nachkommen, bis alle da sind", async () => {
    folders = gmailFolders({ olderMissing: true });
    const fixture = await open("INBOX");
    await waitFor(() => expect(screen.queryAllByText(LOADING_OLDER)).not.toHaveLength(0));

    // Der letzte Abschnitt bringt manchmal keine Mail mehr.
    folders = gmailFolders();
    await commands.emit("mail-synced", { foldersChanged: 0, messagesChanged: 0 }, GMAIL.id);
    await fixture.whenStable();
    await waitFor(() => expect(screen.queryAllByText(LOADING_OLDER)).toHaveLength(0));
    expect(row("Noten fürs Konzert")).toBeTruthy();
  });

  it("sagt beim ersten Abruf, dass die Mails laden", async () => {
    folders = [];
    const sync = commands.waits("sync_mail");
    const fixture = await open();
    expect(await screen.findByText("Mails werden abgerufen …")).toBeTruthy();

    folders = gmailFolders();
    sync.resolve({ foldersChanged: 4, messagesChanged: 1 });
    await fixture.whenStable();
    await waitFor(() => expect(row("Noten fürs Konzert")).toBeTruthy());
    expect(screen.queryByText("Mails werden abgerufen …")).toBeNull();
    expect(screen.queryAllByText(LOADING_OLDER)).toHaveLength(0);
  });

  describe("neben einem anderen Konto", () => {
    beforeEach(() =>
      commands
        .returns("auth_status", status({ accounts: [ACCOUNT, GMAIL] }))
        .returns(
          "settings",
          settingsState({ general: { layout, introSeen: true, allAccounts: true } }),
        ),
    );

    it("ändert eine gemischte Auswahl nur, was sich ändern lässt", async () => {
      const fixture = await open();
      await waitFor(() => expect(row("Projektplan")).toBeTruthy());
      if (layout === "lane") {
        const { selection } = TestBed.inject(ArrivedStore);
        for (const { key } of TestBed.inject(MailStore).listEntries()!) {
          selection.toggle(key);
        }
      } else {
        row("Projektplan").click();
        await fixture.whenStable();
        fireEvent.click(row("Noten fürs Konzert"), { ctrlKey: true });
      }
      await fixture.whenStable();
      expect(screen.getByText(READ_ONLY)).toBeTruthy();
      const before = commands.calls.length;

      fireEvent.keyDown(document.body, { key: "e" });
      await fixture.whenStable();
      await waitFor(() =>
        expect(
          commands.calls.slice(before).filter((c) => c.cmd === "apply_mail_action"),
        ).toMatchObject([
          { accountId: ACCOUNT.id, args: { messageIds: [PLAN.id], action: { action: "archive" } } },
        ]),
      );
    });

    it("lässt nur die Mails des anderen ziehen, beantworten und als gelesen gelten", async () => {
      const fixture = await open();
      await waitFor(() => expect(row("Projektplan")).toBeTruthy());
      expect(row("Projektplan").closest("[draggable=true]")).toBeTruthy();
      expect(row("Noten fürs Konzert").closest("[draggable=true]")).toBeNull();

      await read("Noten fürs Konzert", fixture);
      expect(await screen.findByText(NO_TEXT)).toBeTruthy();
      expect(screen.queryByRole("button", { name: /^Antworten/ })).toBeNull();
      expect(commands.count("apply_mail_action")).toBe(0);

      TestBed.inject(MailActionsStore).open(
        TestBed.inject(MailStore).listEntries()!.find((e) => e.latest.id === PLAN.id)!.key,
      );
      await fixture.whenStable();
      await waitFor(() => expect(commands.count("apply_mail_action")).toBe(1));
      expect(commands.calls.find((c) => c.cmd === "apply_mail_action")).toMatchObject({
        accountId: ACCOUNT.id,
        args: { action: { action: "markRead" } },
      });
      expect(screen.queryByText(NO_TEXT)).toBeNull();
      expect(offers()).not.toEqual([]);
    });
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht nichts auf Deutsch", async () => {
      folders = gmailFolders({ olderMissing: true });
      const fixture = await open("INBOX");
      await waitFor(() =>
        expect(screen.queryAllByText("Older messages are still loading…")).not.toHaveLength(0),
      );
      await read("Noten fürs Konzert", fixture);
      const text = await screen.findByText(
        "Daylane doesn’t show text and attachments from Gmail yet.",
      );
      expect(germanIn(text)).toEqual([]);
    });
  });
});

describe("Regeln für ein Google-Konto", () => {
  it("stehen nicht zur Wahl, und warum steht da", async () => {
    const commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("mail_folders", gmailFolders())
      .returns("folder_conversations", []);
    await render(RulesSection);
    expect(await screen.findByText(/Für dieses Konto gibt es noch keine Regeln/)).toBeTruthy();
    expect(within(document.body).queryAllByRole("button")).toEqual([]);
    commands.clear();
  });
});

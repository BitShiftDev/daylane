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
import { texts } from "../../texts/texts";
import { Workspace } from "../workspace/workspace";
import { ComposeStore } from "./compose-store";
import type { ComposeKind, DraftDetail, FolderSummary, RemoteAttachment } from "./mail-api";
import { FolderChanges } from "./folder-changes";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";

const NOTES = message({
  accountId: GMAIL.id,
  id: "g-1",
  hasAttachments: true,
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

const PNG = "data:image/png;base64,iVBORw0KGgo=";
const SHEET: RemoteAttachment = {
  id: "1",
  name: "Noten.pdf",
  contentType: "application/pdf",
  size: 245_760,
  isInline: false,
  kind: "file",
};
const TEXT = detail({
  body: {
    contentType: "html",
    content: '<p>Probe ist am Donnerstag.</p><p><img src="cid:logo@example.org"></p>',
  },
});

/** Was in einem Google-Konto noch nicht geht. */
const MISSING = [
  "create_mail_folder",
  "rename_mail_folder",
  "trash_mail_folder",
  "restore_mail_folder",
  "delete_mail_folder",
  "save_mail_rule",
];
/** Tasten zum Schreiben, und was sich damit öffnet. */
const KEYS: [ComposeKind, string, KeyboardEventInit?][] = [
  ["reply", "r"],
  ["replyAll", "R", { shiftKey: true }],
  ["forward", "F", { shiftKey: true }],
  ["new", "n"],
];
const LOADING_OLDER = "Ältere Mails werden noch geladen …";
const NOT_FETCHED = `Das Postfach ${GMAIL.email} ist noch nicht abgerufen. Seine Mails erscheinen hier von selbst.`;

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
      .returns("message_detail", TEXT)
      .returns("message_attachments", [SHEET])
      .returns("message_inline_images", [{ contentId: "logo@example.org", url: PNG }])
      .returns("print_mail", true)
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
  const missing = () => commands.calls.filter((c) => MISSING.includes(c.cmd));
  /** Beschriftungen aller Schaltflächen und Menüeinträge. */
  const buttons = () =>
    [...document.querySelectorAll("button, [role=menuitem]")].map(
      (el) => el.getAttribute("aria-label") ?? el.textContent!.trim(),
    );
  const OFFERS = /^(Archivieren|Löschen)$/;
  const NOT_YET = /Neuer Ordner|Aktionen für|Regel/;
  const offers = (pattern: RegExp) => buttons().filter((name) => pattern.test(name));

  /** Text der offenen Mail, samt eingesetzten Bildern. */
  const mailText = () =>
    document.querySelector<HTMLIFrameElement>("app-mail-body iframe")?.getAttribute("srcdoc") ?? "";

  it("zeigt Text, Bilder und Anhänge und druckt", async () => {
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);
    await waitFor(() => expect(mailText()).toContain("Probe ist am Donnerstag."));
    await waitFor(() => expect(mailText()).toContain(PNG));
    expect(await screen.findByRole("button", { name: "Speichern Noten.pdf" })).toBeTruthy();

    fireEvent.keyDown(document.body, { key: "p", ctrlKey: true });
    await waitFor(() => expect(commands.count("print_mail")).toBe(1));
    const printed = commands.calls.find((c) => c.cmd === "print_mail")!;
    expect(JSON.stringify(printed.args)).toContain("Probe ist am Donnerstag.");
  });

  it("zeigt ohne Verbindung die Vorschau und lässt es erneut versuchen", async () => {
    const offline = { kind: "network", message: "offline" } as const;
    commands.fails("message_detail", offline).fails("message_attachments", offline);
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);
    expect(await screen.findByText(texts.mail.reading.offline)).toBeTruthy();
    expect(document.querySelector("app-thread-message")!.textContent).toContain(NOTES.preview!);

    commands.returns("message_detail", TEXT);
    screen.getByRole("button", { name: "Erneut versuchen" }).click();
    await fixture.whenStable();
    await waitFor(() => expect(mailText()).toContain("Probe ist am Donnerstag."));
  });

  it("öffnet eine Mail als gelesen und bietet an, was geht", async () => {
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);

    await waitFor(() => expect(mailText()).not.toBe(""));
    await waitFor(() =>
      expect(commands.calls.find((c) => c.cmd === "apply_mail_action")).toMatchObject({
        accountId: GMAIL.id,
        args: { messageIds: [NOTES.id], action: { action: "markRead" } },
      }),
    );
    expect(offers(OFFERS)).toEqual(["Archivieren", "Löschen"]);
    expect(offers(NOT_YET)).toEqual([]);

    expect(missing()).toEqual([]);
  });

  it("schreibt, antwortet und leitet weiter, mit Tasten und Schaltflächen", async () => {
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);
    const compose = TestBed.inject(ComposeStore);
    await screen.findByRole("button", { name: /^Antworten/ });
    expect(offers(/^Neue Mail/)).not.toEqual([]);
    for (const [kind, key, init] of KEYS) {
      fireEvent.keyDown(document.body, { key, ...init });
      await fixture.whenStable();
      await waitFor(() => expect(compose.draft()).toMatchObject({ kind, accountId: GMAIL.id }));
      expect(document.querySelectorAll("app-compose-form")).toHaveLength(1);
      compose.close();
      await fixture.whenStable();
    }
  });

  it("zeigt eine gesendete Antwort in der Unterhaltung, sobald der Abgleich sie bringt", async () => {
    const fixture = await open("INBOX");
    await read("Noten fürs Konzert", fixture);
    await waitFor(() => expect(document.querySelectorAll("app-thread-message")).toHaveLength(1));
    const answer = message({
      accountId: GMAIL.id,
      id: "sent-1",
      folderId: "SENT",
      conversationId: NOTES.conversationId,
      subject: "Re: Noten fürs Konzert",
      isRead: true,
      receivedAt: "2026-12-24T12:00:00Z",
    });
    commands
      .returns("conversation_messages", [NOTES, answer])
      .returns("folder_conversations", [conversation(NOTES, { messageCount: 2 })]);
    await commands.emit("outbox-changed", {}, GMAIL.id);
    await commands.emit("mail-synced", { foldersChanged: 0, messagesChanged: 1 }, GMAIL.id);
    await fixture.whenStable();
    await waitFor(() => expect(document.querySelectorAll("app-thread-message")).toHaveLength(2));
  });

  it("bietet an Ordnern nichts an", async () => {
    await open("INBOX");
    await waitFor(() => expect(row("Noten fürs Konzert")).toBeTruthy());
    expect(offers(NOT_YET)).toEqual([]);
    expect(TestBed.inject(FolderChanges).possible()).toBe(false);
  });

  it("setzt einen im Browser begonnenen Entwurf im Formular fort", async () => {
    commands.returns("folder_messages", [DRAFT]).returns("adopt_draft", {
      id: "d-1",
      kind: "new",
      sourceMessageId: null,
      source: null,
      subject: "Geschenk für Mira",
      to: [{ name: "Ben", address: "ben@example.org" }],
      cc: [],
      bcc: [],
      bodyHtml: "<p>Hast du schon eine Idee?</p>",
      attachments: [],
      hasRemoteAttachments: false,
    } satisfies DraftDetail);
    const fixture = await open("DRAFT");
    await read("Geschenk für Mira", fixture);
    await waitFor(() => expect(document.querySelector("app-compose-form")).toBeTruthy());
    expect(commands.calls.find((c) => c.cmd === "adopt_draft")).toMatchObject({
      accountId: GMAIL.id,
      args: { messageId: DRAFT.id },
    });
    expect(screen.getByLabelText<HTMLInputElement>("Betreff").value).toBe("Geschenk für Mira");
    expect(screen.getByRole("textbox", { name: "Text der Mail" }).textContent).toBe(
      "Hast du schon eine Idee?",
    );
    expect(commands.count("apply_mail_action")).toBe(0);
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

    it("ändert mit einer gemischten Auswahl die Mails beider Konten", async () => {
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
      const before = commands.calls.length;

      fireEvent.keyDown(document.body, { key: "e" });
      await fixture.whenStable();
      await waitFor(() =>
        expect(
          commands.calls.slice(before).filter((c) => c.cmd === "apply_mail_action"),
        ).toMatchObject([
          { accountId: GMAIL.id, args: { messageIds: [NOTES.id], action: { action: "archive" } } },
          { accountId: ACCOUNT.id, args: { messageIds: [PLAN.id], action: { action: "archive" } } },
        ]),
      );
    });

    it("lässt alle Mails ziehen und jede aus ihrem Konto beantworten", async () => {
      const fixture = await open();
      await waitFor(() => expect(row("Projektplan")).toBeTruthy());
      expect(row("Projektplan").closest("[draggable=true]")).toBeTruthy();
      expect(row("Noten fürs Konzert").closest("[draggable=true]")).toBeTruthy();

      await read("Noten fürs Konzert", fixture);
      await waitFor(() => expect(mailText()).not.toBe(""));
      const compose = TestBed.inject(ComposeStore);
      const answer = async (accountId: string) => {
        expect(await screen.findByRole("button", { name: /^Antworten/ })).toBeTruthy();
        fireEvent.keyDown(document.body, { key: "r" });
        await waitFor(() => expect(compose.draft()).toMatchObject({ kind: "reply", accountId }));
        compose.close();
        await fixture.whenStable();
      };
      await answer(GMAIL.id);

      TestBed.inject(MailActionsStore).open(
        TestBed.inject(MailStore).listEntries()!.find((e) => e.latest.id === PLAN.id)!.key,
      );
      await fixture.whenStable();
      await answer(ACCOUNT.id);
    });

    it("sagt, dass die Mails von Gmail noch fehlen, bis der erste Abruf fertig ist", async () => {
      folders = [];
      const fixture = await open();
      await waitFor(() => expect(row("Projektplan")).toBeTruthy());
      expect((await screen.findByText(NOT_FETCHED)).getAttribute("role")).toBe("status");

      folders = gmailFolders();
      await commands.emit("mail-synced", { foldersChanged: 4, messagesChanged: 1 }, GMAIL.id);
      await fixture.whenStable();
      await waitFor(() => expect(screen.queryByText(NOT_FETCHED)).toBeNull());
    });

    it("sagt stattdessen, woran der erste Abruf scheiterte", async () => {
      folders = [];
      const fixture = await open();
      expect(await screen.findByText(NOT_FETCHED)).toBeTruthy();
      await commands.emit(
        "mail-sync-failed",
        { kind: "reauthRequired", message: "abgelaufen" },
        GMAIL.id,
      );
      await fixture.whenStable();
      expect(screen.queryByText(NOT_FETCHED)).toBeNull();
      expect(screen.getByRole("alert").textContent).toContain(GMAIL.email);
    });

    it("zeigt den Hinweis nicht, wenn ein Konto allein zu sehen ist", async () => {
      folders = [];
      commands.returns(
        "settings",
        settingsState({
          general: { layout, introSeen: true, allAccounts: false, lastAccount: ACCOUNT.id },
        }),
      );
      await open();
      await waitFor(() => expect(commands.count("mail_folders")).toBeGreaterThan(0));
      expect(screen.queryByText(NOT_FETCHED)).toBeNull();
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
      await screen.findByRole("button", { name: "Save Noten.pdf" });
      const reading = document.querySelector<HTMLElement>("app-thread-message")!;
      // Namen und Betreffe aus der Mail bleiben, wie sie sind.
      expect(germanIn(reading.querySelector<HTMLElement>("app-message-attachments")!)).toEqual([]);
      expect(reading.textContent).not.toContain("Drucken");
    });

    it("steht auch der Hinweis unter „Alle Konten“ auf Englisch", async () => {
      folders = [];
      commands
        .returns("auth_status", status({ accounts: [ACCOUNT, GMAIL] }))
        .returns(
          "settings",
          settingsState({ general: { layout, introSeen: true, allAccounts: true } }),
        );
      await open();
      const note = await screen.findByText(/hasn’t been fetched yet/);
      expect(note.textContent).toContain(GMAIL.email);
      expect(germanIn(note)).toEqual([]);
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

import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  message,
  outboxItem,
  status,
} from "../../testing/mock-commands";
import type { ConversationSummary, MailAction } from "../mail/mail-api";
import { SettingsStore } from "../settings/settings-store";
import { GROUP_STEP } from "./arrived-store";
import { LaneMail } from "./lane-mail";

const mail = (id: string, name: string, subject: string, receivedAt: string, isRead = true) =>
  message({
    id,
    conversationId: `conv-${id}`,
    subject,
    fromName: name,
    fromAddress: `${name.toLowerCase()}@example.org`,
    fromPerson: !["Buchhaltung", "Noreply"].includes(name),
    receivedAt,
    isRead,
  });

const PLAN = conversation(mail("plan", "Anna", "Projektplan", "2026-12-08T09:00:00Z", false), {
  messageCount: 3,
  unreadCount: 1,
});
const LUNCH = conversation(mail("lunch", "Carla", "Mittagessen", "2026-12-08T08:00:00Z"));
const INVOICE = conversation(mail("invoice", "Buchhaltung", "Rechnung", "2026-12-08T07:00:00Z"));
const TICKETS = conversation(mail("tickets", "Noreply", "Tickets", "2026-12-08T06:00:00Z"));
const OLD = conversation(mail("old", "Ben", "Uralt", "2026-11-01T06:00:00Z"));

describe("LaneMail", () => {
  let commands: MockCommands;
  /** Posteingang des Tests; Aktionen nehmen Zeilen heraus und legen sie zurück. */
  let inbox: ConversationSummary[];

  beforeEach(() => {
    localStorage.clear();
    inbox = [PLAN, LUNCH, INVOICE, TICKETS, OLD];
    const all = inbox;
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .handles("folder_conversations", () => inbox)
      .returns("conversation_messages", [
        message({ id: "plan-1", isRead: true }),
        message({ id: "plan-2", folderId: "sent-id", isRead: true }),
        PLAN.latest,
      ])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("arrived_state", {
        since: "2026-12-01T00:00:00Z",
        doneFolderId: null,
        senders: [],
      })
      .returns("set_sender_group", null)
      .returns("set_done_folder", null)
      .handles("apply_mail_action", (args) => {
        const { action, folderId } = args["action"] as { action: string; folderId?: string };
        const ids = args["messageIds"] as string[];
        if (folderId === "inbox-id") {
          inbox = all.filter((c) => inbox.includes(c) || ids.includes(c.latest.id));
        } else if (["archive", "delete", "move"].includes(action)) {
          inbox = inbox.filter((c) => !ids.includes(c.latest.id));
        }
        return ids.length;
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open() {
    // Die Zeitspur darüber hat eigene Tests.
    const { fixture } = await render(LaneMail, { deferBlockBehavior: DeferBlockBehavior.Manual });
    await screen.findByRole("heading", { name: /Von Menschen/ });
    await fixture.whenStable();
    return fixture;
  }

  const people = () => screen.getByRole("region", { name: /^Von Menschen/ });
  const automatic = () => screen.getByRole("region", { name: /^Automatisch/ });
  const row = (subject: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(subject),
    )!;
  const subjects = () =>
    [...document.querySelectorAll("[data-key] .text")].map((el) => el.textContent!.trim());
  const applied = () =>
    commands.calls
      .filter((c) => c.cmd === "apply_mail_action")
      .map((c) => ({ ids: c.args["messageIds"], action: c.args["action"] as MailAction }));
  const press = (key: string, init: KeyboardEventInit = {}) =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }),
    );

  it("erklärt sich beim ersten Mal, bis man es wegklickt", async () => {
    await open();
    expect(screen.getByRole("region", { name: "So funktioniert Daylane" })).toBeTruthy();

    const button = screen.getByRole("button", { name: "Verstanden" });
    button.focus();
    button.click();

    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "So funktioniert Daylane" })).toBeNull(),
    );
    expect(commands.savedSettings()?.general).toMatchObject({ introSeen: true, layout: "lane" });
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Angekommen" })),
    );
  });

  it("führt aus dem Einstieg zur klassischen Oberfläche", async () => {
    await open();
    screen.getByRole("button", { name: "Zur klassischen Oberfläche wechseln" }).click();
    await waitFor(() =>
      expect(commands.savedSettings()?.general).toMatchObject({
        introSeen: true,
        layout: "classic",
      }),
    );
  });

  it("trennt Menschen von automatischen Mails und lässt ältere weg", async () => {
    await open();

    expect(people().textContent).toContain("Projektplan");
    expect(people().textContent).toContain("Mittagessen");
    expect(automatic().textContent).toContain("Rechnung");
    expect(automatic().textContent).toContain("Tickets");
    expect(subjects()).not.toContain("Uralt");
    // Beim Start bleibt der Fokus, wo er ist.
    expect(document.activeElement).toBe(document.body);
  });

  it("erledigt eine offene Mail, kehrt zur nächsten Zeile zurück und nimmt es zurück", async () => {
    const fixture = await open();
    row("Projektplan").click();
    await fixture.whenStable();
    expect(screen.getByRole("article", { name: "Geöffnete Mail" })).toBe(document.activeElement);

    press("e");
    await fixture.whenStable();

    expect(applied().at(-1)).toEqual({ ids: ["plan"], action: { action: "archive" } });
    expect(screen.queryByRole("article")).toBeNull();
    expect(subjects()).toEqual(["Mittagessen", "Rechnung", "Tickets"]);
    expect(document.activeElement).toBe(row("Mittagessen"));
    expect(screen.getByText("„Projektplan“ erledigt")).toBeTruthy();

    press("z");
    await fixture.whenStable();

    // Nur die Mails aus dem Posteingang kommen zurück, nicht die gesendete.
    expect(applied().at(-1)).toEqual({
      ids: ["plan-1", "plan"],
      action: { action: "move", folderId: "inbox-id" },
    });
    expect(subjects()).toContain("Projektplan");
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
  });

  it("zeigt die Zeile wieder, wenn die Aktion scheitert", async () => {
    const fixture = await open();
    commands.fails("apply_mail_action", { kind: "other", message: "kaputt" });
    row("Mittagessen").focus();
    press("Delete");
    await fixture.whenStable();

    expect(subjects()).toContain("Mittagessen");
    expect(screen.getByRole("alert").textContent).toContain("kaputt");
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
  });

  it("nimmt „Als gelesen“ nur für die Mails zurück, die ungelesen waren", async () => {
    const fixture = await open();
    row("Projektplan").focus();
    press("q");
    await fixture.whenStable();
    press("z");
    await fixture.whenStable();

    expect(applied()).toEqual([
      { ids: ["plan"], action: { action: "markRead" } },
      { ids: ["plan"], action: { action: "markUnread" } },
    ]);
  });

  it("wählt mit der Tastatur über beide Gruppen und erledigt zusammen", async () => {
    const fixture = await open();
    row("Mittagessen").focus();
    press(" ");
    press("ArrowDown", { shiftKey: true });
    await fixture.whenStable();

    const bar = screen.getByRole("group", { name: "Aktionen zur Auswahl" });
    expect(bar.textContent).toContain("2 Mails ausgewählt");
    expect(document.activeElement).toBe(row("Rechnung"));

    within(bar).getByRole("button", { name: "Erledigt" }).click();
    await fixture.whenStable();

    expect(applied()).toEqual([{ ids: ["lunch", "invoice"], action: { action: "archive" } }]);
    expect(subjects()).toEqual(["Projektplan", "Tickets"]);
    expect(screen.getByText("2 Mails erledigt")).toBeTruthy();
  });

  it("hebt mit Esc erst die Auswahl auf und schließt eine offene Mail", async () => {
    const fixture = await open();
    row("Mittagessen").focus();
    press("a", { ctrlKey: true });
    await fixture.whenStable();
    expect(screen.getByText("4 Mails ausgewählt")).toBeTruthy();
    press("Escape");
    await fixture.whenStable();
    expect(screen.queryByText("4 Mails ausgewählt")).toBeNull();

    row("Mittagessen").click();
    await fixture.whenStable();
    press("Escape");
    await fixture.whenStable();
    expect(document.activeElement).toBe(row("Mittagessen"));
  });

  it("erledigt alle automatischen auf einmal", async () => {
    const fixture = await open();
    within(automatic()).getByRole("button", { name: "Alle 2 erledigt" }).click();
    await fixture.whenStable();

    expect(applied()).toEqual([{ ids: ["invoice", "tickets"], action: { action: "archive" } }]);
    expect(automatic().textContent).toContain("Keine automatischen Mails.");
  });

  it("sortiert einen Absender um und merkt sich das", async () => {
    const fixture = await open();
    within(automatic()).getByRole("button", { name: "Zu „Von Menschen“: Buchhaltung" }).click();
    await fixture.whenStable();

    expect(people().textContent).toContain("Rechnung");
    expect(commands.calls.find((c) => c.cmd === "set_sender_group")?.args).toEqual({
      address: "buchhaltung@example.org",
      isPerson: true,
    });
  });

  it("fragt ohne Archivordner einmal nach dem Ziel", async () => {
    commands.returns("mail_folders", FOLDERS.filter((f) => f.role !== "archive"));
    const fixture = await open();
    row("Mittagessen").focus();
    press("e");
    await fixture.whenStable();

    const step = screen.getByRole("group", { name: "Ordner für Erledigtes wählen" });
    expect(applied()).toEqual([]);
    within(step).getByRole<HTMLSelectElement>("combobox").value = "news-id";
    within(step).getByRole("button", { name: "Immer hierhin" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "set_done_folder")?.args).toEqual({
      folderId: "news-id",
    });
    const move = { action: "move", folderId: "news-id" };
    expect(applied()).toEqual([{ ids: ["lunch"], action: move }]);

    row("Rechnung").focus();
    press("e");
    await fixture.whenStable();
    expect(applied().at(-1)).toEqual({ ids: ["invoice"], action: move });
  });

  it.each([
    { button: "Senden und erledigen", archived: true },
    { button: "Nur senden", archived: false },
  ])("antwortet unter dem Verlauf: „$button“", async ({ button, archived }) => {
    commands
      .returns("queue_mail", { id: "out-1" })
      .returns("save_draft", "draft-1")
      .returns("suggest_recipients", []);
    const fixture = await open();
    row("Mittagessen").click();
    await fixture.whenStable();
    press("r");
    const send = await screen.findByRole("button", { name: button });
    // Der Verlauf bleibt über dem Formular stehen; E wirkt jetzt nicht.
    expect(screen.getByRole("heading", { name: "Mittagessen" })).toBeTruthy();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "e", bubbles: true }));
    expect(applied()).toEqual([]);

    send.click();
    await waitFor(() => expect(commands.count("queue_mail")).toBe(1));
    await fixture.whenStable();

    expect(applied()).toHaveLength(archived ? 1 : 0);
    expect(screen.queryByRole("article") === null).toBe(archived);
    expect(screen.queryByText("Antwort gesendet, Mail erledigt") !== null).toBe(archived);
  });

  it("zeigt auch ohne weiteren Versuch, dass eine Mail vielleicht nicht hinausging", async () => {
    commands.returns("outbox_items", [
      outboxItem({ id: "a", subject: "Gleich weg" }),
      outboxItem({ id: "b", subject: "Offen", status: "unclear" }),
    ]);
    await open();
    const outbox = await screen.findByRole("list", { name: "Postausgang (1)" });
    expect(outbox.textContent).toContain("Offen");
  });

  it("holt mit Z erst die gesendete Antwort zurück, dann die erledigte Mail", async () => {
    commands
      .handles("queue_mail", () =>
        outboxItem({ subject: "AW: Mittagessen", nextAttemptAt: new Date(Date.now() + 10_000).toISOString() }),
      )
      .handles("recall_outbox_item", () => ({
        id: "out-1",
        kind: "reply",
        source: LUNCH.latest,
        sourceMessageId: "lunch",
        subject: "AW: Mittagessen",
        to: [{ name: null, address: "carla@example.org" }],
        cc: [],
        bcc: [],
        bodyHtml: "<p>Gern</p>",
        attachments: [],
        hasRemoteAttachments: false,
      }))
      .returns("save_draft", "draft-1")
      .returns("suggest_recipients", []);
    const fixture = await open();
    row("Mittagessen").click();
    await fixture.whenStable();
    press("r");
    (await screen.findByRole("button", { name: "Senden und erledigen" })).click();
    await screen.findByText("„Mittagessen“ erledigt");
    expect(screen.getByText("„AW: Mittagessen“ wird gleich gesendet")).toBeTruthy();

    await fixture.whenStable();
    press("z");
    await screen.findByRole("heading", { name: "Antworten" });
    expect(commands.count("recall_outbox_item")).toBe(1);
    expect(applied()).toHaveLength(1);
    expect(screen.getByText("„Mittagessen“ erledigt")).toBeTruthy();
  });

  it("öffnet die Ordner und kehrt zurück", async () => {
    const fixture = await open();
    screen.getByRole("button", { name: "Ordner" }).click();
    await fixture.whenStable();
    expect(screen.getByRole("heading", { name: "Posteingang" })).toBeTruthy();
    // Als Ordner zeigt der Posteingang auch, was älter ist.
    expect(subjects()).toContain("Uralt");

    screen.getByRole("button", { name: /^Newsletter/ }).click();
    await fixture.whenStable();
    expect(screen.getByRole("heading", { name: "Newsletter" })).toBeTruthy();
    screen.getByRole("button", { name: "Angekommen" }).click();
    await fixture.whenStable();

    expect(await screen.findByRole("heading", { name: /Von Menschen/ })).toBeTruthy();
    expect(subjects()).toContain("Projektplan");
    expect(subjects()).not.toContain("Uralt");
  });

  it("zeigt lange Gruppen in Schritten", async () => {
    inbox = Array.from({ length: GROUP_STEP + 5 }, (_, i) =>
      conversation(mail(`m${i}`, "Anna", `Mail ${i}`, "2026-12-08T09:00:00Z")),
    );
    const fixture = await open();
    expect(subjects()).toHaveLength(GROUP_STEP);
    within(people()).getByRole("button", { name: "Weitere anzeigen" }).click();
    await fixture.whenStable();
    expect(subjects()).toHaveLength(GROUP_STEP + 5);
  });

  it("meldet, wenn alles erledigt ist", async () => {
    inbox = [OLD];
    await render(LaneMail, { deferBlockBehavior: DeferBlockBehavior.Manual });
    expect(await screen.findByText("Alles erledigt")).toBeTruthy();
  });

  it("zeigt Dayli nur einmal: erst in der Einführung, dann im leeren Bereich", async () => {
    inbox = [OLD];
    const { container } = await render(LaneMail, {
      deferBlockBehavior: DeferBlockBehavior.Manual,
    });
    const poses = () =>
      [...container.querySelectorAll("img")].map((img) => img.getAttribute("src"));
    await screen.findByText("Alles erledigt");
    expect(poses()).toEqual(["assets/mascot/dayli-winkt-animiert.svg"]);

    screen.getByRole("button", { name: "Verstanden" }).click();
    await waitFor(() =>
      expect(poses()).toEqual(["assets/mascot/dayli-gross-freude-animiert.svg"]),
    );
  });

  it("kommt ohne Dayli aus, in der Einführung wie im leeren Bereich", async () => {
    inbox = [OLD];
    const { container, fixture } = await render(LaneMail, {
      deferBlockBehavior: DeferBlockBehavior.Manual,
    });
    await screen.findByText("Alles erledigt");
    TestBed.inject(SettingsStore).update("general", { showMascot: false });
    await fixture.whenStable();
    expect(screen.getByRole("region", { name: "So funktioniert Daylane" })).toBeTruthy();
    expect(container.querySelector("img")).toBeNull();

    screen.getByRole("button", { name: "Verstanden" }).click();
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "So funktioniert Daylane" })).toBeNull(),
    );
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("dl-empty-state dl-icon")).not.toBeNull();
  });
});

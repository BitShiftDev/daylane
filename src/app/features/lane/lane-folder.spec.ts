import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  folder,
  message,
  status,
} from "../../testing/mock-commands";
import type { ConversationSummary } from "../mail/mail-api";
import { FOLDER_STEP, FolderStore } from "./folder-store";
import { LaneMail } from "./lane-mail";

const ALL_FOLDERS = [
  ...FOLDERS,
  folder({ id: "trash-id", name: "Gelöschte Elemente", role: "deleteditems" }),
  folder({ id: "drafts-id", name: "Entwürfe", role: "drafts" }),
];
const mail = (id: string, subject: string, folderId: string) =>
  message({ id, conversationId: `conv-${id}`, subject, folderId, isRead: true });

describe("LaneFolder", () => {
  let commands: MockCommands;
  let rows: Record<string, ConversationSummary[]>;

  beforeEach(() => {
    localStorage.clear();
    rows = {
      "news-id": [conversation(mail("n1", "Ausgabe 1", "news-id")), conversation(mail("n2", "Ausgabe 2", "news-id"))],
      "trash-id": [conversation(mail("t1", "Weggeworfen", "trash-id"))],
    };
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", ALL_FOLDERS)
      .handles("folder_conversations", (args) => rows[args["folderId"] as string] ?? [])
      .returns("folder_messages", [mail("d1", "Angefangen", "drafts-id")])
      .returns("drafts", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .handles("apply_mail_action", (args) => {
        const ids = args["messageIds"] as string[];
        const { action } = args["action"] as { action: string };
        if (action !== "move") {
          for (const key of Object.keys(rows)) {
            rows[key] = rows[key].filter((c) => !ids.includes(c.latest.id));
          }
        }
        return ids.length;
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(folderId: string) {
    const { fixture } = await render(LaneMail);
    await waitFor(() => expect(commands.count("folder_conversations")).toBeGreaterThan(0));
    TestBed.inject(FolderStore).show(folderId);
    await fixture.whenStable();
    return fixture;
  }

  const row = (subject: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(subject),
    )!;
  const count = () => document.querySelectorAll("[data-key]").length;
  const applied = () => commands.calls.filter((c) => c.cmd === "apply_mail_action").map((c) => c.args);
  const press = (key: string) =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }),
    );

  it("archiviert mit der Tastatur und nimmt es zurück", async () => {
    const fixture = await open("news-id");
    row("Ausgabe 1").focus();
    press("e");
    await fixture.whenStable();
    expect(count()).toBe(1);
    expect(document.activeElement).toBe(row("Ausgabe 2"));
    expect(screen.getByText("„Ausgabe 1“ archiviert")).toBeTruthy();

    press("z");
    await fixture.whenStable();
    expect(applied().at(-1)).toMatchObject({
      folderId: "news-id",
      messageIds: ["n1"],
      action: { action: "move", folderId: "news-id" },
    });
  });

  it("öffnet eine Mail und führt mit Esc zur Zeile zurück", async () => {
    const fixture = await open("news-id");
    row("Ausgabe 2").click();
    await fixture.whenStable();
    expect(document.activeElement).toBe(screen.getByRole("article", { name: "Geöffnete Mail" }));
    // Einplanen gibt es nur für Mails aus dem Posteingang.
    expect(screen.queryByText("Wann kümmerst du dich darum?")).toBeNull();
    press("Escape");
    await fixture.whenStable();
    expect(document.activeElement).toBe(row("Ausgabe 2"));
  });

  it("löscht endgültig erst nach einer Rückfrage und ohne „Rückgängig“", async () => {
    const fixture = await open("trash-id");
    row("Weggeworfen").focus();
    press("Delete");
    await fixture.whenStable();
    expect(applied()).toEqual([]);

    const question = screen.getByRole("group", { name: "Endgültig löschen bestätigen" });
    within(question).getByRole("button", { name: "Endgültig löschen" }).click();
    await fixture.whenStable();
    expect(applied()).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Rückgängig" })).toBeNull();
    expect(screen.getByText("Keine gelöschten Mails")).toBeTruthy();
  });

  it("wendet Aktionen auf Treffer je Ordner an und nennt ihn an der Zeile", async () => {
    commands.returns("search_messages", [mail("h1", "Plan A", "inbox-id"), mail("h2", "Plan B", "news-id")]);
    const fixture = await open("news-id");
    TestBed.inject(FolderStore).showHits("plan");
    await fixture.whenStable();
    expect(screen.getByRole("heading", { name: "Suche: „plan“" })).toBeTruthy();
    expect(screen.getByText("2 Treffer in allen Ordnern")).toBeTruthy();
    expect(row("Plan B").textContent).toContain("Newsletter");

    row("Plan A").focus();
    TestBed.inject(FolderStore).selection.selectAll();
    press("Delete");
    await fixture.whenStable();
    expect(applied().map((a) => [a["folderId"], a["messageIds"]])).toEqual([
      ["inbox-id", ["h1"]],
      ["news-id", ["h2"]],
    ]);
    expect(count()).toBe(0);
    expect(screen.getByText("2 Mails gelöscht")).toBeTruthy();

    press("Escape");
    await fixture.whenStable();
    expect(screen.getByRole("heading", { name: "Newsletter" })).toBeTruthy();
  });

  it("bietet Entwürfe zum Weiterschreiben an, aber nicht zum Auswählen", async () => {
    const fixture = await open("drafts-id");
    await waitFor(() => expect(row("Angefangen")).toBeTruthy());
    expect(screen.queryByRole("checkbox")).toBeNull();
    row("Angefangen").focus();
    press("Delete");
    await fixture.whenStable();
    expect(applied()).toEqual([]);
  });

  it("zeigt lange Ordner in Schritten", async () => {
    rows["news-id"] = Array.from({ length: FOLDER_STEP + 3 }, (_, i) =>
      conversation(mail(`m${i}`, `Mail ${i}`, "news-id")),
    );
    const fixture = await open("news-id");
    expect(count()).toBe(FOLDER_STEP);
    screen.getByRole("button", { name: "Weitere anzeigen" }).click();
    await fixture.whenStable();
    expect(count()).toBe(FOLDER_STEP + 3);
  });

  it("druckt die offene Mail mit Strg+P, ohne offene Mail nichts", async () => {
    commands.returns("print_mail", true);
    const fixture = await open("news-id");
    const print = () =>
      document.body.dispatchEvent(
        new KeyboardEvent("keydown", { key: "p", ctrlKey: true, bubbles: true, cancelable: true }),
      );
    print();
    await fixture.whenStable();
    expect(commands.count("print_mail")).toBe(0);

    row("Ausgabe 2").click();
    await fixture.whenStable();
    print();
    await fixture.whenStable();
    expect(commands.count("print_mail")).toBe(1);
  });
});

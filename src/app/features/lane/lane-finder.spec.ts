import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  message,
  status,
} from "../../testing/mock-commands";
import { MailStore } from "../mail/mail-store";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { LaneFinder } from "./lane-finder";
import { PersonStore } from "./person-store";

const HIT = message({ id: "hit", conversationId: "conv-hit", subject: "Plan B", folderId: "news-id" });

describe("LaneFinder", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .returns("sync_folder", 0)
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("contacts", [])
      .returns("suggest_recipients", [
        { name: "Anna Berger", address: "anna.berger@example.org", source: "recent" },
      ])
      .returns("search_messages", [HIT]);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(query = "") {
    const { fixture } = await render(LaneFinder);
    await waitFor(() => expect(TestBed.inject(MailStore).folders.hasValue()).toBe(true));
    document.body.dispatchEvent(
      new KeyboardEvent("keydown", { key: "k", ctrlKey: true, bubbles: true, cancelable: true }),
    );
    const field = screen.getByRole<HTMLInputElement>("combobox");
    expect(document.activeElement).toBe(field);
    field.value = query;
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await fixture.whenStable();
    return fixture;
  }

  const options = (group: string) =>
    within(screen.getByRole("group", { name: group }))
      .getAllByRole("option")
      .map((o) => o.getAttribute("aria-label"));
  const pick = async (name: string | RegExp) => (await screen.findByRole("option", { name })).click();
  const area = () => TestBed.inject(WorkspaceStore).area();

  it("zeigt ohne Eingabe Befehle und alle Ordner und sucht nicht", async () => {
    await open();
    expect(options("Befehle")).toContain("Neue Mail");
    expect(options("Ordner")).toHaveLength(FOLDERS.length);
    expect(commands.count("search_messages")).toBe(0);
  });

  it("findet Ordner, Personen und Mails und sucht dabei nur lokal", async () => {
    await open("an");
    await screen.findByRole("group", { name: "Personen" });
    expect(options("Personen")).toEqual(["Anna Berger, anna.berger@example.org"]);
    expect(options("Mails")[0]).toMatch(/^Plan B, Anna Berger/);
    expect(options("Mails").at(-1)).toBe("Alle Mails mit „an“");
    expect(commands.calls.find((c) => c.cmd === "search_messages")?.args["includeServer"]).toBe(false);
  });

  it("öffnet eine Person und leert das Feld", async () => {
    const fixture = await open("anna");
    await pick(/^Anna Berger/);
    await fixture.whenStable();
    expect(area()).toBe("contacts");
    expect(TestBed.inject(PersonStore).name()).toBe("Anna Berger");
    expect(screen.getByRole<HTMLInputElement>("combobox").value).toBe("");
  });

  it("öffnet eine Mail in ihrem Ordner", async () => {
    commands.returns("folder_conversations", [conversation(HIT)]);
    const fixture = await open("plan");
    await pick(/^Plan B/);
    await fixture.whenStable();
    const mail = TestBed.inject(MailStore);
    expect(mail.selectedFolderId()).toBe("news-id");
    await waitFor(() => expect(mail.selectedEntry()?.latest.id).toBe("hit"));
    expect(mail.searching()).toBe(false);
  });

  it("öffnet eine Mail als Treffer, wenn die Liste ihres Ordners nicht so weit reicht", async () => {
    await open("plan");
    await pick(/^Plan B/);
    const mail = TestBed.inject(MailStore);
    await waitFor(() => expect(mail.selectedEntry()?.latest.id).toBe("hit"));
    expect(mail.query()).toBe("plan");
  });

  it("behält den Begriff, solange alle Treffer zu sehen sind", async () => {
    const fixture = await open("plan");
    await pick("Alle Mails mit „plan“");
    await fixture.whenStable();
    const field = screen.getByRole<HTMLInputElement>("combobox");
    expect(TestBed.inject(MailStore).query()).toBe("plan");
    expect(field.value).toBe("plan");
    TestBed.inject(MailStore).clearSearch();
    await fixture.whenStable();
    expect(field.value).toBe("");
  });

  it("wechselt zur klassischen Oberfläche", async () => {
    await open("klassisch");
    await pick("Zur klassischen Oberfläche wechseln");
    expect(TestBed.inject(SettingsStore).settings().general.layout).toBe("classic");
  });

  it("verwirft mit Esc nur die Eingabe, gezeigte Treffer bleiben stehen", async () => {
    const button = document.body.appendChild(document.createElement("button"));
    onTestFinished(() => button.remove());
    const fixture = await open("plan");
    await pick("Alle Mails mit „plan“");
    await fixture.whenStable();

    button.focus();
    const field = screen.getByRole<HTMLInputElement>("combobox");
    field.focus();
    field.value = "anderes";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await fixture.whenStable();
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    await fixture.whenStable();

    expect(document.activeElement).toBe(button);
    expect(field.value).toBe("plan");
    expect(field.getAttribute("aria-expanded")).toBe("false");
    expect(TestBed.inject(MailStore).query()).toBe("plan");
  });
});

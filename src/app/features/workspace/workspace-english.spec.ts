import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, FOLDERS, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { MailStore } from "../mail/mail-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "./workspace";

describe("Rahmen auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("suggest_recipients", [])
      .returns("search_messages", []);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(layout: Layout) {
    commands.returns("settings", settingsState({ general: { layout } }));
    const result = await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Manual });
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    await waitFor(() => expect(TestBed.inject(MailStore).folders.hasValue()).toBe(true));
    return result;
  }

  it("beschriftet die Kopfzeile der Zeitspur", async () => {
    const { container } = await open("lane");
    const header = container.querySelector("app-lane-header")!;
    const nav = screen.getByRole("navigation", { name: "Areas" });
    const areas = within(nav).getAllByRole("button");
    expect(areas.map((b) => b.textContent.trim())).toEqual(["Mail", "Calendar", "People"]);
    expect(areas[2].title).toBe("People (Ctrl+3)");
    expect(screen.getByPlaceholderText("Find anything")).toBeTruthy();
    expect(germanIn(header)).toEqual([]);
  });

  it("beschriftet die Leiste der klassischen Oberfläche", async () => {
    const { container } = await open("classic");
    const rail = screen.getByRole("navigation", { name: "Areas" });
    expect(within(rail).getByRole("button", { name: "Contacts" })).toBeTruthy();
    expect(within(rail).getByRole("button", { name: "Sidebar" }).title).toBe(
      "Show or hide the sidebar (Ctrl+B)",
    );
    expect(germanIn(container.querySelector(".rail")!)).toEqual([]);
  });

  it("erklärt die Tastenkürzel", async () => {
    await open("lane");
    screen.getByRole("button", { name: "Keyboard shortcuts" }).click();
    const help = await screen.findByRole("dialog", { name: "Keyboard shortcuts" });
    expect(within(help).getByText("Reply all")).toBeTruthy();
    expect(germanIn(help)).toEqual([]);
  });

  it("findet Befehle unter ihren englischen Wörtern", async () => {
    const { container, fixture } = await open("lane");
    const field = screen.getByRole<HTMLInputElement>("combobox");
    field.focus();
    await fixture.whenStable();
    expect(within(screen.getByRole("group", { name: "Commands" })).getByText("New message")).toBeTruthy();
    // Die Namen der Ordner kommen aus dem Postfach und bleiben, wie sie sind.
    const commandsGroup = screen.getByRole("group", { name: "Commands" });
    expect(germanIn(commandsGroup)).toEqual([]);

    field.value = "vacation";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    await fixture.whenStable();
    const titles = [...container.querySelectorAll("[ngoption] .title, .option .title")].map((t) => t.textContent);
    expect(titles).toEqual(["Automatic reply", "All messages with “vacation”"]);
  });
});

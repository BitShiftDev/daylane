import { TestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { render, screen } from "@testing-library/angular";

import { ACCOUNT, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { MailEditor } from "../mail/mail-editor";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { AutoReply } from "./auto-reply-api";
import { AutoReplyNote } from "./auto-reply-note";
import { AutoReplySection } from "./auto-reply-section";
import { AutoReplyStore } from "./auto-reply-store";

const OFF: AutoReply = {
  mode: "off",
  start: null,
  end: null,
  internalMessage: "<p>Bin im Urlaub</p>",
  externalMessage: "<p>Bin im Urlaub</p>",
  externalAudience: "all",
};
const ALWAYS: AutoReply = { ...OFF, mode: "always" };

describe("Abwesenheitsnotiz", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .handles("save_auto_reply", (args) => args["reply"]);
  });

  afterEach(() => commands.clear());

  function renderSection() {
    return render(AutoReplySection, { inputs: { open: true } });
  }

  function toggle(label: string): void {
    (screen.getByLabelText(label) as HTMLInputElement).click();
  }

  function saved(): AutoReply {
    return commands.calls.filter((c) => c.cmd === "save_auto_reply").at(-1)!.args["reply"] as AutoReply;
  }

  it("lädt erst, wenn der Abschnitt aufgeht", async () => {
    commands.returns("auto_reply", OFF);
    const { fixture, rerender } = await render(AutoReplySection, { inputs: { open: false } });
    expect(commands.count("auto_reply")).toBe(0);
    await rerender({ inputs: { open: true } });
    await fixture.whenStable();
    expect(commands.count("auto_reply")).toBe(1);
  });

  it("holt zuerst die Zustimmung ein und merkt sich das Konto", async () => {
    commands.handles("allow_auto_reply", () => {
      commands.returns("auto_reply", OFF);
      return null;
    });
    await renderSection();
    (await screen.findByRole("button", { name: "Im Browser zustimmen" })).click();
    await screen.findByLabelText("Automatisch antworten");
    await vi.waitFor(() => expect(commands.savedSettings()?.mail.autoReplyAccounts).toEqual([ACCOUNT.id]));
  });

  it("sagt, wenn Microsoft die Zustimmung verweigert", async () => {
    commands.fails("allow_auto_reply", { kind: "denied", message: "AADSTS65004" });
    await renderSection();
    (await screen.findByRole("button", { name: "Im Browser zustimmen" })).click();
    expect((await screen.findByRole("alert")).textContent).toContain("nicht erteilt");
    expect(screen.getByRole("button", { name: "Im Browser zustimmen" })).toBeTruthy();
  });

  it("speichert erst auf Knopfdruck", async () => {
    commands.returns("auto_reply", OFF);
    const { fixture } = await renderSection();
    await screen.findByLabelText("Automatisch antworten");
    expect(screen.queryByRole("button", { name: "Speichern" })).toBeNull();

    toggle("Automatisch antworten");
    await fixture.whenStable();
    toggle("Nur in einem Zeitraum");
    await fixture.whenStable();
    expect(commands.count("save_auto_reply")).toBe(0);

    screen.getByRole("button", { name: "Speichern" }).click();
    await vi.waitFor(() => expect(saved()).toEqual(ALWAYS));
    await fixture.whenStable();
    expect(screen.queryByRole("button", { name: "Speichern" })).toBeNull();
    expect(document.activeElement?.textContent).toContain("ist an");
  });

  it("speichert nicht ohne Text", async () => {
    commands.returns("auto_reply", { ...ALWAYS, internalMessage: "<p>x</p>" });
    const { fixture } = await renderSection();
    await screen.findByLabelText("Automatisch antworten");
    const editor = fixture.debugElement.query(By.directive(MailEditor)).componentInstance as MailEditor;
    editor.value.set("");
    await fixture.whenStable();
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    expect(screen.getByRole("alert").textContent).toContain("Text");
    expect(commands.count("save_auto_reply")).toBe(0);
  });

  it("behält Eingaben, wenn das Speichern scheitert", async () => {
    commands
      .returns("auto_reply", ALWAYS)
      .fails("save_auto_reply", { kind: "network", message: "offline" });
    const { fixture } = await renderSection();
    await screen.findByLabelText("Automatisch antworten");
    toggle("Automatisch antworten");
    await fixture.whenStable();
    screen.getByRole("button", { name: "Speichern" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("Keine Verbindung");
    expect(TestBed.inject(AutoReplyStore).unsaved()).toBe(true);
  });

  describe("Hinweis über den Mails", () => {
    async function renderNote(...autoReplyAccounts: string[]) {
      commands.returns("settings", settingsState({ mail: { autoReplyAccounts } }));
      const result = await render(AutoReplyNote);
      await TestBed.inject(SettingsStore).load();
      await result.fixture.whenStable();
      return result;
    }

    it("fragt ohne Zustimmung nicht nach", async () => {
      await renderNote();
      await renderedNothing();
      expect(commands.count("auto_reply")).toBe(0);
    });

    it("fragt nicht für ein anderes Konto nach", async () => {
      await renderNote("user-2");
      expect(commands.count("auto_reply")).toBe(0);
    });

    it("vergisst eine widerrufene Zustimmung", async () => {
      await renderNote("user-2", ACCOUNT.id);
      await vi.waitFor(() =>
        expect(commands.savedSettings()?.mail.autoReplyAccounts).toEqual(["user-2"]),
      );
      await renderedNothing();
    });

    it("schaltet aus und behält den Text", async () => {
      commands.returns("auto_reply", ALWAYS);
      await renderNote(ACCOUNT.id);
      (await screen.findByRole("button", { name: "Ausschalten" })).click();
      await vi.waitFor(() => expect(saved()).toEqual(OFF));
      await vi.waitFor(() => renderedNothing());
    });

    it("sagt, wenn das Ausschalten scheitert", async () => {
      commands
        .returns("auto_reply", ALWAYS)
        .fails("save_auto_reply", { kind: "network", message: "offline" });
      await renderNote(ACCOUNT.id);
      (await screen.findByRole("button", { name: "Ausschalten" })).click();
      expect((await screen.findByRole("alert")).textContent).toContain("Keine Verbindung");
    });

    it("führt zum Abschnitt in den Einstellungen", async () => {
      commands.returns("auto_reply", ALWAYS);
      await renderNote(ACCOUNT.id);
      (await screen.findByRole("button", { name: "Ändern …" })).click();
      const workspace = TestBed.inject(WorkspaceStore);
      expect(workspace.area()).toBe("settings");
      expect(workspace.settingsRequest()?.section).toBe("settings-absence");
      workspace.select("mail");
      expect(workspace.settingsRequest()).toBeNull();
    });

    async function renderedNothing(): Promise<void> {
      expect(screen.queryByRole("group", { name: "Abwesenheitsnotiz" })).toBeNull();
    }
  });
});

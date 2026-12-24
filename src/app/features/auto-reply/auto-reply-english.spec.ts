import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, MockCommands, settingsState, signedIn, status } from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import type { AutoReply } from "./auto-reply-api";
import { describeReply, formProblem, toForm } from "./auto-reply-form";
import { AutoReplyNote } from "./auto-reply-note";
import { AutoReplySection } from "./auto-reply-section";

const NOW = new Date(2026, 11, 23, 10, 20);
const SCHEDULED: AutoReply = {
  mode: "scheduled",
  start: new Date(2026, 11, 24, 12).toISOString(),
  end: new Date(2027, 0, 4, 8).toISOString(),
  internalMessage: "<p>Ich bin im Urlaub</p>",
  externalMessage: "<p>Away</p>",
  externalAudience: "contacts",
};
const ALWAYS: AutoReply = { ...SCHEDULED, mode: "always", start: null, end: null };

describe("Abwesenheitsnotiz auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("settings", settingsState({ mail: { autoReplyAccounts: [ACCOUNT.id] } }));
  });

  afterEach(() => commands.clear());

  it("übersetzt das Formular, aber nicht den Text der Notiz", async () => {
    commands.returns("auto_reply", SCHEDULED);
    const { container, fixture } = await render(AutoReplySection, { inputs: { open: true } });
    await screen.findByLabelText("Reply automatically");
    await fixture.whenStable();
    expect(screen.getByLabelText<HTMLSelectElement>(/^Who outside/).selectedOptions[0].textContent.trim()).toBe(
      "Only my contacts",
    );
    expect(screen.getByRole("textbox", { name: "Reply text" }).textContent).toBe("Ich bin im Urlaub");
    container.querySelectorAll('[role="textbox"]').forEach((text) => text.replaceChildren());
    expect(germanIn(container)).toEqual([]);
  });

  it("bittet um die Zustimmung", async () => {
    const { container } = await render(AutoReplySection, { inputs: { open: true } });
    expect(await screen.findByRole("button", { name: "Give consent in the browser" })).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  it("erinnert über den Mails daran", async () => {
    commands.returns("auto_reply", ALWAYS);
    const { container } = await render(AutoReplyNote);
    await signedIn();
    await TestBed.inject(SettingsStore).load();
    const note = await screen.findByRole("group", { name: "Automatic reply" });
    expect(note.textContent).toContain("Your automatic reply is on until you turn it off.");
    expect(germanIn(container)).toEqual([]);
  });

  it("nennt Zeitraum und Fehler in ganzen Sätzen", () => {
    expect(describeReply(SCHEDULED, NOW)).toBe(
      "Your automatic reply starts tomorrow at 12:00 and ends on 4 January at 08:00.",
    );
    expect(describeReply(SCHEDULED, new Date(2026, 11, 28))).toBe(
      "Your automatic reply is on. It ends on 4 January at 08:00.",
    );
    expect(describeReply({ ...SCHEDULED, mode: "off" }, NOW)).toBe("Your automatic reply is off.");
    expect(formProblem({ ...toForm(SCHEDULED, NOW), startDate: "" }, NOW)).toBe(
      "Please enter a date and time for the start and end.",
    );
  });
});

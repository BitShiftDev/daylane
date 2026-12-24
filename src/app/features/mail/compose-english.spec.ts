import { render, screen, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  FOLDERS,
  MAILBOX,
  MockCommands,
  conversation,
  message,
  outboxItem,
  status,
} from "../../testing/mock-commands";
import { forwardSubject, replySubject } from "./compose-draft";
import { MailShell } from "./mail-shell";
import { sendTimes } from "./send-times";
import { conversationSubject } from "./subject";

describe("Schreiben auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, MAILBOX] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("suggest_recipients", [])
      .returns("suggest_people", [])
      .handles("queue_mail", () =>
        outboxItem({ subject: "Offer", nextAttemptAt: new Date(Date.now() + 10_000).toISOString() }),
      );
  });

  afterEach(() => commands.clear());

  async function openForm() {
    const { fixture } = await render(MailShell);
    (await screen.findByRole("button", { name: "New message" })).click();
    await fixture.whenStable();
    return { fixture, form: screen.getByRole("form", { name: "New message" }) };
  }

  function type(field: HTMLElement, value: string): void {
    (field as HTMLInputElement).value = value;
    field.dispatchEvent(new Event("input"));
    field.dispatchEvent(new Event("blur"));
  }

  it("zeigt Formular, Werkzeugleiste und „Später senden“ ohne deutsche Reste", async () => {
    const { fixture, form } = await openForm();
    within(form).getByRole("button", { name: "Bcc" }).click();
    within(form).getByRole("button", { name: "Send later" }).click();
    await fixture.whenStable();

    expect(within(form).getByRole("toolbar", { name: "Formatting: Message text" })).toBeTruthy();
    expect(within(form).getByTitle("Bold (Ctrl+B)")).toBeTruthy();
    expect(within(form).getByText("Ctrl+Enter")).toBeTruthy();
    expect(within(form).getByRole("option", { name: `${MAILBOX.email} (shared mailbox)` })).toBeTruthy();
    expect(within(form).getByLabelText("Time")).toBeTruthy();
    expect(germanIn(form)).toEqual([]);
  });

  it("nennt Fehler und meldet das Senden", async () => {
    const { fixture, form } = await openForm();
    type(within(form).getByRole("combobox", { name: "To" }), "nobody");
    await fixture.whenStable();
    expect(form.textContent).toContain("Not a valid email address: nobody");

    type(within(form).getByRole("combobox", { name: "To" }), "ben@example.org");
    type(within(form).getByRole("textbox", { name: "Subject" }), "Offer");
    await fixture.whenStable();
    within(form).getByRole("button", { name: "Send" }).click();
    await fixture.whenStable();
    expect(await screen.findByText("“Offer” will be sent shortly")).toBeTruthy();
  });

  it("setzt RE: und FW: und verdoppelt kein Kürzel der anderen Sprache", () => {
    expect(replySubject("Offer")).toBe("RE: Offer");
    expect(forwardSubject("Offer")).toBe("FW: Offer");
    expect(["AW: Offer", "Antw: Offer", "Re: Offer"].map(replySubject)).toEqual([
      "AW: Offer",
      "Antw: Offer",
      "Re: Offer",
    ]);
    expect(["WG: Offer", "Fwd: Offer"].map(forwardSubject)).toEqual(["WG: Offer", "Fwd: Offer"]);
    expect(forwardSubject("AW: Offer")).toBe("FW: AW: Offer");
    expect(conversationSubject("RE: AW: FW: WG: Offer")).toBe("Offer");
  });

  it("schlägt Zeiten zum Senden vor", () => {
    expect(sendTimes(new Date("2026-12-09T10:00")).map((t) => t.label)).toEqual([
      "Today at 18:00",
      "Tomorrow at 08:00",
      "On Monday at 08:00",
    ]);
  });

  describe("mit amerikanischem System", () => {
    inEnglish("en-US");

    it("nennt Uhrzeiten mit AM und PM", () => {
      const [first] = sendTimes(new Date("2026-12-09T10:00"));
      expect(first.label.replace(/\s/g, " ")).toBe("Today at 6:00 PM");
    });
  });
});

describe("Betreff auf Deutsch", () => {
  it("verdoppelt auch englische Kürzel nicht", () => {
    expect(["RE: Angebot", "Re: Angebot"].map(replySubject)).toEqual(["RE: Angebot", "Re: Angebot"]);
    expect(["FW: Angebot", "Fwd: Angebot"].map(forwardSubject)).toEqual(["FW: Angebot", "Fwd: Angebot"]);
    expect(replySubject(message({ subject: "FW: Angebot" }).subject)).toBe("AW: FW: Angebot");
  });
});

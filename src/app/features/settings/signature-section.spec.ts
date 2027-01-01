import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";
import type { Editor } from "@tiptap/core";

import {
  ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import type { Settings } from "./settings-api";
import { SettingsStore } from "./settings-store";
import { SIGNATURE_SAVE_DELAY_MS } from "./signature-editor";
import { SignatureSection } from "./signature-section";

const WORK = { id: "s-1", name: "Arbeit", html: "<p>Arbeit</p>" };
const SHORT = { id: "s-2", name: "Kurz", html: "<p>Alex</p>" };
const LIST = [WORK, SHORT];

describe("Signaturen in den Einstellungen", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns(
      "auth_status",
      status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }),
    );
  });

  afterEach(() => commands.clear());

  async function renderSection(mail: Partial<Settings["mail"]> = {}) {
    commands.returns("settings", settingsState({ mail }));
    const result = await render(SignatureSection);
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return {
      ...result,
      click: async (name: string) => {
        button(name).click();
        await result.fixture.whenStable();
      },
      rename: async (name: string) => {
        nameField().value = name;
        nameField().dispatchEvent(new Event("input"));
        await result.fixture.whenStable();
      },
    };
  }

  const button = (name: string) => screen.getByRole("button", { name });
  const nameField = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Name" });
  const text = () => screen.getByRole("textbox", { name: "Text der Signatur" });
  const write = (html: string) =>
    (text() as HTMLElement & { editor: Editor }).editor.commands.setContent(html, {
      emitUpdate: true,
    });
  const mail = () => TestBed.inject(SettingsStore).settings().mail;
  const choice = (label: string) => screen.getByLabelText<HTMLSelectElement>(label);
  const chosen = (label: string) => choice(label).selectedOptions[0].textContent.trim();

  it("legt die erste Signatur an, öffnet sie und macht sie zu beiden Vorgaben", async () => {
    const { click, rename } = await renderSection();
    expect(screen.queryByLabelText("Neue Mails")).toBeNull();
    expect(screen.getByText(new RegExp(`Noch keine Signatur.*${ACCOUNT.email}`))).toBeTruthy();

    await click("Neue Signatur");
    expect(document.activeElement).toBe(nameField());
    expect(nameField().value).toBe("Neue Signatur");
    expect(text().textContent).toBe("");

    await rename("Arbeit");
    write("<p>Viele Grüße</p>");
    nameField().dispatchEvent(new Event("focusout", { bubbles: true }));
    await vi.waitFor(() =>
      expect(commands.savedSettings()?.mail.signatureList).toEqual([
        { id: expect.any(String), name: "Arbeit", html: "<p>Viele Grüße</p>" },
      ]),
    );
    await vi.waitFor(() => expect(chosen("Neue Mails")).toBe("Arbeit"));
    expect(chosen("Antworten und Weiterleitungen")).toBe("Arbeit");
  });

  it("speichert kurz nach der letzten Eingabe von selbst", async () => {
    const { click, rename } = await renderSection({ signatureList: LIST });
    await click("Arbeit");
    vi.useFakeTimers();
    try {
      nameField().value = "Firma";
      nameField().dispatchEvent(new Event("input"));
      await vi.advanceTimersByTimeAsync(SIGNATURE_SAVE_DELAY_MS * 2);
    } finally {
      vi.useRealTimers();
    }
    expect(mail().signatureList[0].name).toBe("Firma");

    await rename("");
    await click("Firma");
    expect(button("(Ohne Namen)")).toBeTruthy();
  });

  it("vermischt beim schnellen Wechsel keine Texte", async () => {
    const { click } = await renderSection({ signatureList: LIST });
    await click("Arbeit");
    write("<p>Arbeit, neu</p>");
    button("Kurz").click();
    await vi.waitFor(() => expect(text().textContent).toBe("Alex"));
    expect(nameField().value).toBe("Kurz");
    write("<p>Alex N.</p>");
    button("Arbeit").click();
    await vi.waitFor(() => expect(text().textContent).toBe("Arbeit, neu"));
    await click("Arbeit");

    expect(screen.queryByRole("textbox", { name: "Name" })).toBeNull();
    expect(mail().signatureList).toEqual([
      { ...WORK, html: "<p>Arbeit, neu</p>" },
      { ...SHORT, html: "<p>Alex N.</p>" },
    ]);
  });

  it("legt eine kurz nach dem Tippen gelöschte nicht wieder an und nennt ihre Konten", async () => {
    const { click, fixture } = await renderSection({
      signatureList: LIST,
      signatureDefaults: {
        [ACCOUNT.id]: { newMail: WORK.id, replies: SHORT.id },
        [OTHER_ACCOUNT.id]: { newMail: null, replies: WORK.id },
        "user-9": { newMail: WORK.id, replies: null },
      },
    });
    await click("Arbeit");
    write("<p>Arbeit, neu</p>");
    await click("„Arbeit“ löschen");
    const question = screen.getByRole("group", { name: "Löschen bestätigen" });
    expect(question.textContent).toContain(
      `Sie ist Vorgabe für ${ACCOUNT.email}, ${OTHER_ACCOUNT.email} und ein abgemeldetes Konto.`,
    );
    within(question).getByRole("button", { name: "Löschen" }).click();
    await fixture.whenStable();
    await new Promise((done) => setTimeout(done, SIGNATURE_SAVE_DELAY_MS * 1.5));

    expect(mail().signatureList).toEqual([SHORT]);
    expect(document.activeElement).toBe(button("Neue Signatur"));
    expect(chosen("Neue Mails")).toBe("Keine");
    expect(chosen("Antworten und Weiterleitungen")).toBe("Kurz");
    TestBed.inject(SessionStore).show(OTHER_ACCOUNT.id);
    await fixture.whenStable();
    expect(chosen("Antworten und Weiterleitungen")).toBe("Keine");
  });

  it("fragt auch ohne Vorgabe nach, und „Abbrechen“ lässt alles stehen", async () => {
    const { click } = await renderSection({ signatureList: LIST });
    await click("„Kurz“ löschen");
    const question = screen.getByRole("group", { name: "Löschen bestätigen" });
    expect(question.textContent).toContain("Signatur „Kurz“ löschen?");
    expect(question.textContent).not.toContain("Vorgabe");
    await click("Abbrechen");
    expect(mail().signatureList).toEqual(LIST);
  });

  it("zeigt und ändert die Vorgaben des gezeigten Kontos; eine offene Signatur bleibt offen", async () => {
    const { click, fixture } = await renderSection({
      signatureList: LIST,
      signatureDefaults: { [ACCOUNT.id]: { newMail: WORK.id, replies: WORK.id } },
    });
    await click("Kurz");
    write("<p>Alex N.</p>");
    TestBed.inject(SessionStore).show(OTHER_ACCOUNT.id);
    await fixture.whenStable();

    expect(text().textContent).toBe("Alex N.");
    expect(screen.getByText(new RegExp(`Die Vorgaben gelten für ${OTHER_ACCOUNT.email}`))).toBeTruthy();
    expect(chosen("Neue Mails")).toBe("Keine");
    const field = choice("Neue Mails");
    field.value = SHORT.id;
    field.dispatchEvent(new Event("change"));
    await fixture.whenStable();

    expect(mail().signatureDefaults).toEqual({
      [ACCOUNT.id]: { newMail: WORK.id, replies: WORK.id },
      [OTHER_ACCOUNT.id]: { newMail: SHORT.id, replies: null },
    });
  });

  it("speichert beim Verlassen der Seite", async () => {
    const { click, fixture } = await renderSection({ signatureList: LIST });
    await click("Arbeit");
    write("<p>Arbeit, neu</p>");
    fixture.destroy();
    expect(mail().signatureList[0].html).toBe("<p>Arbeit, neu</p>");
  });
});

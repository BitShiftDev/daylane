import { TestBed } from "@angular/core/testing";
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
import { ComposeStore } from "./compose-store";
import { MailShell } from "./mail-shell";
import { SUGGEST_DELAY_MS } from "./recipient-field";
import { OUTBOX_CHANGED_EVENT } from "./outbox-store";

async function renderShell() {
  const result = await render(MailShell);
  await screen.findByRole("navigation", { name: "Ordner" });
  await result.fixture.whenStable();
  return result;
}

/** Empfängerzeilen sind Comboboxen, der Betreff ein einfaches Textfeld. */
function field(name: string): HTMLInputElement {
  const role = name === "Betreff" ? "textbox" : "combobox";
  return screen.getByRole(role, { name }) as HTMLInputElement;
}

function type(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event("input"));
  input.dispatchEvent(new Event("blur"));
}

describe("Mail schreiben", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("suggest_recipients", [])
      .returns("suggest_people", []);
  });

  afterEach(() => commands.clear());

  it("legt eine neue Mail mit gelesenen Empfängern in die Outbox", async () => {
    commands.returns("queue_mail", outboxItem());
    const { fixture } = await renderShell();

    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();
    const reader = screen.getByRole("region", { name: "Lesebereich" });
    expect(within(reader).getByRole("heading", { name: "Neue Mail" })).toBeTruthy();
    expect(within(reader).getByRole("textbox", { name: "Text der Mail" })).toBeTruthy();

    type(field("An"), '"Berger, Anna" <anna.berger@example.org>; ben@example.org');
    type(field("Betreff"), "Termin am Dienstag");
    commands.returns("outbox_items", [outboxItem()]);
    within(reader).getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "queue_mail")?.args).toEqual({
      mail: {
        id: null,
        kind: "new",
        sourceMessageId: null,
        subject: "Termin am Dienstag",
        to: [
          { name: "Berger, Anna", address: "anna.berger@example.org" },
          { name: null, address: "ben@example.org" },
        ],
        cc: [],
        bcc: [],
        bodyHtml: "",
        sendAt: null,
      },
    });
    expect(within(reader).queryByRole("heading", { name: "Neue Mail" })).toBeNull();
    const outbox = screen.getByRole("list", { name: /Postausgang/ });
    expect(outbox.textContent).toContain("Termin am Dienstag");
    expect(outbox.textContent).toContain("Wird gesendet");
  });

  it("sendet nicht ohne Empfänger und meldet falsche Adressen", async () => {
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    screen.getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();
    expect(screen.getByText("Bitte mindestens einen Empfänger angeben.")).toBeTruthy();

    type(field("An"), "anna");
    await fixture.whenStable();
    screen.getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();

    expect(screen.getByText("Keine gültige Mailadresse: anna")).toBeTruthy();
    expect(field("An").getAttribute("aria-invalid")).toBe("true");
    expect(commands.count("queue_mail")).toBe(0);
  });

  it("übernimmt einen Adressvorschlag in die Empfängerzeile und sendet an ihn", async () => {
    commands
      .handles("suggest_recipients", ({ query }) =>
        query === "ann"
          ? [{ name: "Anna Berger", address: "anna.berger@example.org", source: "contact" }]
          : [],
      )
      .returns("queue_mail", outboxItem());
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();

    const to = field("An");
    to.focus();
    to.value = "ann";
    to.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await fixture.whenStable();
    await new Promise((r) => setTimeout(r, SUGGEST_DELAY_MS + 30));
    await fixture.whenStable();
    const suggestions = screen.getByRole("listbox", { name: "Adressvorschläge" });
    within(suggestions).getByRole("option", { name: /Anna Berger/ }).click();
    await fixture.whenStable();
    expect(to.value).toBe("Anna Berger <anna.berger@example.org>, ");

    type(field("Betreff"), "Kurze Frage");
    screen.getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "queue_mail")?.args["mail"]).toMatchObject({
      to: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
      subject: "Kurze Frage",
    });
  });

  it("antwortet mit Absender und Betreff aus der Mail", async () => {
    commands.returns("queue_mail", outboxItem({ kind: "reply" }));
    const { fixture } = await renderShell();
    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();

    screen.getByRole("button", { name: "Antworten" }).click();
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Antworten" })).toBeTruthy();
    expect(field("An").value).toBe("Anna Berger <anna.berger@example.org>");
    expect(field("Betreff").value).toBe("AW: Abstimmung Projektplan Q1");
    expect(screen.getByText(/wird unter deinem Text zitiert/)).toBeTruthy();

    screen.getByRole("button", { name: "Senden" }).click();
    await fixture.whenStable();
    const mail = commands.calls.find((c) => c.cmd === "queue_mail")?.args["mail"];
    expect(mail).toMatchObject({ kind: "reply", sourceMessageId: "msg-1" });
  });

  it("verwirft das Formular und zeigt wieder die Mail", async () => {
    const { fixture } = await renderShell();
    (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!.click();
    await fixture.whenStable();
    screen.getByRole("button", { name: "Mehr" }).click();
    await fixture.whenStable();
    screen.getByRole("menuitem", { name: "Weiterleiten" }).click();
    await fixture.whenStable();
    expect(field("Betreff").value).toBe("WG: Abstimmung Projektplan Q1");

    screen.getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("heading", { name: "Weiterleiten" })).toBeNull();
    expect(screen.getByTitle("Mailtext")).toBeTruthy();
  });

  it("zeigt die Ablehnung des Anbieters und versucht auf Wunsch erneut", async () => {
    commands
      .returns("outbox_items", [
        outboxItem({ status: "failed", attempts: 1, lastError: "Ungültiger Empfänger" }),
      ])
      .returns("retry_outbox_item", null);
    const { fixture } = await renderShell();

    const outbox = screen.getByRole("list", { name: /Postausgang/ });
    expect(outbox.textContent).toContain("Abgelehnt: Ungültiger Empfänger");
    commands.returns("outbox_items", [outboxItem({ attempts: 1 })]);
    within(outbox).getByRole("button", { name: "Erneut versuchen" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "retry_outbox_item")?.args).toEqual({
      id: "out-1",
    });
    expect(screen.getByRole("list", { name: /Postausgang/ }).textContent).toContain(
      "Wartet auf Verbindung",
    );
  });

  it("fragt nach, wenn unklar ist, ob eine Mail hinausging", async () => {
    commands
      .returns("outbox_items", [outboxItem({ status: "unclear", attempts: 1 })])
      .returns("confirm_outbox_item", null);
    const { fixture } = await renderShell();

    const outbox = screen.getByRole("list", { name: /Postausgang/ });
    expect(outbox.textContent).toContain("Unklar, ob diese Mail hinausging");
    const names = within(outbox).getAllByRole("button").map((b) => b.textContent?.trim());
    expect(names).toEqual(["Erneut senden", "Als gesendet ablegen", "Verwerfen"]);

    commands.returns("outbox_items", []);
    within(outbox).getByRole("button", { name: "Als gesendet ablegen" }).click();
    await fixture.whenStable();
    expect(commands.calls.find((c) => c.cmd === "confirm_outbox_item")?.args).toEqual({
      id: "out-1",
    });
    expect(commands.count("retry_outbox_item")).toBe(0);
    expect(screen.queryByRole("list", { name: /Postausgang/ })).toBeNull();
  });

  it("sagt bei einer gesendeten Mail, dass nur die Kopie fehlt", async () => {
    const sent = { accepted: true, attempts: 1, lastError: "Postfach voll" };
    commands.returns("outbox_items", [
      outboxItem({ id: "a", ...sent }),
      outboxItem({ id: "b", ...sent, status: "failed" }),
    ]);
    await renderShell();
    const [waiting, failed] = within(
      screen.getByRole("list", { name: /Postausgang/ }),
    ).getAllByRole("listitem");
    expect(waiting.textContent).toContain("Gesendet. Die Kopie in „Gesendet“ fehlt noch.");
    expect(within(waiting).getByTitle("Postfach voll")).toBeTruthy();
    expect(failed.textContent).toContain("Gesendet, aber ohne Kopie in „Gesendet“: Postfach voll");
    // „Verwerfen“ klänge, als ließe sich die Mail noch aufhalten.
    for (const row of [waiting, failed]) {
      expect(within(row).queryByRole("button", { name: "Verwerfen" })).toBeNull();
      expect(within(row).getByRole("button", { name: "Auf Kopie verzichten" })).toBeTruthy();
    }
  });

  it("aktualisiert den Postausgang, wenn der Kern eine Mail gesendet hat", async () => {
    commands.returns("outbox_items", [outboxItem()]);
    const { fixture } = await renderShell();
    expect(screen.getByRole("list", { name: /Postausgang/ })).toBeTruthy();

    commands.returns("outbox_items", []);
    await commands.emit(OUTBOX_CHANGED_EVENT);
    await fixture.whenStable();

    expect(screen.queryByRole("list", { name: /Postausgang/ })).toBeNull();
  });

  it("bleibt beim Schließen offen, wenn sich der Entwurf nicht speichern lässt", async () => {
    commands.fails("save_draft", { kind: "other", message: "Der Datenträger ist voll." });
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Neue Mail" }).click();
    await fixture.whenStable();
    type(field("Betreff"), "Termin am Dienstag");
    await fixture.whenStable();

    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("Der Datenträger ist voll.");
    expect(field("Betreff").value).toBe("Termin am Dienstag");

    commands.returns("save_draft", "out-1");
    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Neue Mail" })).toBeNull());
  });

  it("bietet eine verdrängte Mail wieder an, die sich nicht speichern ließ", async () => {
    commands.fails("save_draft", { kind: "other", message: "Der Datenträger ist voll." });
    const { fixture } = await renderShell();
    const compose = TestBed.inject(ComposeStore);
    compose.openNew();
    await fixture.whenStable();
    type(field("Betreff"), "Termin am Dienstag");
    await fixture.whenStable();

    compose.openNew();
    (await screen.findByRole("button", { name: "Wieder öffnen" })).click();
    await fixture.whenStable();

    expect(field("Betreff").value).toBe("Termin am Dienstag");
    expect(compose.stranded()).toEqual([]);
  });

  it("zeigt eine offene Mail nach einem Wechsel des Bereichs weiter", async () => {
    commands.returns("save_draft", "out-1");
    const { fixture } = await renderShell();
    const compose = TestBed.inject(ComposeStore);
    compose.openNew();
    await fixture.whenStable();
    type(field("Betreff"), "Termin am Dienstag");
    await fixture.whenStable();
    fixture.destroy();

    await waitFor(() => expect(compose.draft()?.outboxId).toBe("out-1"));
    expect(compose.draft()?.subject).toBe("Termin am Dienstag");
  });

  it("holt eine verworfene Mail zurück, die sich nicht speichern ließ", async () => {
    commands.fails("save_draft", { kind: "other", message: "Der Datenträger ist voll." });
    const { fixture } = await renderShell();
    const compose = TestBed.inject(ComposeStore);
    compose.openNew();
    await fixture.whenStable();
    type(field("Betreff"), "Termin am Dienstag");
    await fixture.whenStable();
    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    await screen.findByText(/Der Datenträger ist voll/);

    screen.getByRole("button", { name: "Verwerfen" }).click();
    await waitFor(() => expect(compose.draft()).toBeNull());
    expect(compose.stranded()).toEqual([]);
    compose.restoreDiscarded();
    await fixture.whenStable();

    expect(field("Betreff").value).toBe("Termin am Dienstag");
  });
});

import { render, screen, waitFor, within } from "@testing-library/angular";

import { FOLDERS, MockCommands, detail, message, signedIn } from "../../testing/mock-commands";
import { ConversationView } from "./conversation-view";

const THREAD = [
  message({ id: "a", isRead: true, receivedAt: "2026-12-07T08:00:00Z" }),
  message({ id: "b", isRead: false, receivedAt: "2026-12-07T09:00:00Z" }),
  message({ id: "c", isRead: true, receivedAt: "2026-12-07T10:00:00Z" }),
];

describe("ConversationView", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands().returns("message_detail", detail());
  });

  afterEach(() => commands.clear());

  function expansion(): string[] {
    return screen
      .getAllByRole("listitem")
      .map((li) => li.querySelector("app-thread-message"))
      .map((el) => (el?.classList.contains("expanded") ? "offen" : "zu"));
  }

  async function renderThread(messages = THREAD) {
    const result = await render(ConversationView, {
      inputs: { messages, folderId: "inbox-id", folders: FOLDERS },
    });
    await signedIn();
    return result;
  }

  it("klappt anfangs die neueste und alle ungelesenen Mails auf", async () => {
    await renderThread();

    expect(expansion()).toEqual(["zu", "offen", "offen"]);
  });

  it("behält die Wahl, wenn eine Mail zur Konversation hinzukommt", async () => {
    const { fixture } = await renderThread();
    const last = screen.getAllByRole("listitem")[2];
    within(last).getByRole("button", { expanded: true }).click();
    await fixture.whenStable();
    expect(expansion()).toEqual(["zu", "offen", "zu"]);

    fixture.componentRef.setInput("messages", [
      ...THREAD,
      message({ id: "d", isRead: true, receivedAt: "2026-12-08T10:00:00Z" }),
    ]);
    await fixture.whenStable();

    expect(expansion()).toEqual(["zu", "offen", "zu", "offen"]);
  });

  it("beginnt bei einer anderen Konversation neu", async () => {
    const { fixture } = await renderThread();

    fixture.componentRef.setInput("messages", [
      message({ id: "x", isRead: true }),
      message({ id: "y", isRead: true }),
    ]);
    await fixture.whenStable();

    expect(expansion()).toEqual(["zu", "offen"]);
  });

  it("zeigt eine einzelne Mail ohne Klappknopf und mit ihrem Betreff", async () => {
    await renderThread([message({ subject: "AW: Frage" })]);

    expect(screen.getByRole("heading").textContent).toBe("AW: Frage");
    expect(screen.queryByRole("button", { expanded: true })).toBeNull();
    expect(screen.queryByText(/Mails in dieser Konversation/)).toBeNull();
  });

  it("meldet auf Wunsch, wessen Name angeklickt wurde, ohne die Mail zuzuklappen", async () => {
    const opened: unknown[] = [];
    await render(ConversationView, {
      inputs: { messages: THREAD, folderId: "inbox-id", folders: FOLDERS, linksPeople: true },
      on: { personOpened: (person) => opened.push(person) },
    });
    const last = screen.getAllByRole("listitem")[2];
    within(last).getByRole("button", { name: "Anna Berger" }).click();
    (await within(last).findByRole("button", { name: "Alex Neumann" })).click();

    expect(opened).toEqual([
      { name: "Anna Berger", address: "anna.berger@example.org" },
      { name: "Alex Neumann", address: "alex.neumann@example.org" },
    ]);
    expect(expansion()).toEqual(["zu", "offen", "offen"]);
  });

  it("zeigt Bilder, die an der Mail hängen, im Text", async () => {
    const url = "data:image/png;base64,iVBORw0KGgo=";
    commands
      .returns(
        "message_detail",
        detail({ body: { contentType: "html", content: '<img src="cid:logo@example.org">' } }),
      )
      .returns("message_inline_images", [{ contentId: "logo@example.org", url }]);
    const { fixture } = await renderThread([message()]);

    await waitFor(() => {
      const frame = (fixture.nativeElement as HTMLElement).querySelector("iframe");
      expect(frame?.getAttribute("srcdoc") ?? frame?.srcdoc).toContain(url);
    });
  });

  it("fragt nur nach Bildern, wenn der Text welche einbindet", async () => {
    const { fixture } = await renderThread([message()]);
    await fixture.whenStable();

    expect(commands.count("message_detail")).toBe(1);
    expect(commands.count("message_inline_images")).toBe(0);
  });

  it("druckt eine ältere Mail über ihre eigenen Knöpfe", async () => {
    commands.returns("print_mail", true);
    const { fixture } = await renderThread([
      message({ id: "a", subject: "Älter", isRead: false }),
      message({ id: "b", subject: "Neuer" }),
    ]);
    within(screen.getAllByRole("listitem")[0]).getByRole("button", { name: "Drucken" }).click();
    await fixture.whenStable();

    const [printed] = commands.calls.filter((c) => c.cmd === "print_mail");
    expect(printed.args["html"]).toContain("<h1>Älter</h1>");
  });

  it("druckt die neueste Mail auch zugeklappt und nennt die Anhänge", async () => {
    commands
      .returns("print_mail", true)
      .returns("message_attachments", [
        { id: "1", name: "Plan.pdf", kind: "file", size: 10 },
      ]);
    const { fixture } = await renderThread([
      message({ id: "a" }),
      message({ id: "b", hasAttachments: true }),
    ]);
    screen.getAllByRole("button", { expanded: true }).at(-1)!.click();
    await fixture.whenStable();
    fixture.componentInstance.print("paper");
    await fixture.whenStable();

    const [printed] = commands.calls.filter((c) => c.cmd === "print_mail");
    expect(printed.args["html"]).toContain("Hallo zusammen");
    expect(printed.args["html"]).toContain("Plan.pdf");
  });

  it("sichert ein PDF und bietet an, es zu öffnen", async () => {
    commands
      .returns("save_mail_pdf", { path: "/d/Mail.pdf", name: "Mail.pdf", canOpen: true })
      .returns("open_saved_file", null);
    const { fixture } = await renderThread([message({ id: "a", subject: "Beleg" })]);
    screen.getByRole("button", { name: "PDF sichern" }).click();
    await fixture.whenStable();

    const [saved] = commands.calls.filter((c) => c.cmd === "save_mail_pdf");
    expect(saved.args["name"]).toMatch(/^2026-12-08 Beleg$/);
    expect(screen.getByText("„Mail.pdf“ liegt im Download-Ordner.")).toBeTruthy();
    screen.getByRole("button", { name: "Öffnen" }).click();
    await fixture.whenStable();
    expect(commands.calls.at(-1)).toMatchObject({
      cmd: "open_saved_file",
      args: { path: "/d/Mail.pdf", reveal: false },
    });
  });

  it("sagt, warum das Drucken nicht ging", async () => {
    commands.fails("print_mail", { kind: "other", message: "Drucken fehlgeschlagen: kein Papier" });
    const { fixture } = await renderThread([message({ id: "a" })]);
    fixture.componentInstance.print("paper");
    await fixture.whenStable();
    expect(screen.getByRole("alert").textContent).toContain("kein Papier");
  });
});

import { render, screen, waitFor, within } from "@testing-library/angular";

import { FOLDERS, MockCommands, detail, message } from "../../testing/mock-commands";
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
    return render(ConversationView, {
      inputs: { messages, folderId: "inbox-id", folders: FOLDERS },
    });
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
});

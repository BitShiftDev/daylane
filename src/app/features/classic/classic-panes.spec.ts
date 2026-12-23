import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  message,
  status,
} from "../../testing/mock-commands";
import { ComposeStore } from "../mail/compose-store";
import { MailShell } from "../mail/mail-shell";

/** Meldet sofort eine Größe; die Breite kommt aus `clientWidth`. */
class FakeResizeObserver {
  constructor(private readonly callback: () => void) {}
  observe(): void {
    this.callback();
  }
  unobserve(): void {}
  disconnect(): void {}
}

describe("Spalten der klassischen Oberfläche", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("sync_folder", 0)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1);
  });

  afterEach(() => {
    commands.clear();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  async function renderAt(width: number) {
    vi.stubGlobal("ResizeObserver", FakeResizeObserver);
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(width);
    const result = await render(MailShell);
    const row = (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!;
    await result.fixture.whenStable();
    return { ...result, row, host: result.fixture.nativeElement as HTMLElement };
  }

  function key(target: HTMLElement, name: string) {
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }),
    );
  }

  it("wechselt im engen Fenster zwischen Liste und Mail und führt den Fokus mit", async () => {
    const { fixture, host, row } = await renderAt(844);
    expect(host.classList).toContain("narrow");
    expect(host.classList).not.toContain("detail-shown");

    row.focus();
    key(row, "ArrowDown");
    await fixture.whenStable();
    expect(host.classList).not.toContain("detail-shown");

    key(row, "Enter");
    await fixture.whenStable();
    expect(host.classList).toContain("detail-shown");
    const back = host.querySelector<HTMLElement>(".back")!;
    expect(back.textContent).toContain("Posteingang");

    back.focus();
    back.click();
    await fixture.whenStable();
    expect(host.classList).not.toContain("detail-shown");
    expect(document.activeElement?.getAttribute("role")).toBe("option");

    // Dieselbe Mail noch einmal öffnen.
    row.click();
    await fixture.whenStable();
    expect(host.classList).toContain("detail-shown");
  });

  it("behält den Fokus in der sichtbaren Spalte, wenn die offene Mail weggeräumt ist", async () => {
    const second = message({
      id: "m-2",
      conversationId: "c-2",
      fromName: "Ben Hoff",
      subject: "Zweite Mail",
    });
    commands.returns("folder_conversations", [
      conversation(),
      conversation(second),
    ]);
    const { fixture, host, row } = await renderAt(844);
    row.click();
    await fixture.whenStable();
    const archive = screen.getByRole("button", { name: /^Archivieren/ });
    archive.focus();
    archive.click();
    await vi.waitFor(() =>
      expect(host.querySelector(".reader")?.textContent).toContain("Zweite Mail"),
    );
    await vi.waitFor(() => expect(document.activeElement).toBe(host.querySelector(".back")));
  });

  it("hält eine angefangene Mail offen, während die Liste zu sehen ist", async () => {
    const { fixture, host } = await renderAt(844);
    TestBed.inject(ComposeStore).openNew();
    await fixture.whenStable();
    expect(host.classList).toContain("detail-shown");

    host.querySelector<HTMLElement>(".back")!.click();
    await fixture.whenStable();
    expect(host.classList).not.toContain("detail-shown");

    screen.getByText(/Weiter an der offenen Mail/).click();
    await fixture.whenStable();
    expect(host.classList).toContain("detail-shown");
  });

  it("ändert die Breite der Liste per Tastatur, höchstens bis zur Grenze", async () => {
    const { fixture, host } = await renderAt(1228);
    expect(host.classList).not.toContain("narrow");
    const divider = screen.getByRole("separator", { name: "Breite der Mailliste" });
    expect(divider.getAttribute("aria-valuenow")).toBe("360");

    key(divider, "ArrowRight");
    await fixture.whenStable();
    expect(divider.getAttribute("aria-valuenow")).toBe("376");
    expect(commands.savedSettings()?.classic.listWidth).toBe(376);

    key(divider, "End");
    await fixture.whenStable();
    expect(divider.getAttribute("aria-valuenow")).toBe(divider.getAttribute("aria-valuemax"));

    divider.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await fixture.whenStable();
    expect(commands.savedSettings()?.classic.listWidth).toBe(360);
  });
});

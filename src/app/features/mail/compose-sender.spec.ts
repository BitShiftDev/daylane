import { ApplicationRef, Component, inject } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  OTHER_ACCOUNT,
  detail,
  message,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";

/** Das offene Formular, wie der Lesebereich es einbindet. */
@Component({
  imports: [ComposeForm],
  template: `
    @for (draft of compose.open(); track draft.id) {
      <app-compose-form [draft]="draft" />
    }
  `,
})
class Host {
  protected readonly compose = inject(ComposeStore);
}

describe("Absender einer Mail", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }))
      .returns(
        "settings",
        settingsState({
          mail: {
            signatures: { [ACCOUNT.id]: "<p>Alex, Arbeit</p>", [OTHER_ACCOUNT.id]: "<p>Alex</p>" },
          },
        }),
      )
      .returns("mail_folders", FOLDERS)
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("save_draft", "d-1")
      .returns("change_draft_sender", null)
      .returns("discard_outbox_item", null);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function openForm(open: (compose: ComposeStore) => void) {
    const { fixture } = await render(Host);
    await TestBed.inject(SettingsStore).load();
    await signedIn();
    const compose = TestBed.inject(ComposeStore);
    open(compose);
    await fixture.whenStable();
    return compose;
  }

  async function writeSubject(value: string): Promise<void> {
    const subject = screen.getByLabelText<HTMLInputElement>("Betreff");
    subject.value = value;
    subject.dispatchEvent(new Event("input"));
    await TestBed.inject(ApplicationRef).whenStable();
  }

  function choose(accountId: string): void {
    const from = screen.getByLabelText<HTMLSelectElement>("Von");
    from.value = accountId;
    from.dispatchEvent(new Event("change"));
  }

  it("zieht den gespeicherten Entwurf um und tauscht die Signatur", async () => {
    const compose = await openForm((c) => c.openNew());
    await writeSubject("Angebot");

    choose(OTHER_ACCOUNT.id);
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(OTHER_ACCOUNT.id));

    expect(commands.calls.find((c) => c.cmd === "change_draft_sender")).toMatchObject({
      accountId: ACCOUNT.id,
      args: { id: "d-1", senderId: OTHER_ACCOUNT.id },
    });
    expect(compose.draft()).toMatchObject({ subject: "Angebot", outboxId: "d-1" });
    expect(compose.draft()!.body).toContain("<p>Alex</p>");
    expect(compose.draft()!.body).not.toContain("Arbeit");
  });

  it("bleibt beim alten Konto, wenn der Umzug scheitert", async () => {
    commands.fails("change_draft_sender", { kind: "other", message: "Der Datenträger ist voll." });
    const compose = await openForm((c) => c.openNew());
    await writeSubject("Angebot");

    choose(OTHER_ACCOUNT.id);

    expect(await screen.findByText(/Der Datenträger ist voll/)).toBeTruthy();
    expect(compose.draft()?.accountId).toBe(ACCOUNT.id);
    expect(screen.getByLabelText<HTMLSelectElement>("Von").value).toBe(ACCOUNT.id);
  });

  it("antwortet immer aus dem Konto der Mail", async () => {
    await openForm((c) => c.openFor("reply", message(), detail()));
    expect(screen.queryByLabelText("Von")).toBeNull();
    expect(screen.getByText(ACCOUNT.email)).toBeTruthy();
  });

  it("nennt den Absender mit nur einem Konto nicht", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    await openForm((c) => c.openNew());
    expect(screen.queryByText("Von")).toBeNull();
  });
});

import { ApplicationRef, Component, inject } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";
import type { Editor } from "@tiptap/core";

import {
  ACCOUNT,
  FOLDERS,
  GOOGLE_ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  detail,
  message,
  outboxItem,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { AUTOSAVE_DELAY_MS, ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import type { OutgoingMail } from "./mail-api";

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
            signatureList: [
              { id: "s-1", name: "Arbeit", html: "<p>Alex, Arbeit</p>" },
              { id: "s-2", name: "Privat", html: "<p>Alex</p>" },
            ],
            signatureDefaults: {
              [ACCOUNT.id]: { newMail: "s-1", replies: null },
              [OTHER_ACCOUNT.id]: { newMail: "s-2", replies: null },
            },
          },
        }),
      )
      .returns("mail_folders", FOLDERS)
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("save_draft", "d-1")
      .returns("change_draft_sender", null)
      .returns("queue_mail", outboxItem())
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

  /** Der Text, wie er im Editor zu sehen ist. */
  const shownText = () => screen.getByRole("textbox", { name: "Text der Mail" });
  const editor = () => (shownText() as HTMLElement & { editor: Editor }).editor;
  const sentMail = () => commands.calls.find((c) => c.cmd === "queue_mail");

  async function writeTo(address: string): Promise<void> {
    const to = screen.getByRole<HTMLInputElement>("combobox", { name: "An" });
    to.value = address;
    to.dispatchEvent(new Event("input"));
    await TestBed.inject(ApplicationRef).whenStable();
  }

  it.each(["", "Bis morgen"])("sendet den gezeigten Text mit neuer Signatur, danach getippt: „%s“", async (typed) => {
    const compose = await openForm((c) => c.openNew());
    await writeTo("anna.berger@example.org");
    editor().commands.insertContentAt(1, "Hallo ");

    choose(OTHER_ACCOUNT.id);
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(OTHER_ACCOUNT.id));
    await TestBed.inject(ApplicationRef).whenStable();
    expect(shownText().textContent).toBe("Hallo Alex");
    if (typed) {
      editor().commands.insertContentAt(7, typed);
    }
    const shown = editor().getHTML();
    screen.getByRole("button", { name: "Senden" }).click();

    await vi.waitFor(() => expect(sentMail()).toBeTruthy());
    expect(sentMail()?.accountId).toBe(OTHER_ACCOUNT.id);
    const { bodyHtml } = sentMail()!.args["mail"] as OutgoingMail;
    expect(bodyHtml).toBe(shown);
    expect(bodyHtml).toContain(`${typed}</p><p>Alex</p>`);
  });

  it("sendet aus dem neuen Konto, auch wenn der Wechsel beim Senden noch läuft", async () => {
    await openForm((c) => c.openNew());
    await writeTo("anna.berger@example.org");

    choose(OTHER_ACCOUNT.id);
    screen.getByRole("button", { name: "Senden" }).click();

    await vi.waitFor(() => expect(sentMail()).toBeTruthy());
    expect(sentMail()?.accountId).toBe(OTHER_ACCOUNT.id);
    expect((sentMail()!.args["mail"] as OutgoingMail).bodyHtml).toBe("<p></p><p>Alex</p>");
  });

  it("sendet nicht, wenn der laufende Wechsel scheitert", async () => {
    commands.fails("change_draft_sender", { kind: "other", message: "Der Datenträger ist voll." });
    await openForm((c) => c.openNew());
    await writeTo("anna.berger@example.org");

    choose(OTHER_ACCOUNT.id);
    const send = screen.getByRole<HTMLButtonElement>("button", { name: "Senden" });
    send.click();

    expect(await screen.findByText(/Der Datenträger ist voll/)).toBeTruthy();
    await TestBed.inject(ApplicationRef).whenStable();
    expect(send.disabled).toBe(false);
    expect(sentMail()).toBeUndefined();
    expect(shownText().textContent).toContain("Arbeit");
  });

  it("nimmt bei zwei schnellen Wechseln den letzten", async () => {
    const compose = await openForm((c) => c.openNew());
    await writeSubject("Angebot");

    choose(OTHER_ACCOUNT.id);
    choose(ACCOUNT.id);
    await vi.waitFor(() =>
      expect(commands.calls.filter((c) => c.cmd === "change_draft_sender")).toHaveLength(2),
    );
    await TestBed.inject(ApplicationRef).whenStable();

    expect(compose.draft()?.accountId).toBe(ACCOUNT.id);
    expect(shownText().textContent).toBe("Alex, Arbeit");
  });

  it("macht aus einem leeren Formular keinen Entwurf, auch nicht mit „Rückgängig“", async () => {
    const compose = await openForm((c) => c.openNew());
    choose(OTHER_ACCOUNT.id);
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(OTHER_ACCOUNT.id));
    await TestBed.inject(ApplicationRef).whenStable();
    vi.useFakeTimers();
    try {
      for (const signature of ["Alex", "Alex, Arbeit"]) {
        expect(shownText().textContent).toBe(signature);
        await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS * 2);
        editor().commands.undo();
      }
      await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS * 2);
    } finally {
      vi.useRealTimers();
    }
    screen.getByRole("button", { name: "Schließen und als Entwurf behalten" }).click();
    await TestBed.inject(ApplicationRef).whenStable();
    expect(commands.calls.some((c) => c.cmd === "save_draft")).toBe(false);
  });

  it("behält eine geänderte Signatur", async () => {
    const compose = await openForm((c) => c.openNew());
    editor().commands.insertContentAt(editor().state.doc.content.size - 1, " (Vertretung)");
    choose(OTHER_ACCOUNT.id);
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(OTHER_ACCOUNT.id));
    expect(shownText().textContent).toContain("Alex, Arbeit (Vertretung)");
  });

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

  it("bietet ein Google-Konto nicht an und schreibt statt aus ihm aus einem anderen", async () => {
    commands
      .returns("auth_status", status({ accounts: [GOOGLE_ACCOUNT, ACCOUNT] }))
      .returns("settings", settingsState({ general: { lastAccount: GOOGLE_ACCOUNT.id } }));
    const compose = await openForm((c) => c.openNew());
    expect(compose.draft()?.accountId).toBe(ACCOUNT.id);
    const from = screen.getByLabelText<HTMLSelectElement>("Von");
    expect([...from.options].map((o) => o.value)).toEqual([ACCOUNT.id]);
  });

  it("öffnet keine neue Mail, wenn kein Konto senden kann", async () => {
    commands.returns("auth_status", status({ accounts: [GOOGLE_ACCOUNT] }));
    const compose = await openForm((c) => c.openNew());
    expect(compose.canWrite()).toBe(false);
    expect(compose.draft()).toBeNull();
  });
});

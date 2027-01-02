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
  folder,
  message,
  outboxItem,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import type { SignedInAccount } from "../account/account-api";
import { SessionStore } from "../account/session-store";
import { SettingsStore } from "../settings/settings-store";
import { AUTOSAVE_DELAY_MS, ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import { MailActionsStore } from "./mail-actions-store";
import type { DraftItem, OutgoingMail } from "./mail-api";
import { MailStore, mergeDrafts } from "./mail-store";

/** Ein Konto, aus dem nichts hinausgeht. */
const READING: SignedInAccount = {
  ...GOOGLE_ACCOUNT,
  capabilities: { ...GOOGLE_ACCOUNT.capabilities, sends: false },
};
/** Ein zweites bei Google. */
const OTHER_GMAIL: SignedInAccount = {
  ...GOOGLE_ACCOUNT,
  id: "google-2",
  email: "chor@mail.example",
};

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
      .returns("mail_folders", [...FOLDERS, folder({ id: "drafts-id", role: "drafts" })])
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

  it.each([
    ["zu einem Google-Konto", ACCOUNT, GOOGLE_ACCOUNT],
    ["zwischen zwei Google-Konten", GOOGLE_ACCOUNT, OTHER_GMAIL],
  ])("zieht samt Signatur um und bleibt dabei der offene Entwurf: %s", async (_, from, to) => {
    commands
      .returns("auth_status", status({ accounts: [from, to] }))
      .returns(
        "settings",
        settingsState({
          general: { lastAccount: from.id },
          mail: {
            signatureList: [
              { id: "s-1", name: "Alt", html: "<p>Alte Signatur</p>" },
              { id: "s-2", name: "Neu", html: "<p>Neue Signatur</p>" },
            ],
            signatureDefaults: {
              [from.id]: { newMail: "s-1", replies: null },
              [to.id]: { newMail: "s-2", replies: null },
            },
          },
        }),
      );
    const compose = await openForm((c) => c.openNew());
    await writeSubject("Angebot");
    expect(shownText().textContent).toBe("Alte Signatur");

    choose(to.id);
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(to.id));
    await TestBed.inject(ApplicationRef).whenStable();
    expect(commands.calls.find((c) => c.cmd === "change_draft_sender")).toMatchObject({
      accountId: from.id,
      args: { id: "d-1", senderId: to.id },
    });
    expect(shownText().textContent).toBe("Neue Signatur");

    // Weder mit dem Umzug noch mit dem nächsten Speichern wird er zu einem, den man löschen kann.
    TestBed.inject(SessionStore).showOnly(to.id);
    await vi.waitFor(() => expect(TestBed.inject(MailStore).folders.hasValue()).toBe(true));
    const saved: DraftItem = {
      id: "d-1",
      kind: "new",
      subject: "Angebot",
      to: [],
      preview: "",
      updatedAt: "2026-12-06T12:00:00Z",
      remoteDraftId: null,
      hasAttachments: false,
      lastError: null,
    };
    const [row] = mergeDrafts([saved], [], { accountId: to.id, folderId: "drafts-id" });
    const deletable = () => TestBed.inject(MailActionsStore).canDeleteRow(row);
    expect(compose.openId()).toBe("d-1");
    expect(deletable()).toBe(false);
    await writeSubject("Angebot, zweite Fassung");
    expect(deletable()).toBe(false);
    compose.close();
    expect(deletable()).toBe(true);
  });

  it("nennt die Grenze von Gmail, sobald die Anhänge zu groß sind, und sendet dann nicht", async () => {
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, GOOGLE_ACCOUNT] }))
      .returns("remove_attachment", null);
    const file = (id: string, size: number) => ({
      id,
      name: `${id}.bin`,
      contentType: "application/octet-stream",
      size,
      contentId: null,
    });
    const MB = 1024 * 1024;
    const compose = await openForm((c) => c.openNew());
    // Für Microsoft und knapp unter der Grenze steht nichts da.
    compose.changeSender({
      ...compose.draft()!,
      to: "ben@example.org",
      outboxId: "d-1",
      attachments: [file("a", 25 * MB), file("b", MB)],
    });
    await TestBed.inject(ApplicationRef).whenStable();
    expect(screen.queryByText(/zu groß/)).toBeNull();
    choose(GOOGLE_ACCOUNT.id);
    const note = await screen.findByText(
      "Die Mail ist mit 36 MB zu groß, Gmail nimmt höchstens 35 MB an. Anhänge wachsen beim Senden um gut ein Drittel.",
    );
    await vi.waitFor(() => expect(compose.draft()?.accountId).toBe(GOOGLE_ACCOUNT.id));
    screen.getByRole("button", { name: "Senden" }).click();
    await vi.waitFor(() => expect(document.activeElement).toBe(note));
    expect(sentMail()).toBeUndefined();

    screen.getByRole("button", { name: "Anhang b.bin entfernen" }).click();
    await vi.waitFor(() => expect(screen.queryByText(/zu groß/)).toBeNull());
    screen.getByRole("button", { name: "Senden" }).click();
    await vi.waitFor(() => expect(sentMail()?.accountId).toBe(GOOGLE_ACCOUNT.id));
  });

  it("zählt für die Grenze von Gmail nur Bilder, die noch im Text stehen", async () => {
    commands.returns("auth_status", status({ accounts: [GOOGLE_ACCOUNT] }));
    const images = [1, 2, 3, 4, 5].map((n) => ({
      id: `a-${n}`,
      name: `Foto ${n}.jpg`,
      contentType: "image/jpeg",
      size: 7 * 1024 * 1024,
      contentId: `Foto-${n}@daylane`,
    }));
    await openForm((compose) => {
      compose.openNew();
      compose.changeSender({
        ...compose.draft()!,
        to: "ben@example.org",
        outboxId: "d-1",
        body: `<p>Fotos</p><p>${images.map((i) => `<img src="cid:${i.contentId}">`).join("")}</p>`,
        attachments: images,
      });
    });
    await screen.findByText(/Die Mail ist mit 48 MB zu groß/);

    // jsdom kennt keine Maße; der Editor fragt nach ihnen, wenn er zur Schreibmarke rollt.
    editor().view.setProps({ handleScrollToSelection: () => true });
    // Der zweite Absatz beginnt hinter „Fotos“.
    const end = editor().state.doc.content.size;
    editor().commands.deleteRange({ from: 7, to: end });
    await vi.waitFor(() => expect(screen.queryByText(/zu groß/)).toBeNull());
    editor().commands.undo();
    await screen.findByText(/Die Mail ist mit 48 MB zu groß/);
    editor().commands.redo();
    await vi.waitFor(() => expect(screen.queryByText(/zu groß/)).toBeNull());
    screen.getByRole("button", { name: "Senden" }).click();
    await vi.waitFor(() => expect(sentMail()).toBeTruthy());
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

  it("schreibt aus dem gezeigten Google-Konto", async () => {
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, GOOGLE_ACCOUNT] }))
      .returns("settings", settingsState({ general: { lastAccount: GOOGLE_ACCOUNT.id } }));
    const compose = await openForm((c) => c.openNew());
    expect(compose.draft()?.accountId).toBe(GOOGLE_ACCOUNT.id);
    const from = screen.getByLabelText<HTMLSelectElement>("Von");
    expect([...from.options].map((o) => o.value)).toEqual([ACCOUNT.id, GOOGLE_ACCOUNT.id]);
    expect(from.value).toBe(GOOGLE_ACCOUNT.id);
  });

  it("bietet ein Konto ohne Senden nicht an und schreibt statt aus ihm aus einem anderen", async () => {
    commands
      .returns("auth_status", status({ accounts: [READING, ACCOUNT] }))
      .returns("settings", settingsState({ general: { lastAccount: READING.id } }));
    const compose = await openForm((c) => c.openNew());
    expect(compose.draft()?.accountId).toBe(ACCOUNT.id);
    const from = screen.getByLabelText<HTMLSelectElement>("Von");
    expect([...from.options].map((o) => o.value)).toEqual([ACCOUNT.id]);
  });

  it("öffnet keine neue Mail, wenn kein Konto senden kann", async () => {
    commands.returns("auth_status", status({ accounts: [READING] }));
    const compose = await openForm((c) => c.openNew());
    expect(compose.canWrite()).toBe(false);
    expect(compose.draft()).toBeNull();
  });
});

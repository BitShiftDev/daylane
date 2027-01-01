import { ApplicationRef, Component, inject, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";
import type { Editor } from "@tiptap/core";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  OTHER_ACCOUNT,
  detail,
  message,
  outboxItem,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import type { Signature, SignatureDefaults } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { SignatureEditor } from "../settings/signature-editor";
import { SignatureStore } from "../settings/signature-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { AUTOSAVE_DELAY_MS, ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import type { DraftDetail, OutgoingMail } from "./mail-api";
import { SendUndo } from "./send-undo";

/** Das offene Formular; ohne `here` ist gerade ein anderer Bereich zu sehen. */
@Component({
  imports: [ComposeForm],
  template: `
    @if (here()) {
      @for (draft of compose.open(); track draft.id) {
        <app-compose-form [draft]="draft" (closed)="compose.close()" />
      }
    }
  `,
})
class Host {
  protected readonly compose = inject(ComposeStore);
  readonly here = signal(true);
}

const WORK: Signature = { id: "s-1", name: "Arbeit", html: "<p>Viele Grüße</p><p>Alex</p>" };
const SHORT: Signature = { id: "s-2", name: "Kurz", html: "<p>Alex</p>" };
const HOME: Signature = { id: "s-3", name: "", html: "<p>Liebe Grüße</p>" };
const EMPTY: Signature = { id: "s-4", name: "Leer", html: "" };
const NONE: SignatureDefaults = { newMail: null, replies: null };

function savedDraft(overrides: Partial<DraftDetail> = {}): DraftDetail {
  return {
    id: "d-1",
    kind: "new",
    source: null,
    sourceMessageId: null,
    subject: "Angebot",
    to: [{ name: null, address: "anna.berger@example.org" }],
    cc: [],
    bcc: [],
    bodyHtml: "<p>Hallo</p>",
    attachments: [],
    hasRemoteAttachments: false,
    ...overrides,
  };
}

describe("Signatur beim Schreiben wählen", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    // jsdom kennt keine Maße; der Editor fragt nach ihnen, wenn er zur Schreibmarke rollt.
    Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }))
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

  async function start(
    open: (compose: ComposeStore) => unknown,
    own: Partial<SignatureDefaults> = { newMail: WORK.id, replies: SHORT.id },
    other: Partial<SignatureDefaults> = { newMail: HOME.id },
    signatureList: Signature[] = [WORK, SHORT, HOME, EMPTY],
  ) {
    commands.returns(
      "settings",
      settingsState({
        mail: {
          signatureList,
          signatureDefaults: {
            [ACCOUNT.id]: { ...NONE, ...own },
            [OTHER_ACCOUNT.id]: { ...NONE, ...other },
          },
        },
      }),
    );
    const { fixture } = await render(Host);
    await TestBed.inject(SettingsStore).load();
    await signedIn();
    const compose = TestBed.inject(ComposeStore);
    await open(compose);
    await fixture.whenStable();
    return { compose, here: fixture.componentInstance.here };
  }

  const stable = () => TestBed.inject(ApplicationRef).whenStable();
  const shown = () => screen.getByRole("textbox", { name: "Text der Mail" });
  const editor = () => (shown() as HTMLElement & { editor: Editor }).editor;
  const html = () => editor().getHTML();
  const items = () => screen.getAllByRole("menuitem", { hidden: true });
  const nameOf = (item: HTMLElement) => item.querySelector(".name")?.textContent;
  const marked = () =>
    items()
      .filter((item) => item.querySelector("[aria-label='gewählt']"))
      .map(nameOf);
  const press = (name: string) => screen.getByRole("button", { name }).click();
  const saves = () => commands.calls.filter((c) => c.cmd === "save_draft");

  async function pick(name: string): Promise<void> {
    press("Signatur");
    await stable();
    items()
      .find((item) => item.textContent?.includes(name))!
      .click();
    await stable();
  }

  async function sendFrom(accountId: string): Promise<void> {
    const from = screen.getByLabelText<HTMLSelectElement>("Von");
    from.value = accountId;
    from.dispatchEvent(new Event("change"));
    await vi.waitFor(() =>
      expect(TestBed.inject(ComposeStore).draft()?.accountId).toBe(accountId),
    );
    await stable();
  }

  const write = (text: string) => editor().commands.insertContentAt(1, text);
  const append = (own: string) =>
    editor().commands.insertContentAt(editor().state.doc.content.size, own);

  /** Löscht den untersten Absatz mit genau diesem Text. */
  function removeParagraph(text: string): void {
    const { doc } = editor().state;
    let range = { from: 0, to: 0 };
    doc.forEach((node, pos) => {
      if (node.textContent === text) {
        range = { from: pos, to: pos + node.nodeSize };
      }
    });
    editor().commands.deleteRange(range);
  }

  it("nennt alle Signaturen mit Text und „Keine“, die Vorgabe ist markiert", async () => {
    await start((c) => c.openNew());
    expect(items().map((item) => nameOf(item) ?? item.textContent?.trim())).toEqual([
      "Arbeit",
      "Kurz",
      "(Ohne Namen)",
      "Keine",
      "Signaturen verwalten …",
    ]);
    expect(marked()).toEqual(["Arbeit"]);
  });

  it.each([[[]], [[EMPTY]]])("fehlt ohne eine Signatur mit Text", async (list) => {
    await start((c) => c.openNew(), {}, {}, list);
    expect(screen.queryByRole("button", { name: "Signatur" })).toBeNull();
    expect(screen.queryByRole("menu", { hidden: true })).toBeNull();
  });

  it("fehlt im Editor der Einstellungen", async () => {
    await render(SignatureEditor, { inputs: { signature: WORK } });
    expect(screen.queryByRole("button", { name: "Signatur" })).toBeNull();
  });

  it("tauscht die Signatur nur in dieser Mail und geht im Text weiter", async () => {
    const { compose } = await start((c) => c.openNew());
    write("Hallo");
    await pick("Kurz");
    expect(html()).toBe(`<p>Hallo</p>${SHORT.html}`);
    expect(marked()).toEqual(["Kurz"]);
    await vi.waitFor(() => expect(document.activeElement).toBe(shown()));
    await pick("Keine");
    expect(html()).toBe("<p>Hallo</p>");
    expect(marked()).toEqual(["Keine"]);

    compose.openNew();
    await stable();
    expect(html()).toBe(`<p></p>${WORK.html}`);
  });

  it("nimmt mit „Rückgängig“ im Text auch die Markierung zurück", async () => {
    await start((c) => c.openNew());
    await pick("Kurz");
    press("Rückgängig");
    await stable();
    expect(html()).toBe(`<p></p>${WORK.html}`);
    expect(marked()).toEqual(["Arbeit"]);
  });

  it.each(["reply", "replyAll", "forward"] as const)("gibt es auch bei „%s“", async (kind) => {
    await start((c) => c.openFor(kind, message(), detail()));
    expect(marked()).toEqual(["Kurz"]);
    await pick("Arbeit");
    expect(html()).toBe(`<p></p>${WORK.html}`);
  });

  it("markiert nichts, wenn jemand die Signatur geändert hat, und behält sie", async () => {
    await start((c) => c.openNew());
    editor().commands.insertContentAt(editor().state.doc.content.size - 1, " Winter");
    await stable();
    expect(marked()).toEqual([]);
    await pick("Ohne Namen");
    expect(html()).toBe(`<p></p><p>Viele Grüße</p><p>Alex Winter</p>${HOME.html}`);
  });

  describe("Entwürfe", () => {
    it.each([
      ["Kurz", `<p>Hallo</p>${SHORT.html}`, `<p>Hallo</p>${HOME.html}`, ["Kurz"]],
      ["Arbeit, die „Kurz“ enthält", `<p>Hallo</p>${WORK.html}`, `<p>Hallo</p>${HOME.html}`, ["Arbeit"]],
      ["geändert", "<p>Hallo</p><p>Alex W.</p>", `<p>Hallo</p><p>Alex W.</p>${HOME.html}`, []],
    ])("erkennt die Signatur eines fortgesetzten: %s", async (_case, body, after, mark) => {
      commands.returns("open_draft", savedDraft({ bodyHtml: body }));
      await start((c) => c.openDraft("d-1"));
      expect(html()).toBe(body);
      expect(marked()).toEqual(mark);
      await pick("Ohne Namen");
      expect(html()).toBe(after);
    });

    it("nimmt bei gleichem Text die Vorgabe des Kontos", async () => {
      const twin = { ...SHORT, id: "s-9", name: "Zwilling" };
      commands.returns("open_draft", savedDraft({ bodyHtml: `<p>Hallo</p>${SHORT.html}` }));
      await start((c) => c.openDraft("d-1"), { newMail: twin.id }, {}, [SHORT, twin]);
      expect(marked()).toEqual(["Zwilling"]);
    });

    it("speichert ihn nach der Wahl, aber nicht schon beim Öffnen", async () => {
      commands.returns("open_draft", savedDraft({ bodyHtml: `<p>Hallo</p>${SHORT.html}` }));
      await start((c) => c.openDraft("d-1"));
      vi.useFakeTimers();
      try {
        await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS * 2);
        expect(saves()).toHaveLength(0);
        press("Signatur");
        await vi.advanceTimersByTimeAsync(0);
        items()[0].click();
        await vi.advanceTimersByTimeAsync(AUTOSAVE_DELAY_MS * 2);
      } finally {
        vi.useRealTimers();
      }
      expect(saves().map((c) => c.args["draft"])).toMatchObject([
        { id: "d-1", bodyHtml: `<p>Hallo</p>${WORK.html}` },
      ]);
    });

    it("macht aus einem leeren Formular keinen, egal welche Signatur dasteht", async () => {
      await start((c) => c.openNew());
      await pick("Kurz");
      await pick("Keine");
      await pick("Ohne Namen");
      press("Schließen und als Entwurf behalten");
      await stable();
      expect(screen.queryByRole("textbox", { name: "Text der Mail" })).toBeNull();
      expect(saves()).toHaveLength(0);
    });
  });

  describe("Absender wechseln", () => {
    it("ersetzt auch eine selbst gewählte durch die Vorgabe des neuen Kontos", async () => {
      await start((c) => c.openNew());
      await pick("Kurz");
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe(`<p></p>${HOME.html}`);
      expect(marked()).toEqual(["(Ohne Namen)"]);
    });

    it.each([WORK.id, null])("behält die Wahl bei gleicher Vorgabe (%s)", async (newMail) => {
      await start((c) => c.openNew(), { newMail }, { newMail });
      await pick("Kurz");
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe(`<p></p>${SHORT.html}`);
    });

    it("behält „Keine“, wenn jemand es gewählt hat", async () => {
      await start((c) => c.openNew());
      write("Hallo");
      await pick("Keine");
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe("<p>Hallo</p>");
    });

    it("bringt die Vorgabe zurück, wenn dazwischen ein Konto ohne Vorgabe war", async () => {
      await start((c) => c.openNew(), undefined, {});
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe("<p></p>");
      expect(marked()).toEqual(["Keine"]);
      await sendFrom(ACCOUNT.id);
      expect(html()).toBe(`<p></p>${WORK.html}`);
    });

    it("lässt nach dem Löschen der Signatur einen gleichen eigenen Absatz stehen", async () => {
      await start((c) => c.openNew(), { newMail: SHORT.id });
      write("Alex");
      removeParagraph("Alex");
      expect(html()).toBe("<p>Alex</p>");
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe("<p>Alex</p>");
    });

    it.each<[string, (store: SignatureStore) => void]>([
      ["ein anderer Text", (s) => s.change(WORK.id, { html: "<p>Neu</p>" })],
      ["eine andere Vorgabe", (s) => s.setDefault(ACCOUNT.id, "newMail", SHORT.id)],
      ["keine Vorgabe", (s) => s.setDefault(ACCOUNT.id, "newMail", null)],
      ["die Vorgabe des anderen Kontos", (s) => s.setDefault(ACCOUNT.id, "newMail", HOME.id)],
      ["eine gelöschte Signatur", (s) => s.remove(WORK.id)],
    ])("tauscht auch, wenn in den Einstellungen inzwischen steht: %s", async (_case, change) => {
      await start((c) => c.openNew());
      write("Hallo");
      change(TestBed.inject(SignatureStore));
      await stable();
      expect(html()).toBe(`<p>Hallo</p>${WORK.html}`);
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe(`<p>Hallo</p>${HOME.html}`);
    });

    it("übernimmt den neuen Text einer Vorgabe, die beide Konten teilen", async () => {
      await start((c) => c.openNew(), undefined, { newMail: WORK.id });
      TestBed.inject(SignatureStore).change(WORK.id, { html: "<p>Neu</p>" });
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe("<p></p><p>Neu</p>");
    });
  });

  describe("in den Einstellungen geändert, während die Mail offen ist", () => {
    it("setzt eine erneut gewählte mit ihrem neuen Text ein", async () => {
      await start((c) => c.openNew());
      TestBed.inject(SignatureStore).change(WORK.id, { html: "<p>Neu</p>" });
      await stable();
      expect(marked()).toEqual(["Arbeit"]);
      await pick("Arbeit");
      expect(html()).toBe("<p></p><p>Neu</p>");
    });

    it("tauscht auch eine dort gelöschte an Ort und Stelle", async () => {
      await start((c) => c.openNew());
      append("<p>P.S.</p>");
      TestBed.inject(SignatureStore).remove(WORK.id);
      await stable();
      expect(marked()).toEqual([]);
      await pick("Kurz");
      expect(html()).toBe(`<p></p>${SHORT.html}<p>P.S.</p>`);
    });
  });

  describe("nach einem neuen Formular", () => {
    /** Eigener Absatz „Alex“, darunter „Kurz“ und ein P.S. */
    async function writeAround(): Promise<void> {
      write("Alex");
      await pick("Kurz");
      append("<p>P.S.</p>");
      await stable();
    }
    const around = (signature: string) => `<p>Alex</p>${signature}<p>P.S.</p>`;

    async function expectSwitch(): Promise<void> {
      expect(html()).toBe(around(SHORT.html));
      expect(marked()).toEqual(["Kurz"]);
      await pick("Ohne Namen");
      expect(html()).toBe(around(HOME.html));
    }

    it("weiß die Signatur noch, wenn man den Bereich wechselt und zurückkommt", async () => {
      const { here } = await start((c) => c.openNew());
      await writeAround();
      here.set(false);
      await stable();
      TestBed.inject(SignatureStore).change(SHORT.id, { html: "<p>A. Winter</p>" });
      here.set(true);
      await stable();
      await expectSwitch();
    });

    it("hält eine gelöschte auch danach für gelöscht", async () => {
      const { here } = await start((c) => c.openNew(), { newMail: SHORT.id });
      write("Alex");
      removeParagraph("Alex");
      here.set(false);
      await stable();
      here.set(true);
      await stable();
      expect(marked()).toEqual(["Keine"]);
      await sendFrom(OTHER_ACCOUNT.id);
      expect(html()).toBe("<p>Alex</p>");
    });

    it("weiß sie nach „Rückgängig“ zum Verwerfen", async () => {
      const { compose } = await start((c) => c.openNew());
      await writeAround();
      press("Verwerfen");
      await vi.waitFor(() => expect(compose.discarded()).not.toBeNull());
      await stable();
      compose.restoreDiscarded();
      await stable();
      await expectSwitch();
    });

    it("weiß sie nach „Rückgängig“ zum Senden", async () => {
      let sent: OutgoingMail | undefined;
      commands
        .handles("queue_mail", ({ mail }) => {
          sent = mail as OutgoingMail;
          return outboxItem({ nextAttemptAt: new Date(Date.now() + 10_000).toISOString() });
        })
        .handles("recall_outbox_item", ({ id }) =>
          savedDraft({ id: id as string, bodyHtml: sent!.bodyHtml }),
        );
      await start((c) => c.openNewTo([{ name: null, address: "anna.berger@example.org" }]));
      await writeAround();
      press("Senden");
      await vi.waitFor(() => expect(TestBed.inject(SendUndo).step()).not.toBeNull());
      expect(sent?.bodyHtml).toBe(around(SHORT.html));
      await stable();
      await TestBed.inject(SendUndo).undo();
      await stable();
      await expectSwitch();
    });
  });

  it("lässt sich nur mit der Tastatur bedienen", async () => {
    await start((c) => c.openNew());
    const button = screen.getByRole("button", { name: "Signatur" });
    const key = async (name: string) => {
      const event = { key: name, bubbles: true, cancelable: true };
      document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", event));
      await stable();
    };
    button.focus();
    await key("ArrowDown");
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(nameOf(document.activeElement as HTMLElement)).toBe("Arbeit");
    await key("Escape");
    expect(document.activeElement).toBe(button);
    await key("ArrowDown");
    await key("ArrowDown");
    await key("Enter");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(html()).toBe(`<p></p>${SHORT.html}`);
  });

  it("führt zu den Signaturen in den Einstellungen", async () => {
    await start((c) => c.openNew());
    await pick("Signaturen verwalten");
    const workspace = TestBed.inject(WorkspaceStore);
    expect(workspace.area()).toBe("settings");
    expect(workspace.settingsRequest()).toEqual({ section: "settings-mail" });
    expect(html()).toBe(`<p></p>${WORK.html}`);
  });
});

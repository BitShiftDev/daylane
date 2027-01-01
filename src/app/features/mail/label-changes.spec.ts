import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  GOOGLE_ACCOUNT as GMAIL,
  MockCommands,
  conversation,
  detail,
  folder,
  label,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import type { SignedInAccount } from "../account/account-api";
import { FolderStore } from "../lane/folder-store";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { LABEL_COLORS } from "./label-colors";
import type { LabelAction, LabelEdit, LabelSummary, MessageSummary, NewLabel } from "./mail-api";
import { MailStore } from "./mail-store";

const OTHER_GMAIL: SignedInAccount = { ...GMAIL, id: "google-2", email: "lea@mail.example" };
const TAKEN = { kind: "invalid", message: "Ein Label mit diesem Namen gibt es schon." } as const;
const OFFLINE = { kind: "network", message: "Nur mit Verbindung." } as const;

describe.each<Layout>(["classic", "lane"])("Labels verwalten (%s)", (layout) => {
  // jsdom kennt zwar die Regel, die Popover verbirgt, kann aber keines öffnen.
  const popovers = document.createElement("style");
  popovers.textContent = "[popover].open, app-label-picker { display: block !important; }";
  beforeAll(() => document.head.append(popovers));
  afterAll(() => popovers.remove());

  let commands: MockCommands;
  let labels: LabelSummary[];
  let mails: MessageSummary[];
  const labeled = (id: unknown) => mails.filter((m) => m.labels.includes(String(id)));

  beforeEach(() => {
    localStorage.clear();
    labels = [
      label("L-alt", "Ablage", { sidebar: "hide" }),
      label("L-verein", "Verein", { textColor: "#ffffff", backgroundColor: "#a479e2" }),
      label("L-chor", "Verein/Chor"),
      label("L-tief", "Verein/Chor/Alt"),
    ];
    const common = { accountId: GMAIL.id, folderId: "INBOX", isRead: true };
    mails = [
      message({ ...common, id: "g-1", conversationId: "t-1", subject: "Probe", labels: ["L-chor"] }),
      message({ ...common, id: "g-2", conversationId: "t-2", subject: "Noten" }),
    ];
    const fullName = ({ parentId, name }: NewLabel["place"]) =>
      [...labels.filter((l) => l.id === parentId).map((l) => l.name), name.trim()].join("/");
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .handles("mail_labels", (_, id) => (id === GMAIL.id ? labels : []))
      .handles("create_mail_label", (args) => {
        const { place, color, sidebar, inLists } = args["label"] as NewLabel;
        labels = [...labels, label("L-neu", fullName(place), { ...color, sidebar, inLists })];
        return "L-neu";
      })
      .handles("change_mail_label", ({ labelId, edit }) => {
        const { place, color, sidebar, inLists } = edit as LabelEdit;
        labels = labels.map((l) =>
          l.id === labelId
            ? {
                ...l,
                name: place ? fullName(place) : l.name,
                ...color,
                sidebar: sidebar ?? l.sidebar,
                inLists: inLists ?? l.inLists,
              }
            : l,
        );
      })
      .returns("mail_label_loss", { mails: 12, below: ["L-chor", "L-tief"] })
      .returns("mail_folders", [
        folder({ id: "INBOX", totalCount: 2 }),
        folder({ id: "#archive", name: "Archiv", role: "archive" }),
      ])
      .handles("folder_conversations", ({ folderId }) =>
        mails.filter((m) => m.folderId === folderId).map((m) => conversation(m)),
      )
      .handles("label_conversations", ({ labelId }) => labeled(labelId).map((m) => conversation(m)))
      .handles("joint_conversations", () => mails.map((m) => conversation(m)))
      .handles("conversation_messages", ({ messageId }) => mails.filter((m) => m.id === messageId))
      .handles("apply_mail_action", ({ messageIds, action }) => {
        const { add, remove } = action as LabelAction;
        mails = mails.map((m) =>
          (messageIds as string[]).includes(m.id)
            ? { ...m, labels: [...m.labels.filter((l) => !remove.includes(l)), ...add] }
            : m,
        );
        return 1;
      })
      .returns("message_detail", detail())
      .returns("search_messages", [])
      .returns("suggest_recipients", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("drafts", [])
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      });
  });
  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function open(folderId = "INBOX") {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    if (layout === "lane") {
      TestBed.inject(FolderStore).show(folderId);
    } else {
      await TestBed.inject(MailStore).selectFolder(folderId);
    }
    await fixture.whenStable();
    return fixture;
  }
  type Fixture = Awaited<ReturnType<typeof open>>;

  const list = () => document.querySelector<HTMLElement>("app-label-list")!;
  const shown = () => [...list().querySelectorAll("li .name")].map((el) => el.textContent);
  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).map((c) => c.args);
  const dialog = () => document.querySelector<HTMLElement>("app-label-dialog dialog");
  const field = (name: string) => within(dialog()!).getByLabelText<HTMLInputElement>(name);
  const alert = () => within(dialog()!).getByRole("alert").textContent;

  async function click(root: HTMLElement, name: string | RegExp, fixture: Fixture) {
    within(root).getByRole("button", { name }).click();
    await fixture.whenStable();
  }
  async function menuOf(name: string) {
    const button = await within(list()).findByRole("button", { name: `Aktionen für Label ${name}` });
    button.click();
    return screen.findByRole("menu", { name: `Aktionen für Label ${name}` });
  }
  async function choose(name: string, entry: string, fixture: Fixture) {
    const menu = await menuOf(name);
    within(menu).getByRole("menuitem", { name: entry }).click();
    await fixture.whenStable();
  }
  async function type(name: string, fixture: Fixture) {
    fireEvent.input(field("Name"), { target: { value: name } });
    await fixture.whenStable();
  }
  const pick = (input: HTMLElement, value: string) => fireEvent.change(input, { target: { value } });

  it("legt eines mit dem Plus an", async () => {
    const fixture = await open();
    await waitFor(() => expect(shown()).toEqual(["Verein", "Chor", "Alt"]));
    await click(list(), "Neues Label …", fixture);
    expect(field("Ohne Farbe").checked).toBe(true);
    await type("Garten", fixture);
    field("Petrol").click();
    pick(field("In der Ordnerleiste"), "showIfUnread");
    field("In Listen an den Mails zeigen").click();
    await click(dialog()!, "Anlegen", fixture);
    expect(args("create_mail_label")).toEqual([
      {
        label: {
          place: { parentId: null, name: "Garten" },
          color: LABEL_COLORS.teal,
          sidebar: "showIfUnread",
          inLists: false,
        },
      },
    ]);
    expect(dialog()).toBeNull();
  });

  it("zeigt ein neues Unterlabel auch unter einem zugeklappten", async () => {
    const fixture = await open();
    await waitFor(() => expect(shown()).toHaveLength(3));
    await click(list(), "Zuklappen: Chor", fixture);
    await click(list(), "Zuklappen: Verein", fixture);
    expect(shown()).toEqual(["Verein"]);
    await choose("Verein", "Neues Unterlabel …", fixture);
    await type("Garten", fixture);
    await click(dialog()!, "Anlegen", fixture);
    expect(args("create_mail_label")).toMatchObject([{ label: { place: { parentId: "L-verein" } } }]);
    await waitFor(() => expect(shown()).toEqual(["Verein", "Chor", "Garten"]));
  });

  it("nennt beim Ändern nur, was jemand anfasste", async () => {
    const fixture = await open();
    await choose("Verein/Chor", "Bearbeiten …", fixture);
    expect(field("Name").value).toBe("Chor");
    const parent = field("Liegt unter") as unknown as HTMLSelectElement;
    expect(parent.value).toBe("L-verein");
    // Unter sich selbst kann es nicht liegen.
    expect([...parent.options].map((o) => o.value)).toEqual(["", "L-alt", "L-verein"]);
    pick(parent, "L-alt");
    await type("Singen", fixture);
    await click(dialog()!, "Speichern", fixture);
    expect(args("change_mail_label")).toEqual([
      {
        labelId: "L-chor",
        edit: { place: { parentId: "L-alt", name: "Singen" }, formerName: "Verein/Chor" },
      },
    ]);

    await choose("Ablage/Singen", "Bearbeiten …", fixture);
    await click(dialog()!, "Speichern", fixture);
    expect(args("change_mail_label")).toHaveLength(1);
    expect(dialog()).toBeNull();
  });

  it("lässt eine Farbe aus dem Browser, bis jemand eine andere wählt", async () => {
    const fixture = await open();
    await choose("Verein", "Bearbeiten …", fixture);
    expect(field("Bisherige Farbe").checked).toBe(true);
    await type("Club", fixture);
    await click(dialog()!, "Speichern", fixture);
    expect(args("change_mail_label")[0]["edit"]).not.toHaveProperty("color");

    await choose("Club", "Bearbeiten …", fixture);
    field("Ohne Farbe").click();
    await click(dialog()!, "Speichern", fixture);
    expect(args("change_mail_label")[1]["edit"]).toEqual({ removesColor: true });
  });

  it("bleibt bei einem vergebenen Namen offen und zeigt den Stand von Gmail", async () => {
    commands.handles("change_mail_label", () => {
      // Das obere heißt schon neu, dann brach es ab.
      labels = labels.map((l) => (l.id === "L-verein" ? { ...l, name: "Club" } : l));
      return Promise.reject(TAKEN);
    });
    const fixture = await open();
    await choose("Verein", "Bearbeiten …", fixture);
    await type("Club", fixture);
    await click(dialog()!, "Speichern", fixture);
    expect(alert()).toBe(TAKEN.message);
    expect(field("Name").value).toBe("Club");
    await waitFor(() => expect(shown()).toEqual(["Club", "Verein/Chor", "Alt"]));
    // Derselbe Schritt noch einmal nennt, wie es anfangs hieß.
    await click(dialog()!, "Speichern", fixture);
    const edit = { place: { parentId: null, name: "Club" }, formerName: "Verein" };
    expect(args("change_mail_label")).toEqual(Array(2).fill({ labelId: "L-verein", edit }));
    await click(dialog()!, "Abbrechen", fixture);
    expect(dialog()).toBeNull();
  });

  it("blendet aus, zeigt unter „Alle Labels“ alle und blendet wieder ein", async () => {
    const fixture = await open();
    await choose("Verein/Chor/Alt", "Ausblenden", fixture);
    await waitFor(() => expect(shown()).toEqual(["Verein", "Chor"]));
    await click(list(), "Alle Labels", fixture);
    expect(shown()).toEqual(["Ablage", "Verein", "Chor", "Alt"]);
    await choose("Ablage", "Einblenden", fixture);
    await click(list(), "Weniger Labels", fixture);
    await waitFor(() => expect(shown()).toEqual(["Ablage", "Verein", "Chor"]));
    expect(args("change_mail_label")).toEqual([
      { labelId: "L-tief", edit: { sidebar: "hide" } },
      { labelId: "L-alt", edit: { sidebar: "show" } },
    ]);

    commands.fails("change_mail_label", OFFLINE);
    await choose("Ablage", "Ausblenden", fixture);
    await waitFor(() => expect(screen.getByText(/Nur mit Verbindung/)).toBeTruthy());
    expect(shown()).toContain("Ablage");
  });

  it("nennt vor dem Löschen, was verschwindet, und zeigt dann den Posteingang", async () => {
    const counted = commands.waits("mail_label_loss");
    commands.handles("delete_mail_label", () => {
      labels = labels.filter((l) => l.id === "L-alt");
    });
    const fixture = await open("L-verein");
    await choose("Verein", "Löschen …", fixture);
    expect(dialog()!.textContent).toContain("Gmail zählt die Mails");
    const button = within(dialog()!).getByRole<HTMLButtonElement>("button", { name: "Löschen" });
    expect(button.disabled).toBe(true);
    counted.resolve({ mails: 12, below: ["L-chor", "L-tief"] });
    await waitFor(() => expect(button.disabled).toBe(false));
    expect(dialog()!.textContent).toContain("12 Mails tragen dieses Label.");
    expect(dialog()!.textContent).toContain("2 Unterlabels werden mit gelöscht.");
    button.click();
    await fixture.whenStable();
    expect(args("delete_mail_label")).toEqual([
      { labelId: "L-verein", knownBelow: ["L-chor", "L-tief"] },
    ]);
    expect(dialog()).toBeNull();
    await waitFor(() => expect(TestBed.inject(MailStore).selectedFolderId()).toBe("INBOX"));
    expect(shown()).toEqual([]);
  });

  it("zählt neu, wenn das Löschen scheitert", async () => {
    const more = { kind: "invalid", message: "Inzwischen liegen weitere darunter." } as const;
    commands.fails("delete_mail_label", more);
    const fixture = await open();
    await choose("Verein", "Löschen …", fixture);
    commands.returns("mail_label_loss", { mails: 1, below: ["L-chor", "L-tief", "L-mehr"] });
    await click(dialog()!, "Löschen", fixture);
    await waitFor(() => expect(dialog()!.textContent).toContain("3 Unterlabels"));
    expect(alert()).toBe(more.message);
    await click(dialog()!, "Löschen", fixture);
    expect(args("delete_mail_label")[1]["knownBelow"]).toHaveLength(3);
  });

  it("sagt ohne Verbindung, dass es eine braucht, und löscht nichts", async () => {
    commands.fails("mail_label_loss", OFFLINE).fails("create_mail_label", OFFLINE);
    const fixture = await open();
    await choose("Verein", "Löschen …", fixture);
    await waitFor(() => expect(alert()).toContain(OFFLINE.message));
    fireEvent.submit(dialog()!.querySelector("form")!);
    await fixture.whenStable();
    expect(commands.count("delete_mail_label")).toBe(0);
    await click(dialog()!, "Abbrechen", fixture);

    await click(list(), "Neues Label …", fixture);
    await type("Garten", fixture);
    await click(dialog()!, "Anlegen", fixture);
    expect(alert()).toContain(OFFLINE.message);
  });

  it("öffnet das Menü auch per Rechtsklick", async () => {
    await open();
    await waitFor(() => expect(shown()).toHaveLength(3));
    const row = list().querySelector("[title='Verein/Chor']")!;
    expect(fireEvent.contextMenu(row)).toBe(false);
    const menu = await screen.findByRole("menu", { name: "Aktionen für Label Verein/Chor" });
    expect(within(menu).getAllByRole("menuitem").map((i) => i.textContent.trim())).toEqual([
      "Neues Unterlabel …",
      "Bearbeiten …",
      "Ausblenden",
      "Löschen …",
    ]);
  });

  const picker = () => document.querySelector<HTMLElement>("app-label-picker");
  async function openPicker(subject: string, fixture: Fixture) {
    const row = await waitFor(() => {
      const rows = [...document.querySelectorAll<HTMLElement>("[data-key]")];
      const found = rows.find((el) => el.textContent.includes(subject));
      expect(found).toBeTruthy();
      return found!;
    });
    row.click();
    await fixture.whenStable();
    fireEvent.keyDown(document.body, { key: "l" });
    await waitFor(() => expect(picker()?.querySelector(".new:enabled")).toBeTruthy());
  }

  it("gibt ein Label aus der Auswahl gleich der Mail, mit allem, was schon angehakt war", async () => {
    const fixture = await open();
    await openPicker("Probe", fixture);
    within(picker()!).getByRole("checkbox", { name: "Ablage" }).click();
    within(picker()!).getByRole("checkbox", { name: "Verein/Chor" }).click();
    const search = within(picker()!).getByRole("searchbox");
    fireEvent.input(search, { target: { value: " Garten " } });
    await fixture.whenStable();
    await click(picker()!, "Neues Label …", fixture);
    expect(field("Name").value).toBe("Garten");
    // Das Fenster liegt darüber; die Auswahl bleibt, auch nach „Abbrechen“.
    fireEvent.pointerDown(field("Name"));
    fireEvent.focusOut(search, { relatedTarget: field("Name") });
    await click(dialog()!, "Abbrechen", fixture);
    expect(picker()).toBeTruthy();
    expect(commands.count("apply_mail_action")).toBe(0);

    await click(picker()!, "Neues Label …", fixture);
    await click(dialog()!, "Anlegen", fixture);
    expect(picker()).toBeNull();
    await waitFor(() => expect(commands.count("apply_mail_action")).toBe(1));
    expect(args("apply_mail_action")[0]["action"]).toEqual({
      action: "label",
      add: ["L-alt", "L-neu"],
      remove: ["L-chor"],
      folderId: null,
    });
    await waitFor(() => expect(mails[0].labels).toEqual(["L-alt", "L-neu"]));
  });

  it("bietet die Auswahl auch ohne Labels an und nennt beim Rückgängig den neuen Namen", async () => {
    labels = [];
    mails = mails.map((m) => ({ ...m, labels: [] }));
    const fixture = await open();
    await openPicker("Noten", fixture);
    expect(within(picker()!).getByText("Noch keine Labels.")).toBeTruthy();
    await click(picker()!, "Neues Label …", fixture);
    await type("Garten", fixture);
    await click(dialog()!, "Anlegen", fixture);
    await waitFor(() => expect(mails[1].labels).toEqual(["L-neu"]));
    expect(await screen.findByText(/mit dem Label „Garten“ versehen/)).toBeTruthy();
  });

  async function find(text: string, fixture: Fixture) {
    fireEvent.keyDown(document.body, { key: "k", ctrlKey: true });
    await fixture.whenStable();
    const search = await screen.findByRole("combobox", { name: /Personen und Befehle/ });
    fireEvent.input(search, { target: { value: text } });
    await fixture.whenStable();
  }

  it("steht in der Befehlssuche, unter „Alle Konten“ je Konto mit Labels", async () => {
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, GMAIL, OTHER_GMAIL] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true, allAccounts: true } }));
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    await find("neues label", fixture);
    const found = await screen.findAllByRole("option", { name: /^Neues Label/ });
    expect(found.map((el) => el.getAttribute("aria-label"))).toEqual(
      [GMAIL, OTHER_GMAIL].map((a) => `Neues Label, Konto ${a.email}`),
    );
    found[1].click();
    await fixture.whenStable();
    expect(dialog()!.textContent).toContain(OTHER_GMAIL.email);
    await type("Garten", fixture);
    await click(dialog()!, "Anlegen", fixture);
    const created = commands.calls.find((c) => c.cmd === "create_mail_label");
    expect(created?.accountId).toBe(OTHER_GMAIL.id);
  });

  it("gibt es bei einem Konto von Microsoft nirgends", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    const fixture = await open();
    expect(list().children).toHaveLength(0);
    await find("neues label", fixture);
    expect(screen.queryByRole("option", { name: /^Neues Label/ })).toBeNull();
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht nichts auf Deutsch", async () => {
      labels = [label("L-a", "A", { backgroundColor: "#a479e2" }), label("L-b", "B", { sidebar: "hide" })];
      const fixture = await open();
      await click(list(), "All labels", fixture);
      expect(germanIn(list())).toEqual([]);
      await click(list(), "New label…", fixture);
      expect(germanIn(dialog()!)).toEqual([]);
      await click(dialog()!, "Cancel", fixture);
      (await within(list()).findByRole("button", { name: "Actions for label A" })).click();
      const menu = await screen.findByRole("menu", { name: "Actions for label A" });
      within(menu).getByRole("menuitem", { name: "Edit…" }).click();
      await fixture.whenStable();
      expect(germanIn(dialog()!)).toEqual([]);
    });
  });
});

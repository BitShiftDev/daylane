import { fireEvent, render, screen, within } from "@testing-library/angular";

import { ACCOUNT, FOLDERS, MockCommands, message, status } from "../../testing/mock-commands";
import type { MailRule, RuleDefinition } from "./rules-api";
import { RulesSection } from "./rules-section";

function definition(value: string): RuleDefinition {
  return {
    version: 1,
    when: {
      type: "group",
      mode: "all",
      items: [
        {
          type: "group",
          mode: "all",
          items: [{ type: "from", matching: "contains", values: [value] }],
        },
      ],
    },
    actions: [{ action: "move", folderId: "news-id" }],
    stop: false,
  };
}

function rule(id: string, overrides: Partial<MailRule> = {}): MailRule {
  return {
    id,
    name: `Regel ${id}`,
    enabled: true,
    definition: definition(id),
    problem: null,
    ...overrides,
  };
}

describe("RulesSection", () => {
  let commands: MockCommands;
  let rules: MailRule[];

  beforeEach(() => {
    rules = [rule("a"), rule("b"), rule("c")];
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .handles("mail_rules", () => rules)
      .returns("order_mail_rules", null)
      .returns("enable_mail_rule", null)
      .returns("delete_mail_rule", null)
      .returns("preview_mail_rule", { checked: 7, matched: 0, withoutText: 0, hits: [] });
  });

  afterEach(() => commands.clear());

  const names = () =>
    screen.getAllByRole("listitem").map((li) => li.querySelector(".name")!.textContent);
  const args = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).at(-1)?.args;
  const type = (field: HTMLElement, value: string) =>
    fireEvent.input(field, { target: { value } });
  const pick = (field: HTMLElement, value: string) =>
    fireEvent.change(field, { target: { value } });

  it("zeigt Regeln mit Bedingung, Aktion und Problem", async () => {
    rules = [rule("a", { problem: "Den Zielordner gibt es nicht mehr." })];
    await render(RulesSection);
    const row = await screen.findByRole("listitem");
    expect(row.textContent).toContain("Absender enthält „a“");
    expect(row.textContent).toContain("Den Zielordner gibt es nicht mehr.");
    await vi.waitFor(() => expect(row.textContent).toContain("nach „Newsletter“ verschieben"));
    // Eine einzelne Regel hat keine Reihenfolge.
    expect(within(row).queryByRole("button", { name: /früher/ })).toBeNull();
  });

  it("ändert die Reihenfolge sofort und sagt den neuen Platz an", async () => {
    await render(RulesSection);
    const later = await screen.findByRole("button", { name: "„Regel a“ später anwenden" });
    later.click();
    await vi.waitFor(() => expect(names()).toEqual(["Regel b", "Regel a", "Regel c"]));
    expect(args("order_mail_rules")).toEqual({ ids: ["b", "a", "c"] });
    expect(screen.getByText("„Regel a“ ist jetzt an Platz 2 von 3.").role).toBe("status");

    // Am Rand passiert nichts.
    screen.getByRole("button", { name: "„Regel b“ früher anwenden" }).click();
    expect(commands.count("order_mail_rules")).toBe(1);
  });

  it("pausiert eine Regel und nimmt das bei einem Fehler zurück", async () => {
    await render(RulesSection);
    const toggle = () =>
      screen.getByRole("switch", { name: "„Regel a“ anwenden" }) as HTMLInputElement;
    await screen.findAllByRole("listitem");
    toggle().click();
    await vi.waitFor(() => expect(args("enable_mail_rule")).toEqual({ id: "a", enabled: false }));

    commands.fails("enable_mail_rule", { kind: "other", message: "Datenbank: voll" });
    screen.getByRole<HTMLInputElement>("switch", { name: "„Regel b“ anwenden" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("Datenbank: voll");
    await vi.waitFor(() =>
      expect(
        screen.getByRole<HTMLInputElement>("switch", { name: "„Regel b“ anwenden" }).checked,
      ).toBe(true),
    );
  });

  it("löscht erst nach Rückfrage", async () => {
    await render(RulesSection);
    (await screen.findByRole("button", { name: "„Regel b“ löschen" })).click();
    const step = await screen.findByRole("group", { name: "Löschen bestätigen" });
    expect(commands.count("delete_mail_rule")).toBe(0);
    within(step).getByRole("button", { name: "Löschen" }).click();
    await vi.waitFor(() => expect(names()).toEqual(["Regel a", "Regel c"]));
    expect(args("delete_mail_rule")).toEqual({ id: "b" });
  });

  it("legt eine Regel an, zeigt vorher die Treffer und kehrt zu ihr zurück", async () => {
    commands
      .returns("preview_mail_rule", {
        checked: 7,
        matched: 2,
        withoutText: 3,
        hits: [
          { message: message({ id: "m1", subject: "Neues im Dezember" }), preemptedBy: "Regel a" },
          { message: message({ id: "m2", subject: "Rückblick" }), preemptedBy: null },
        ],
      })
      .handles("save_mail_rule", (a) => {
        rules = [...rules, rule("neu", { name: a["name"] as string })];
        return "neu";
      });
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();

    type(await screen.findByLabelText("Text"), "newsletter");
    expect(await screen.findByText(/Trifft auf 2 von 7 Mails/)).toBeTruthy();
    expect(screen.getByText("Hier käme „Regel a“ zuvor.")).toBeTruthy();
    expect(screen.getByText(/Bei 3 Mails ist der Text noch nicht geladen/)).toBeTruthy();

    // Ohne Zielordner wird nichts gespeichert.
    screen.getByRole("button", { name: "Speichern" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("Zielordner");
    expect(commands.count("save_mail_rule")).toBe(0);

    pick(screen.getByLabelText("Zielordner"), "projects-id");
    (screen.getByLabelText("Als gelesen markieren") as HTMLInputElement).click();
    screen.getByRole("button", { name: "Speichern" }).click();

    const edit = await vi.waitFor(() => {
      const button = document.getElementById("rule-edit-neu");
      expect(document.activeElement).toBe(button);
      return button;
    });
    expect(edit).toBeTruthy();
    expect(args("save_mail_rule")).toEqual({
      id: null,
      name: "Absender enthält „newsletter“",
      definition: {
        ...definition("newsletter"),
        actions: [{ action: "markRead" }, { action: "move", folderId: "projects-id" }],
      },
    });
  });

  it("sammelt mehrere Texte, holt sie mit der Rücktaste zurück und nimmt Ausnahmen auf", async () => {
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    const text = (await screen.findByLabelText("Text")) as HTMLInputElement;
    type(text, "anna");
    fireEvent.keyDown(text, { key: "Enter" });
    // Sofort leer, damit schnelles Weitertippen nichts anhängt.
    expect(text.value).toBe("");
    expect(await screen.findByRole("button", { name: "„anna“ entfernen" })).toBeTruthy();
    expect(text.value).toBe("");
    fireEvent.keyDown(text, { key: "Backspace" });
    await vi.waitFor(() => expect(text.value).toBe("anna"));
    expect(screen.queryByRole("button", { name: "„anna“ entfernen" })).toBeNull();

    screen.getByRole("button", { name: "Ausnahme hinzufügen" }).click();
    const exception = await screen.findByRole("group", { name: "Ausnahme 1" });
    pick(within(exception).getByLabelText("Was geprüft wird"), "attachments");
    await vi.waitFor(() =>
      expect(args("preview_mail_rule")).toMatchObject({
        id: null,
        definition: {
          when: { items: [{}, { mode: "none", items: [{ type: "attachments", present: true }] }] },
        },
      }),
    );
  });

  it("verschachtelt Gruppen und räumt leere weg", async () => {
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    type(await screen.findByLabelText("Text"), "anna");
    screen.getAllByRole("button", { name: "Gruppe hinzufügen" })[0].click();

    const group = await screen.findByRole("group", { name: "Gruppe 2" });
    const mode = within(group).getByLabelText<HTMLSelectElement>("Wie viel davon zutreffen muss");
    expect(mode.value).toBe("any");
    await vi.waitFor(() => expect(document.activeElement).toBe(mode));
    pick(mode, "none");
    const inner = within(group).getByRole("group", { name: "Bedingung 2.1" });
    pick(within(inner).getByLabelText("Was geprüft wird"), "contact");
    const when = (items: unknown[]) => ({
      definition: { when: { items: [{ mode: "all", items }] } },
    });
    const anna = { type: "from", matching: "contains", values: ["anna"] };
    await vi.waitFor(() =>
      expect(args("preview_mail_rule")).toMatchObject(
        when([anna, { type: "group", mode: "none", items: [{ type: "contact", known: true }] }]),
      ),
    );

    // Drei Ebenen tief ist Schluss.
    within(group).getByRole("button", { name: "Gruppe hinzufügen" }).click();
    const second = await screen.findByRole("group", { name: "Gruppe 2.2" });
    within(second).getByRole("button", { name: "Gruppe hinzufügen" }).click();
    const third = await screen.findByRole("group", { name: "Gruppe 2.2.2" });
    expect(within(third).queryByRole("button", { name: "Gruppe hinzufügen" })).toBeNull();
    screen.getByRole("button", { name: "Gruppe 2.2 entfernen" }).click();
    await vi.waitFor(() => expect(screen.queryByRole("group", { name: "Gruppe 2.2" })).toBeNull());

    screen.getByRole("button", { name: "Bedingung 2.1 entfernen" }).click();
    await vi.waitFor(() => expect(screen.queryByRole("group", { name: "Gruppe 2" })).toBeNull());
    await vi.waitFor(() => expect(args("preview_mail_rule")).toMatchObject(when([anna])));
  });

  it("vergibt Kategorien und wartet auf Wunsch einige Tage", async () => {
    commands
      .returns("used_categories", ["Rechnung", "Privat"])
      .handles("save_mail_rule", () => "neu");
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    const field = await screen.findByLabelText("Was geprüft wird");
    pick(field, "sender");
    pick(screen.getByLabelText("Wohin mit der Mail"), "archive");
    (await screen.findByRole("button", { name: "Rechnung" })).click();
    await vi.waitFor(() => expect(screen.queryByRole("button", { name: "Rechnung" })).toBeNull());
    type(screen.getByLabelText("Kategorie"), "Neu");

    expect(screen.getByLabelText("Danach keine weiteren Regeln anwenden")).toBeTruthy();
    pick(screen.getByLabelText("Wann die Regel greift"), "later");
    const days = await screen.findByLabelText<HTMLInputElement>("Tage nach dem Eintreffen");
    expect(days.value).toBe("7");
    expect(screen.queryByLabelText("Danach keine weiteren Regeln anwenden")).toBeNull();

    type(days, "");
    screen.getByRole("button", { name: "Speichern" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("Tagen");
    type(days, "14");
    screen.getByRole("button", { name: "Speichern" }).click();
    await vi.waitFor(() =>
      expect(args("save_mail_rule")).toEqual({
        id: null,
        name: "Automatisch verschickt",
        definition: {
          version: 1,
          when: {
            type: "group",
            mode: "all",
            items: [
              { type: "group", mode: "all", items: [{ type: "sender", kind: "automatic" }] },
            ],
          },
          actions: [
            { action: "categorize", categories: ["Rechnung", "Neu"] },
            { action: "archive" },
          ],
          stop: false,
          wait: { days: 14, onlyRead: true },
        },
      }),
    );
  });

  it("zeigt beim Speichern den Fehler des Kerns und bleibt offen", async () => {
    commands.fails("save_mail_rule", { kind: "notFound", message: "Die Regel gibt es nicht mehr." });
    await render(RulesSection);
    (await screen.findAllByRole("button", { name: "Bearbeiten" }))[1].click();
    await screen.findByRole("heading", { name: "Regel bearbeiten" });
    await vi.waitFor(() =>
      expect((screen.getByLabelText("Zielordner") as HTMLSelectElement).value).toBe("news-id"),
    );
    screen.getByRole("button", { name: "Speichern" }).click();
    expect((await screen.findByRole("alert")).textContent).toContain("gibt es nicht mehr");
    expect(args("save_mail_rule")).toMatchObject({ id: "b", name: "Regel b" });

    screen.getByRole("button", { name: "Abbrechen" }).click();
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(document.getElementById("rule-edit-b")),
    );
  });

  it("führt nach einem Versuch zu speichern zur ersten Lücke", async () => {
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    const text = await screen.findByLabelText("Text");
    const save = screen.getByRole("button", { name: "Speichern" });
    save.click();
    await vi.waitFor(() => expect(document.activeElement).toBe(text));

    type(text, "shop");
    pick(screen.getByLabelText("Wann die Regel greift"), "later");
    const days = await screen.findByLabelText("Tage nach dem Eintreffen");
    type(days, "");
    save.click();
    // „Wann“ steht im Formular vor dem Zielordner, der auch noch fehlt.
    await vi.waitFor(() => expect(document.activeElement).toBe(days));
    expect(days.getAttribute("aria-invalid")).toBe("true");
    type(days, "3");
    save.click();
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(screen.getByLabelText("Zielordner")),
    );

    screen.getByRole("button", { name: "Bedingung 1 entfernen" }).click();
    await vi.waitFor(() => expect(screen.queryByLabelText("Text")).toBeNull());
    save.focus();
    save.click();
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: "Bedingung hinzufügen" }),
      ),
    );
  });

  it("behält den Fokus nach der Wahl einer Kategorie", async () => {
    commands.returns("used_categories", ["Privat"]);
    await render(RulesSection);
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    const suggestion = await screen.findByRole("button", { name: "Privat" });
    suggestion.focus();
    suggestion.click();
    await vi.waitFor(() =>
      expect(document.activeElement).toBe(screen.getByLabelText("Kategorie")),
    );
  });
});

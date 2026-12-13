import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  status,
} from "../../testing/mock-commands";
import { ComposeStore } from "../mail/compose-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { ContactChange } from "./contacts-api";
import { ContactsShell } from "./contacts-shell";
import { CONTACT_CHANGES_EVENT, ContactsStore } from "./contacts-store";

function failedChange(overrides: Partial<ContactChange> = {}): ContactChange {
  return {
    id: "op-9",
    contactId: "ct-anna",
    kind: "update",
    name: "Anna Berger",
    status: "failed",
    attempts: 1,
    lastError: "HTTP 400 (ErrorInvalidRequest): ungültig",
    createdAt: "2026-12-13T08:00:00Z",
    nextAttemptAt: "2026-12-13T08:00:00Z",
    ...overrides,
  };
}

const ANNA = contactSummary();
const MAMA = contactSummary({
  id: "ct-mama",
  folderId: "cf-family",
  name: "Mama",
  email: null,
  companyName: null,
  jobTitle: null,
});

describe("ContactsShell", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("contact_folders", CONTACT_FOLDERS)
      .handles("contacts", (args) =>
        [ANNA, MAMA].filter(
          (c) =>
            (!args["folderId"] || c.folderId === args["folderId"]) &&
            (!args["query"] || c.name!.toLowerCase().includes(String(args["query"]))),
        ),
      )
      .returns("contact_detail", contactDetail())
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("contact_changes", []);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function renderShell() {
    const result = await render(ContactsShell);
    await screen.findByText("Anna Berger");
    await result.fixture.whenStable();
    return result;
  }

  it("gleicht beim Öffnen ab und zeigt Ordner mit Zahl und alle Kontakte", async () => {
    await renderShell();

    expect(commands.count("sync_contacts")).toBe(1);
    const nav = screen.getByRole("navigation", { name: "Kontaktordner" });
    const folders = within(nav)
      .getAllByRole("button")
      .map((b) => [b.querySelector(".name")?.textContent, b.querySelector(".count")?.textContent]);
    expect(folders).toEqual([
      ["Alle Kontakte", "3"],
      ["Kontakte", "2"],
      ["Familie", "1"],
    ]);
    expect(screen.getByRole("heading", { name: "Alle Kontakte" })).toBeTruthy();
    expect(screen.getByText("2 Kontakte")).toBeTruthy();
    // Zweite Zeile: Mailadresse, ohne sie Position und Firma.
    expect(screen.getByText("anna.berger@example.org")).toBeTruthy();
    expect(screen.getByText("Wähle einen Kontakt aus.")).toBeTruthy();
  });

  it("wechselt den Ordner", async () => {
    const { fixture } = await renderShell();

    within(screen.getByRole("navigation", { name: "Kontaktordner" }))
      .getByRole("button", { name: /Familie/ })
      .click();
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Familie" })).toBeTruthy();
    expect(screen.queryByText("Anna Berger")).toBeNull();
    expect(screen.getByText("1 Kontakt")).toBeTruthy();
  });

  it("sucht und zeigt die Zahl der Treffer", async () => {
    await renderShell();

    const box = screen.getByRole("searchbox", { name: "Kontakte durchsuchen" }) as HTMLInputElement;
    box.value = "mam";
    box.dispatchEvent(new Event("input"));

    expect(await screen.findByRole("heading", { name: "Suche: „mam“" })).toBeTruthy();
    expect(await screen.findByText("1 Treffer")).toBeTruthy();
    expect(screen.queryByText("Anna Berger")).toBeNull();

    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(await screen.findByText("Anna Berger")).toBeTruthy();
  });

  it("zeigt die Details und schreibt von dort eine Mail in der Mail", async () => {
    const { fixture } = await renderShell();

    screen.getByText("Anna Berger").closest("button")!.click();
    await fixture.whenStable();

    expect(await screen.findByRole("heading", { name: "Anna Berger", level: 2 })).toBeTruthy();
    // Mehr als ein Ordner: Die Details nennen ihn.
    expect(screen.getByRole("img", { name: "Ordner" })).toBeTruthy();

    screen.getByRole("button", { name: /Mail schreiben/ }).click();

    expect(TestBed.inject(ComposeStore).draft()?.to).toBe("Anna Berger <anna.berger@example.org>");
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
  });

  it("meldet einen fehlgeschlagenen Abgleich und zeigt trotzdem die lokalen Kontakte", async () => {
    commands.fails("sync_contacts", { kind: "network", message: "offline" });
    await renderShell();

    expect(screen.getByRole("alert").textContent).toContain("Keine Verbindung zu Microsoft: offline");
    expect(screen.getByText("Anna Berger")).toBeTruthy();
  });

  it("öffnet für einen neuen Kontakt das Formular im gewählten Ordner", async () => {
    const { fixture } = await renderShell();
    within(screen.getByRole("navigation", { name: "Kontaktordner" }))
      .getByRole("button", { name: /Familie/ })
      .click();
    await fixture.whenStable();

    screen.getByRole("button", { name: /Neuer Kontakt/ }).click();
    await fixture.whenStable();

    expect(screen.getByRole("heading", { name: "Neuer Kontakt" })).toBeTruthy();
    expect((screen.getByLabelText("Ordner") as HTMLSelectElement).value).toBe("cf-family");
    screen.getAllByRole("button", { name: "Abbrechen" }).at(-1)!.click();
    await fixture.whenStable();
    expect(screen.queryByRole("heading", { name: "Neuer Kontakt" })).toBeNull();
  });

  it("bearbeitet und löscht den gewählten Kontakt erst nach Rückfrage", async () => {
    commands.returns("delete_contact", null);
    const { fixture } = await renderShell();
    screen.getByText("Anna Berger").closest("button")!.click();
    await screen.findByRole("heading", { name: "Anna Berger", level: 2 });

    screen.getByRole("button", { name: /Bearbeiten/ }).click();
    await fixture.whenStable();
    expect(screen.getByRole("heading", { name: "Kontakt bearbeiten" })).toBeTruthy();
    screen.getAllByRole("button", { name: "Abbrechen" }).at(-1)!.click();
    await fixture.whenStable();

    screen.getByRole("button", { name: /Löschen/ }).click();
    await fixture.whenStable();
    const confirm = screen.getByRole("group", { name: "Löschen bestätigen" });
    expect(confirm.textContent).toContain("„Anna Berger“ löschen?");
    expect(commands.count("delete_contact")).toBe(0);

    within(confirm).getByRole("button", { name: "Löschen" }).click();
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "delete_contact")!.args).toEqual({
      contactId: "ct-anna",
    });
    expect(TestBed.inject(ContactsStore).selectedId()).toBeNull();
  });

  it("zeigt abgelehnte Änderungen mit Erneut versuchen und Verwerfen", async () => {
    commands
      .returns("contact_changes", [failedChange()])
      .returns("retry_contact_change", null)
      .returns("discard_contact_change", null);
    const { fixture } = await renderShell();

    const alert = await screen.findByText(/Änderung von „Anna Berger“ abgelehnt/);
    expect(alert.textContent).toContain("HTTP 400");
    screen.getByRole("button", { name: "Erneut versuchen" }).click();
    await fixture.whenStable();
    screen.getByRole("button", { name: "Verwerfen" }).click();
    await fixture.whenStable();

    expect(commands.calls.filter((c) => c.cmd.endsWith("_contact_change")).map((c) => c.cmd)).toEqual([
      "retry_contact_change",
      "discard_contact_change",
    ]);
  });

  it("folgt einem neuen Kontakt zu seiner ID beim Anbieter", async () => {
    const { fixture } = await renderShell();
    const store = TestBed.inject(ContactsStore);
    store.select("local:op-1");

    await commands.emit(CONTACT_CHANGES_EVENT, { created: [{ localId: "local:op-1", id: "ct-new" }] });
    await fixture.whenStable();

    expect(store.selectedId()).toBe("ct-new");
    expect(commands.count("contact_changes")).toBeGreaterThan(1);
  });
});

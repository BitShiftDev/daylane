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
import { ContactsShell } from "./contacts-shell";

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
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 });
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
});

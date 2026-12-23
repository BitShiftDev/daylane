import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  MockCommands,
  contactDetail,
  status,
} from "../../testing/mock-commands";
import { ContactForm } from "./contact-form";
import { ContactEditor } from "./contact-form-model";
import type { ContactInput } from "./contacts-api";
import { ContactsStore } from "./contacts-store";

function field(label: string): HTMLInputElement {
  return screen.getByLabelText(label) as HTMLInputElement;
}

function type(element: HTMLInputElement | HTMLSelectElement, value: string): void {
  element.value = value;
  element.dispatchEvent(new Event("input"));
  element.dispatchEvent(new Event("change"));
  element.dispatchEvent(new Event("blur"));
}

describe("ContactForm", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("contact_folders", CONTACT_FOLDERS)
      .returns("contacts", [])
      .returns("pending_changes", [])
      .returns("contact_detail", contactDetail())
      .returns("create_contact", "local:op-1")
      .returns("update_contact", null);
  });

  afterEach(() => commands.clear());

  async function renderForm(editor: ContactEditor) {
    const result = await render(ContactForm, { inputs: { editor } });
    await result.fixture.whenStable();
    result.fixture.detectChanges();
    return result;
  }

  function sent(cmd: string): Record<string, unknown> {
    return commands.calls.find((c) => c.cmd === cmd)!.args;
  }

  it("legt einen Kontakt im gewählten Ordner an und wählt ihn aus", async () => {
    const { fixture } = await renderForm({ mode: "create", folderId: null });
    expect(document.activeElement).toBe(field("Vorname"));

    type(field("Vorname"), "Lena");
    type(field("Nachname"), "Koch");
    fixture.detectChanges();
    expect(field("Anzeigename").placeholder).toBe("Lena Koch");
    expect(screen.queryByLabelText("Mail 2")).toBeNull();
    type(field("Mail"), "lena@example.org");
    fixture.detectChanges();
    type(field("Mail 2"), "l.koch@example.org");
    type(screen.getByLabelText("Ordner") as HTMLSelectElement, "cf-family");
    type(field("Ort geschäftlich"), "Köln");
    type(field("Geburtstag"), "1990-02-28");

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();

    const input = sent("create_contact")["contact"] as ContactInput;
    expect(input).toMatchObject({
      folderId: "cf-family",
      givenName: "Lena",
      surname: "Koch",
      displayName: "",
      emailAddresses: ["lena@example.org", "l.koch@example.org"],
      birthday: "1990-02-28",
    });
    expect(input.businessAddress.city).toBe("Köln");
    const store = TestBed.inject(ContactsStore);
    expect(store.selectedId()).toBe("local:op-1");
    expect(store.editor()).toBeNull();
  });

  it("speichert nichts ohne Namen oder mit ungültiger Mailadresse", async () => {
    const { fixture } = await renderForm({ mode: "create", folderId: null });

    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(screen.getByText("Bitte einen Namen, eine Firma oder eine Mailadresse angeben.")).toBeTruthy();

    type(field("Mail"), "kein-at");
    fixture.detectChanges();
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(screen.getByText("„kein-at“ ist keine gültige Mailadresse.")).toBeTruthy();
    expect(field("Mail").getAttribute("aria-invalid")).toBe("true");
    expect(commands.count("create_contact")).toBe(0);
  });

  it("ändert einen Kontakt und zeigt Fehler des Kerns", async () => {
    commands.fails("update_contact", { kind: "invalid", message: "Ein Kontakt hat höchstens drei Mailadressen." });
    const { fixture } = await renderForm({ mode: "edit", contact: contactDetail() });
    expect(screen.getByRole("heading", { name: "Kontakt bearbeiten" })).toBeTruthy();
    expect(field("Vorname").value).toBe("Anna");
    expect(field("Mobil").value).toBe("+49 171 5550123");
    expect(screen.queryByLabelText("Ordner")).toBeNull();

    type(field("Position"), "Teamleitung");
    screen.getByRole("button", { name: "Speichern" }).click();
    await fixture.whenStable();
    fixture.detectChanges();

    const args = sent("update_contact");
    expect(args["contactId"]).toBe("ct-anna");
    expect((args["contact"] as ContactInput).jobTitle).toBe("Teamleitung");
    expect(screen.getByRole("alert").textContent).toContain("höchstens drei Mailadressen");
    expect(TestBed.inject(ContactsStore).editor()).toBeNull();
  });

  it("behält Eingaben, wenn das Formular verschwindet und wiederkommt", async () => {
    const editor: ContactEditor = { mode: "create", folderId: null };
    const { fixture } = await renderForm(editor);
    type(field("Vorname"), "Lena");
    await fixture.whenStable();
    fixture.destroy();

    const again = TestBed.createComponent(ContactForm);
    again.componentRef.setInput("editor", editor);
    document.body.append(again.nativeElement);
    await again.whenStable();

    expect(field("Vorname").value).toBe("Lena");
    again.destroy();
  });
});

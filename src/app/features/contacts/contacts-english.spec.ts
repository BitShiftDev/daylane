import { render, screen, waitFor, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  MockCommands,
  contactDetail,
  contactSummary,
  folder,
  status,
} from "../../testing/mock-commands";
import { birthdayLabel, folderName, phoneEntries } from "./contact-format";
import type { ContactInput } from "./contacts-api";
import { ContactsShell } from "./contacts-shell";

const ANNA = contactDetail({
  id: "ct-anna",
  folderId: "cf-default",
  name: "Anna Smith",
  givenName: "Anna",
  surname: "Smith",
  emailAddresses: [{ name: "Anna Smith", address: "anna@example.org" }],
  companyName: "Northlight",
  department: "Projects",
  jobTitle: "Lead",
  officeLocation: "2nd floor",
  businessAddress: { street: "1 High Street", city: "York" },
  birthday: "1985-04-12",
  personalNotes: "Prefers mornings",
});

describe("Kontakte auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("contact_folders", [
        { id: "cf-default", name: null, isDefault: true, contactCount: 1 },
        { id: "cf-family", name: "Family", isDefault: false, contactCount: 0 },
      ])
      .handles("contacts", (args) =>
        args["query"] || args["folderId"] === "cf-family"
          ? []
          : [contactSummary({ id: "ct-anna", folderId: "cf-default", name: "Anna Smith", companyName: null, jobTitle: null })],
      )
      .returns("contact_detail", ANNA)
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("pending_changes", [])
      .returns("mail_folders", [folder({ id: "trash-id", name: "Bin", role: "deleteditems" })])
      .returns("calendars", [])
      .returns("person_history", { messages: [], events: [] })
      .returns("create_contact", "local:op-1")
      .returns("update_contact", null)
      .returns("delete_contact", null);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function renderShell() {
    const result = await render(ContactsShell);
    (await screen.findByText("Anna Smith")).click();
    await screen.findByRole("button", { name: "Edit" });
    await result.fixture.whenStable();
    const fill = async (label: string, value: string) => {
      const field = screen.getByLabelText<HTMLInputElement>(label);
      field.value = value;
      ["input", "change", "blur"].forEach((name) => field.dispatchEvent(new Event(name)));
      await result.fixture.whenStable();
    };
    return { ...result, fill };
  }

  const sent = (cmd: string) => commands.calls.find((c) => c.cmd === cmd)!.args["contact"] as ContactInput;

  it("zeigen Liste und Details ohne deutsche Reste", async () => {
    const { container } = await renderShell();
    expect(screen.getByText("1 contact")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Contacts\s*1/ })).toBeTruthy();
    expect(screen.getByText("12 April 1985")).toBeTruthy();
    expect(screen.getByText("No shared events coming up.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "New contact" }).title).toBe("New contact (N)");
    expect(germanIn(container)).toEqual([]);
  });

  it("legt einen Kontakt an und ändert ihn", async () => {
    const { container, fixture, fill } = await renderShell();
    screen.getByRole("button", { name: "New contact" }).click();
    await fixture.whenStable();
    screen.getByRole("button", { name: "Save" }).click();
    await fixture.whenStable();
    expect(screen.getByText("Please enter a name, a company or an email address.")).toBeTruthy();
    await fill("Email", "wrong");
    expect(screen.getByText("“wrong” is not a valid email address.")).toBeTruthy();
    expect(screen.getByLabelText("Home postcode")).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
    await fill("Email", "ben@example.org");
    await fill("First name", "Ben");
    screen.getByRole("button", { name: "Save" }).click();
    await waitFor(() => expect(sent("create_contact")).toMatchObject({ givenName: "Ben" }));

    (await screen.findByRole("button", { name: "Edit" })).click();
    await screen.findByRole("heading", { name: "Edit contact" });
    await fill("Last name", "Jones");
    screen.getByRole("button", { name: "Save" }).click();
    await waitFor(() => expect(sent("update_contact")).toMatchObject({ surname: "Jones" }));
  });

  it("löscht nach einer Rückfrage mit dem Ordner aus dem Postfach", async () => {
    const { fixture } = await renderShell();
    screen.getByRole("button", { name: "Delete" }).click();
    await fixture.whenStable();
    const step = screen.getByRole("group", { name: "Confirm deletion" });
    expect(step.querySelector("p")!.textContent).toBe(
      "Delete “Anna Smith”? The provider will move the contact to “Bin”.",
    );
    within(step).getByRole("button", { name: "Delete" }).click();
    await waitFor(() => expect(commands.count("delete_contact")).toBe(1));
  });

  it("nennt Nummern, Ordner und Geburtstage", () => {
    expect(phoneEntries(contactDetail({ mobilePhone: "1", businessPhones: ["2"], homePhones: ["3"] })).map((p) => p.label)).toEqual([
      "Mobile",
      "Work",
      "Home",
    ]);
    expect(folderName({ id: "x", name: null, isDefault: false, contactCount: 0 })).toBe("(No name)");
    expect(birthdayLabel("1604-07-21")).toBe("21 July");
  });
});

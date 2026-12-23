import { TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  message,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { MailStore } from "../mail/mail-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { LaneNavigator } from "./lane-navigator";
import { LanePeople } from "./lane-people";

describe("LanePeople", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [])
      .returns("mail_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("calendars", [])
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("contact_folders", CONTACT_FOLDERS)
      .returns("contact_changes", [])
      .returns("contacts", [contactSummary(), contactSummary({ id: "ct-ben", name: "Ben Hoff", email: "ben@example.org" })])
      .handles("contact_detail", (args) => contactDetail({ id: args["contactId"] as string }))
      .returns("person_history", {
        messages: [
          message({ id: "m1", conversationId: "c1", subject: "Projektplan" }),
          message({ id: "m2", conversationId: "c2", subject: "AW: Bericht", folderId: "archive-id", receivedAt: "2026-11-02T09:00:00Z" }),
        ],
        events: [],
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  /** Wie nach einem Klick auf einen Namen im Bereich Mail. */
  async function openPerson(address: string, name: string) {
    const { fixture } = await render(LanePeople);
    await waitFor(() => expect(TestBed.inject(SessionStore).account()).toBeTruthy());
    TestBed.inject(LaneNavigator).openPerson(address, name);
    return fixture;
  }

  const section = (name: RegExp) => screen.getByRole("region", { name });

  it("führt vom Verzeichnis zur Person und zurück", async () => {
    const { fixture } = await render(LanePeople);
    const row = await screen.findByRole("button", { name: /^Anna Berger/ });
    row.focus();
    row.click();
    await fixture.whenStable();

    expect(await screen.findByRole("region", { name: /^Offen/ })).toBeTruthy();
    expect(section(/^Offen/).textContent).toContain("Projektplan");
    expect(section(/^Offen/).textContent).toContain("Noch ohne Platz");
    expect(section(/^Bisher/).textContent).toContain("Bericht");
    expect(within(screen.getByRole("complementary")).getByText("+49 171 5550123")).toBeTruthy();
    expect(commands.calls.find((c) => c.cmd === "person_history")?.args).toEqual({
      addresses: ["anna.berger@example.org"],
    });
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Anna Berger" }));

    screen.getByRole("button", { name: "Zurück" }).click();
    await fixture.whenStable();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: /^Anna Berger/ }));
  });

  it("findet den Kontakt auch über eine weitere Adresse", async () => {
    commands.returns(
      "contact_detail",
      contactDetail({
        emailAddresses: [
          { name: null, address: "anna.berger@example.org" },
          { name: null, address: "Anna@privat.example" },
        ],
      }),
    );
    await openPerson("anna@privat.example", "A. B.");
    expect(await screen.findByRole("button", { name: "Bearbeiten" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Anna Berger" })).toBeTruthy();
    await waitFor(() =>
      expect(commands.calls.filter((c) => c.cmd === "person_history").at(-1)?.args).toEqual({
        addresses: ["anna.berger@example.org", "Anna@privat.example"],
      }),
    );
  });

  it("legt jemanden ohne Kontakt aus einer Mail an und kehrt in den alten Bereich zurück", async () => {
    commands.returns("contacts", []);
    const fixture = await openPerson("jana@example.org", "Jana Köhler");
    (await screen.findByRole("button", { name: "Als Kontakt anlegen" })).click();
    await fixture.whenStable();
    expect(screen.getByLabelText<HTMLInputElement>("Vorname").value).toBe("Jana");
    expect(screen.getByLabelText<HTMLInputElement>("Mail").value).toBe("jana@example.org");
    screen.getByText("Abbrechen").click();
    await fixture.whenStable();

    screen.getByRole("button", { name: "Zurück" }).click();
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
  });

  it("öffnet eine Mail der Person im Bereich Mail", async () => {
    commands.returns("search_messages", []);
    await openPerson("anna.berger@example.org", "Anna Berger");
    (await screen.findByRole("button", { name: /Projektplan/ })).click();
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
    expect(TestBed.inject(MailStore).selectedKey()).toBe("c1");
  });
});

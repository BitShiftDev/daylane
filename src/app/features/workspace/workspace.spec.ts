import { DeferBlockBehavior } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  conversation,
  message,
  status,
} from "../../testing/mock-commands";
import { Workspace } from "./workspace";
import { AREA_STORAGE_KEY } from "./workspace-store";

describe("Workspace", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("folder_messages", [message()])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("outbox_items", [])
      .returns("mail_changes", [])
      .returns("apply_mail_action", 1)
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", { events: [], syncedFrom: "2026-09-01T00:00:00Z", syncedUntil: "2028-01-01T00:00:00Z" })
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("contact_folders", CONTACT_FOLDERS)
      .returns("contacts", [contactSummary()])
      .returns("contact_detail", contactDetail());
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  it("startet mit Mail, schaltet zum Kalender und merkt sich das", async () => {
    await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");

    screen.getByRole("button", { name: "Kalender" }).click();

    expect(await screen.findByRole("heading", { name: "Meine Kalender" })).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Ordner" })).toBeNull();
    expect(localStorage.getItem(AREA_STORAGE_KEY)).toBe("calendar");
    expect(commands.count("sync_calendar")).toBe(1);
  });

  it("öffnet den zuletzt gewählten Bereich", async () => {
    localStorage.setItem(AREA_STORAGE_KEY, "calendar");
    await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    expect(await screen.findByRole("heading", { name: "Meine Kalender" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Kalender" }).getAttribute("aria-current")).toBe("page");
  });

  it("öffnet aus den Kontakten eine neue Mail im Mailbereich", async () => {
    const { fixture } = await render(Workspace, { deferBlockBehavior: DeferBlockBehavior.Playthrough });
    screen.getByRole("button", { name: "Kontakte" }).click();

    (await screen.findByText("Anna Berger")).closest("button")!.click();
    await fixture.whenStable();
    (await screen.findByRole("button", { name: /Mail schreiben/ })).click();

    expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");
    expect(localStorage.getItem(AREA_STORAGE_KEY)).toBe("mail");
    const to = (await screen.findByLabelText(/^An/)) as HTMLInputElement;
    expect(to.value).toBe("Anna Berger <anna.berger@example.org>");
  });
});

import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  conversation,
  detail,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { CalendarStore } from "../calendar/calendar-store";
import { ContactsStore } from "../contacts/contacts-store";
import { ComposeStore } from "../mail/compose-store";
import { MailStore } from "../mail/mail-store";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import { WorkspaceStore } from "../workspace/workspace-store";

const HIT = message({ id: "hit", conversationId: "conv-hit", subject: "Plan B", folderId: "news-id" });

describe("QuickFind", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("settings", settingsState({ general: { layout: "classic" } }))
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation(), conversation(HIT)])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("pending_changes", [])
      .returns("apply_mail_action", 1)
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .returns("sync_contacts", { foldersChanged: 0, contactsChanged: 0 })
      .returns("contact_folders", CONTACT_FOLDERS)
      .returns("contacts", [contactSummary()])
      .returns("contact_detail", contactDetail())
      .returns("suggest_recipients", [
        { name: "Anna Berger", address: "anna.berger@example.org", source: "contact" },
        { name: "Jana Köhler", address: "jana@example.org", source: "recent" },
      ])
      .returns("search_messages", [HIT]);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function start() {
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await fixture.whenStable();
    await waitFor(() => expect(TestBed.inject(MailStore).listEntries()).toHaveLength(2));
    return fixture;
  }

  const press = (target: Element, key: string, ctrlKey = false) =>
    target.dispatchEvent(
      new KeyboardEvent("keydown", { key, ctrlKey, bubbles: true, cancelable: true }),
    );
  const dialog = () => screen.queryByRole("dialog", { name: "Suchen" });
  const field = () => within(dialog()!).getByRole<HTMLInputElement>("combobox");
  const area = () => TestBed.inject(WorkspaceStore).area();

  async function find(query: string, option: string | RegExp) {
    const fixture = await start();
    await search(fixture, query, option);
    return fixture;
  }

  async function search(
    fixture: Awaited<ReturnType<typeof start>>,
    query: string,
    option: string | RegExp,
  ) {
    press(document.body, "k", true);
    await fixture.whenStable();
    expect(document.activeElement).toBe(field());
    field().value = query;
    field().dispatchEvent(new Event("input", { bubbles: true }));
    (await within(dialog()!).findByRole("option", { name: option })).click();
    await fixture.whenStable();
    expect(dialog()).toBeNull();
  }

  it("öffnet sich über die Lupe und schließt mit Esc oder noch einmal Strg+K", async () => {
    const fixture = await start();
    for (const close of [() => press(field(), "Escape"), () => press(field(), "k", true)]) {
      screen.getByRole("button", { name: "Suchen" }).click();
      await fixture.whenStable();
      close();
      await fixture.whenStable();
      expect(dialog()).toBeNull();
    }
  });

  it("hat den Fokus sofort, damit Weitertippen keine Kürzel auslöst", async () => {
    await start();
    press(document.body, "k", true);
    expect(document.activeElement).toBe(field());
  });

  it("lässt die Kürzel dahinter ruhen", async () => {
    const fixture = await start();
    press(document.body, "k", true);
    await fixture.whenStable();
    press(field(), "2", true);
    expect(area()).toBe("mail");
  });

  it("öffnet einen Ordner und setzt den Fokus auf seine Liste", async () => {
    await find("news", /^Newsletter/);
    expect(TestBed.inject(MailStore).selectedFolderId()).toBe("news-id");
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Newsletter" }));
  });

  it("öffnet eine Mail in ihrem Ordner", async () => {
    await find("plan", /^Plan B/);
    const mail = TestBed.inject(MailStore);
    await waitFor(() => expect(mail.selectedEntry()?.latest.id).toBe("hit"));
    expect(mail.selectedFolderId()).toBe("news-id");
    expect(mail.searching()).toBe(false);
  });

  it("öffnet einen Kontakt in den Kontakten", async () => {
    await find("anna", /^Anna Berger/);
    expect(area()).toBe("contacts");
    await waitFor(() =>
      expect(TestBed.inject(ContactsStore).selectedId()).toBe(contactSummary().id),
    );
  });

  it("lässt ein offenes Kontaktformular stehen", async () => {
    const fixture = await start();
    TestBed.inject(ContactsStore).startCreate();
    await search(fixture, "anna", /^Anna Berger/);
    expect(area()).toBe("contacts");
    expect(TestBed.inject(ContactsStore).editor()?.mode).toBe("create");
  });

  it("zeigt zu Personen ohne Kontakt ihre Mails", async () => {
    await find("jana", "Jana Köhler, Mails mit jana@example.org");
    expect(area()).toBe("mail");
    expect(TestBed.inject(MailStore).query()).toBe("jana@example.org");
  });

  it("wechselt im offenen Kalender die Ansicht", async () => {
    const fixture = await find("woche", "Woche im Kalender");
    await screen.findByRole("heading", { name: "Meine Kalender" });
    await search(fixture, "monat", "Monat im Kalender");
    await waitFor(() => {
      const { start, end } = TestBed.inject(CalendarStore).range()!;
      expect(end.getTime() - start.getTime()).toBeGreaterThan(27 * 86_400_000);
    });
  });

  it("behält beim Öffnen eines Ordners die angefangene Mail", async () => {
    const fixture = await start();
    TestBed.inject(ComposeStore).openNew();
    await fixture.whenStable();
    await search(fixture, "news", /^Newsletter/);
    expect(TestBed.inject(ComposeStore).draft()).not.toBeNull();
  });

  it("wechselt zur Zeitspur", async () => {
    await find("zeitspur", "Zur Zeitspur wechseln");
    expect(TestBed.inject(SettingsStore).settings().general.layout).toBe("lane");
  });
});

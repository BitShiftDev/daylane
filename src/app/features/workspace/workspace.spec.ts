import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  CONTACT_FOLDERS,
  FOLDERS,
  MockCommands,
  contactDetail,
  contactSummary,
  conversation,
  message,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "./workspace";

describe("Workspace", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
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

  /** Lädt wie die App zuerst die Einstellungen, hier mit der klassischen Oberfläche. */
  async function renderClassic() {
    commands.returns("settings", settingsState({ general: { layout: "classic" } }));
    const result = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return result;
  }

  it("startet mit Mail, schaltet zum Kalender und merkt sich das", async () => {
    await renderClassic();
    expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");

    screen.getByRole("button", { name: "Kalender" }).click();

    expect(await screen.findByRole("heading", { name: "Meine Kalender" })).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Ordner" })).toBeNull();
    expect(commands.savedSettings()?.general.lastArea).toBe("calendar");
    expect(commands.count("sync_calendar")).toBe(1);
  });

  it("öffnet aus den Kontakten eine neue Mail im Mailbereich", async () => {
    const { fixture } = await renderClassic();
    screen.getByRole("button", { name: "Kontakte" }).click();
    await screen.findByRole("navigation", { name: "Kontaktordner" });

    (await screen.findByText("Anna Berger")).closest("button")!.click();
    await fixture.whenStable();
    (await screen.findByRole("button", { name: /Mail schreiben/ })).click();

    expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");
    expect(commands.savedSettings()?.general.lastArea).toBe("mail");
    const to = (await screen.findByLabelText(/^An/)) as HTMLInputElement;
    expect(to.value).toBe("Anna Berger <anna.berger@example.org>");
  });

  it("öffnet die Einstellungen, ohne sie als letzten Bereich zu merken", async () => {
    await renderClassic();
    screen.getByRole("button", { name: "Einstellungen" }).click();

    expect(await screen.findByRole("heading", { name: "Konten" })).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Ordner" })).toBeNull();
    expect(commands.count("update_settings")).toBe(0);
  });

  it("blendet die Seitenleiste mit Strg+B aus, merkt sich das und behält den Fokus", async () => {
    const { container, fixture } = await renderClassic();
    const folder = await screen.findByRole("button", { name: /^Posteingang/ });
    folder.focus();

    folder.dispatchEvent(
      new KeyboardEvent("keydown", { key: "b", ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await fixture.whenStable();

    expect(container.querySelector("app-mail-shell")?.classList).toContain("side-hidden");
    expect(commands.savedSettings()?.classic.sideHidden).toBe(true);
    const toggle = screen.getByRole("button", { name: "Seitenleiste" });
    expect(document.activeElement).toBe(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    // „Neue Mail“ steht jetzt auch im Kopf der Liste.
    const list = screen.getByRole("region", { name: "Posteingang" });
    expect(within(list).getByRole("button", { name: "Neue Mail" })).toBeTruthy();
  });

  it("zeigt ohne eigene Wahl die Zeitspur mit Kopfzeile statt Leiste", async () => {
    const { container } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });

    expect(container.querySelector(".rail")).toBeNull();
    expect(document.documentElement.dataset["layout"]).toBe("lane");
    const today = new Intl.DateTimeFormat("de-DE", {
      weekday: "long",
      day: "numeric",
      month: "long",
    }).format(new Date());
    expect(screen.getByText(today)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mail" }).getAttribute("aria-current")).toBe("page");

    screen.getByRole("button", { name: "Personen" }).click();
    expect(await screen.findByRole("heading", { name: "Personen" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Personen" }).getAttribute("aria-current")).toBe("page");

    screen.getByRole("button", { name: "Tastenkürzel" }).click();
    expect(await screen.findByRole("dialog", { name: "Tastenkürzel" })).toBeTruthy();
  });

  it("zeigt den Kalender je nach Oberfläche und behält beim Wechsel die Ansicht", async () => {
    commands
      .returns("settings", settingsState({ general: { layout: "lane" } }))
      .returns("calendar_changes", []);
    const { container } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    const settings = TestBed.inject(SettingsStore);
    await settings.load();
    screen.getByRole("button", { name: "Kalender" }).click();

    (await screen.findByRole("button", { name: "Monat" })).click();
    await vi.waitFor(() => expect(container.querySelector("app-lane-month")).toBeTruthy());
    expect(container.querySelector("full-calendar")).toBeNull();

    settings.update("general", { layout: "classic" });
    await vi.waitFor(() => expect(container.querySelector("full-calendar")).toBeTruthy());
    expect(container.querySelector("app-lane-calendar")).toBeNull();
    expect(screen.getByRole("button", { name: "Monat" }).getAttribute("aria-pressed")).toBe("true");
  });

  describe("Tastenkürzel", () => {
    async function press(key: string, init: KeyboardEventInit = {}) {
      document.body.dispatchEvent(
        new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }),
      );
    }

    it("wechselt mit Strg+1 bis Strg+4 die Bereiche", async () => {
      const { fixture } = await renderClassic();
      await screen.findByRole("navigation", { name: "Ordner" });

      await press("2", { ctrlKey: true });
      expect(await screen.findByRole("heading", { name: "Meine Kalender" })).toBeTruthy();
      await press("3", { ctrlKey: true });
      expect(await screen.findByRole("navigation", { name: "Kontaktordner" })).toBeTruthy();
      await press("4", { ctrlKey: true });
      expect(await screen.findByRole("heading", { name: "Konten" })).toBeTruthy();
      await press("1", { ctrlKey: true });
      await fixture.whenStable();
      expect(await screen.findByRole("navigation", { name: "Ordner" })).toBeTruthy();
    });

    it("zeigt mit ? die Übersicht, den offenen Bereich zuerst", async () => {
      const { fixture } = await renderClassic();
      await screen.findByRole("navigation", { name: "Ordner" });
      screen.getByRole("button", { name: "Kontakte" }).click();
      await screen.findByRole("navigation", { name: "Kontaktordner" });

      await press("?", { shiftKey: true });
      await fixture.whenStable();

      const dialog = screen.getByRole("dialog", { name: "Tastenkürzel" });
      const groups = within(dialog)
        .getAllByRole("heading", { level: 3 })
        .map((h) => h.textContent);
      expect(groups).toEqual(["Allgemein", "Kontakte", "Mail", "Kalender"]);
      const row = within(dialog).getByText("Allen antworten").closest(".row")!;
      expect([...row.querySelectorAll("kbd")].map((k) => k.textContent)).toEqual([
        "Umschalt",
        "R",
        "Strg",
        "Umschalt",
        "R",
      ]);

      // Andere Kürzel ruhen, solange die Übersicht offen ist.
      await press("n");
      await fixture.whenStable();
      expect(screen.queryByRole("heading", { name: "Neuer Kontakt" })).toBeNull();

      await press("?", { shiftKey: true });
      await fixture.whenStable();
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    it("schaltet im Kalender mit W und M die Ansicht", async () => {
      const { fixture } = await renderClassic();
      await screen.findByRole("navigation", { name: "Ordner" });
      await press("2", { ctrlKey: true });
      await screen.findByRole("heading", { name: "Meine Kalender" });

      await press("m");
      await fixture.whenStable();
      expect(screen.getByRole("button", { name: "Monat" }).getAttribute("aria-pressed")).toBe("true");
      await press("w");
      await fixture.whenStable();
      expect(screen.getByRole("button", { name: "Woche" }).getAttribute("aria-pressed")).toBe("true");
      expect(commands.savedSettings()?.calendar.view).toBe("timeGridWeek");
    });

    it("legt in den Kontakten mit N einen Kontakt an", async () => {
      const { fixture } = await renderClassic();
      await screen.findByRole("navigation", { name: "Ordner" });
      await press("3", { ctrlKey: true });
      await screen.findByRole("navigation", { name: "Kontaktordner" });

      await press("n");
      await fixture.whenStable();

      expect(screen.getByRole("heading", { name: "Neuer Kontakt" })).toBeTruthy();
    });
  });
});

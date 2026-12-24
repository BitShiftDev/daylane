import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, MAILBOX, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { ColorScheme } from "./color-scheme";
import { SettingsPage } from "./settings-page";
import { SettingsStore } from "./settings-store";

/** Editor, Notiz und Regeln folgen in späteren Phasen; Farbrollen und Erinnerungen stehen in Konstanten. */
const STILL_GERMAN = "app-mail-editor, app-auto-reply-section, app-rules-section, app-color-settings, #settings-reminder, #settings-all-day-reminder";

describe("Einstellungen auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, MAILBOX] }))
      .returns("settings", settingsState({ background: { syncIntervalSecs: 600 } }));
  });

  afterEach(() => {
    commands.clear();
    document.documentElement.removeAttribute("style");
  });

  async function renderPage() {
    const result = await render(SettingsPage, {
      providers: [{ provide: ColorScheme, useValue: { dark: signal(false) } }],
    });
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return result;
  }

  const labels = (id: string) =>
    [...document.querySelector<HTMLSelectElement>(id)!.options].map((o) => o.textContent.trim());

  it("zeigen alle Abschnitte ohne deutsche Reste", async () => {
    const { container } = await renderPage();
    const nav = screen.getByRole("navigation", { name: "Settings sections" });
    expect([...nav.querySelectorAll("button")].map((b) => b.textContent.trim())).toEqual([
      "Accounts",
      "General",
      "Colours",
      "Mail",
      "Automatic replies",
      "Rules",
      "Calendar",
      "Notifications",
      "Background",
    ]);
    container.querySelectorAll(STILL_GERMAN).forEach((part) => part.remove());
    expect(germanIn(container)).toEqual([]);
  });

  it("bilden Auswahl und Hinweise als englische Sätze", async () => {
    const { container } = await renderPage();
    expect(labels("#settings-first-day")).toEqual(["Monday", "Sunday", "Saturday"]);
    expect(labels("#settings-day-start")[0]).toBe("05:00");
    expect(labels("#settings-send-delay")).toContain("30 seconds");
    expect(labels("#settings-sync-interval")).toEqual([
      "Every minute",
      "Every 2 minutes",
      "Every 5 minutes",
      "Every 15 minutes",
      "Every 30 minutes",
      "Every hour",
      "Every 10 minutes",
    ]);
    expect(container.textContent).toContain(`It appears below every new message from ${ACCOUNT.email}, where`);
    expect(container.textContent).toContain(
      "until you mark it with “Read”. For shared mailboxes, you set this under “Accounts”.",
    );
  });

  describe("mit amerikanischem System", () => {
    inEnglish("en-US");

    it("nennen Uhrzeiten mit AM und PM", async () => {
      await renderPage();
      expect(labels("#settings-day-start").map((l) => l.replace(/\s/g, " "))).toContain("12:00 PM");
    });
  });
});

import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { ACCOUNT, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { SettingsPage } from "./settings-page";
import { SettingsStore } from "./settings-store";

describe("SettingsPage", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("sign_out", null);
  });

  afterEach(() => commands.clear());

  /** Lädt die Einstellungen nach dem Rendern; vorher darf das TestBed nichts erzeugen. */
  async function renderPage() {
    const result = await render(SettingsPage);
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return result;
  }

  function select(label: RegExp | string): HTMLSelectElement {
    return screen.getByLabelText(label) as HTMLSelectElement;
  }

  function choose(label: RegExp | string, value: string): void {
    const field = select(label);
    field.value = value;
    field.dispatchEvent(new Event("change"));
  }

  it("zeigt die gespeicherten Werte", async () => {
    commands.returns(
      "settings",
      settingsState({
        general: { startArea: "calendar", theme: "dark" },
        mail: { markReadOnOpen: false },
        calendar: { firstDay: 0, dayStartMinutes: 8 * 60, defaultReminder: null },
        background: { syncIntervalSecs: 300 },
      }),
    );
    await renderPage();

    expect(select("Beim Start öffnen").value).toBe("calendar");
    expect(select("Design").value).toBe("dark");
    expect((screen.getByLabelText(/Konversationen/) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText(/beim Öffnen als gelesen/) as HTMLInputElement).checked).toBe(false);
    expect(select("Woche beginnt am").value).toBe("0");
    expect(select("Tag und Woche zeigen ab").value).toBe("480");
    expect(select("Erinnerung für neue Termine").value).toBe("none");
    expect(select(/ganztägige Termine/).value).toBe("1440");
    expect(select("Neue Mails abrufen").value).toBe("300");
    expect(screen.getByText("0b6f2c1e-1d2a-4c3b-9e8f-123456789abc")).toBeTruthy();
  });

  it("zeigt einen ungewöhnlichen Wert als eigene Wahl", async () => {
    commands.returns("settings", settingsState({ background: { syncIntervalSecs: 600 } }));
    await renderPage();
    expect(select("Neue Mails abrufen").selectedOptions[0].textContent?.trim()).toBe("Alle 10 Minuten");
  });

  it("zeigt die Zeitspur als Vorgabe und nennt die Kontakte dort Personen", async () => {
    await renderPage();
    const labels = () => [...select("Beim Start öffnen").options].map((o) => o.textContent!.trim());
    const group = screen.getByRole("group", { name: "Oberfläche" });
    expect(group.querySelector<HTMLInputElement>(":checked")?.value).toBe("lane");
    expect(labels()).toContain("Personen");

    (screen.getByRole("radio", { name: "Klassisch" }) as HTMLInputElement).click();
    await vi.waitFor(() => expect(labels()).toContain("Kontakte"));
    expect(labels()).not.toContain("Personen");
  });

  it("speichert jede Änderung sofort", async () => {
    await renderPage();

    choose("Beim Start öffnen", "contacts");
    (screen.getByRole("radio", { name: "Klassisch" }) as HTMLInputElement).click();
    choose("Woche beginnt am", "6");
    choose("Erinnerung für neue Termine", "none");
    choose("Neue Mails abrufen", "900");
    (screen.getByLabelText(/beim Öffnen als gelesen/) as HTMLInputElement).click();
    (screen.getByLabelText(/An Termine erinnern/) as HTMLInputElement).click();

    await vi.waitFor(() => expect(commands.count("update_settings")).toBe(7));
    const saved = commands.savedSettings()!;
    expect(saved.general.startArea).toBe("contacts");
    expect(saved.general.layout).toBe("classic");
    expect(saved.calendar.firstDay).toBe(6);
    expect(saved.calendar.defaultReminder).toBeNull();
    expect(saved.background.syncIntervalSecs).toBe(900);
    expect(saved.mail.markReadOnOpen).toBe(false);
    expect(saved.notifications.reminders).toBe(false);
  });

  it("läuft auf Wunsch bei geschlossenem Fenster weiter und lässt sich beenden", async () => {
    commands.returns("quit", null);
    await renderPage();

    (screen.getByLabelText(/Bei geschlossenem Fenster weiterlaufen/) as HTMLInputElement).click();
    await vi.waitFor(() => expect(commands.savedSettings()?.background.keepRunning).toBe(true));

    screen.getByRole("button", { name: "Daylane beenden" }).click();
    await vi.waitFor(() => expect(commands.count("quit")).toBe(1));
  });

  it("meldet sich erst nach Rückfrage ab", async () => {
    await renderPage();
    await screen.findByText(ACCOUNT.displayName!);

    screen.getByRole("button", { name: "Abmelden" }).click();
    expect(commands.count("sign_out")).toBe(0);
    const confirm = await screen.findByRole("group", { name: "Abmelden bestätigen" });
    expect(confirm.textContent).toContain("Einstellungen bleiben");

    (confirm.querySelector("button.danger") as HTMLButtonElement).click();
    await vi.waitFor(() => expect(commands.count("sign_out")).toBe(1));
  });

  it("zeigt, wenn die Datei zurückgesetzt werden musste", async () => {
    commands.returns(
      "settings",
      settingsState({}, { problem: "Einstellungen waren fehlerhaft und wurden zurückgesetzt" }),
    );
    await renderPage();
    expect(screen.getByRole("alert").textContent).toContain("zurückgesetzt");
  });

  it("klappt die technischen Angaben ein", async () => {
    await renderPage();
    const details = screen.getByText("Technische Angaben").closest("details")!;
    expect(details.open).toBe(false);
    expect(details.textContent).toContain("0b6f2c1e-1d2a-4c3b-9e8f-123456789abc");
  });

  it("springt aus der Leiste zum Abschnitt, samt Fokus", async () => {
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    onTestFinished(() => {
      Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    });
    const { fixture } = await renderPage();
    const button = screen.getByRole("button", { name: "Kalender" });
    button.click();
    await fixture.whenStable();
    expect(scroll).toHaveBeenCalledOnce();
    expect(button.getAttribute("aria-current")).toBe("true");
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Kalender" }));
  });
});

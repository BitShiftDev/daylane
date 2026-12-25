import { inject, provideEnvironmentInitializer } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { render, screen } from "@testing-library/angular";

import { UnsavedQuestion } from "../../shared/unsaved-question";
import { ACCOUNT, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { MailEditor } from "../mail/mail-editor";
import { WorkspaceStore } from "../workspace/workspace-store";
import { SettingsPage } from "./settings-page";
import { SettingsStore } from "./settings-store";

describe("SettingsPage", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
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

  /** Wechselt über die Leiste zum Abschnitt. */
  async function open(section: string): Promise<void> {
    screen.getByRole("button", { name: section }).click();
    await screen.findByRole("heading", { name: section, level: 2 });
  }

  it("zeigt die gespeicherten Werte", async () => {
    commands.returns(
      "settings",
      settingsState({
        general: { startArea: "calendar", theme: "dark", showMascot: false },
        mail: { markReadOnOpen: false },
        calendar: { firstDay: 0, dayStartMinutes: 8 * 60, defaultReminder: null },
        background: { syncIntervalSecs: 300 },
      }),
    );
    await renderPage();

    expect(select("Beim Start öffnen").value).toBe("calendar");
    expect(select("Design").value).toBe("dark");
    expect((screen.getByLabelText("Dayli anzeigen") as HTMLInputElement).checked).toBe(false);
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
    await open("Allgemein");
    const labels = () => [...select("Beim Start öffnen").options].map((o) => o.textContent!.trim());
    const group = screen.getByRole("group", { name: "Oberfläche" });
    expect(group.querySelector<HTMLInputElement>(":checked")?.value).toBe("lane");
    expect(labels()).toContain("Personen");

    (screen.getByRole("radio", { name: "Klassisch" }) as HTMLInputElement).click();
    await vi.waitFor(() => expect(labels()).toContain("Kontakte"));
    expect(labels()).not.toContain("Personen");
  });

  it("bietet die Sprachen in ihrer eigenen Sprache an und zeigt ohne Angabe Deutsch", async () => {
    await renderPage();
    await open("Allgemein");
    const field = select("Anzeigesprache");
    expect([...field.options].map((o) => o.textContent!.trim())).toEqual([
      "Wie das System",
      "Deutsch",
      "English",
    ]);
    expect(field.value).toBe("de");
    expect(field.disabled).toBe(false);
  });

  it("zeigt, warum sich die Sprache nicht speichern ließ, und bleibt bei der alten", async () => {
    commands
      .returns("settings", settingsState({ general: { language: "system" } }))
      .fails("update_settings", { kind: "other", message: "Einstellungen nicht gespeichert: voll" });
    await renderPage();
    await open("Allgemein");
    choose("Anzeigesprache", "en");
    expect((await screen.findByRole("alert")).textContent).toContain("nicht gespeichert: voll");
    await vi.waitFor(() => expect(select("Anzeigesprache").value).toBe("system"));
  });

  it("sperrt die Sprachwahl, solange eine Anmeldung im Browser wartet", async () => {
    const { fixture } = await renderPage();
    await open("Allgemein");
    commands.waits("sign_in");
    void TestBed.inject(SessionStore).signIn();
    await fixture.whenStable();
    expect(select("Anzeigesprache").disabled).toBe(true);
    expect(screen.getByText(/Im Browser wartet gerade/)).toBeTruthy();
  });

  it("fragt vor dem Wechsel der Sprache nach einer halb fertigen Regel", async () => {
    await renderPage();
    await open("Regeln");
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    const name = (await screen.findByLabelText("Name")) as HTMLInputElement;
    name.value = "Rechnungen";
    name.dispatchEvent(new Event("input"));
    await open("Allgemein");
    choose("Anzeigesprache", "en");
    const question = TestBed.inject(UnsavedQuestion);
    await vi.waitFor(() => expect(question.question()?.what).toBe("Die Regel"));
    expect(select("Anzeigesprache").value).toBe("de");
    expect(commands.count("update_settings")).toBe(0);
  });

  it("speichert jede Änderung sofort", async () => {
    await renderPage();
    await open("Allgemein");

    choose("Beim Start öffnen", "contacts");
    (screen.getByRole("radio", { name: "Klassisch" }) as HTMLInputElement).click();
    (screen.getByRole("switch", { name: "Dayli anzeigen" }) as HTMLInputElement).click();
    choose("Woche beginnt am", "6");
    choose("Erinnerung für neue Termine", "none");
    choose("Neue Mails abrufen", "900");
    (screen.getByLabelText(/beim Öffnen als gelesen/) as HTMLInputElement).click();
    (screen.getByLabelText(/An Termine erinnern/) as HTMLInputElement).click();

    await vi.waitFor(() => expect(commands.count("update_settings")).toBe(8));
    const saved = commands.savedSettings()!;
    expect(saved.general.startArea).toBe("contacts");
    expect(saved.general.layout).toBe("classic");
    expect(saved.general.showMascot).toBe(false);
    expect(saved.calendar.firstDay).toBe(6);
    expect(saved.calendar.defaultReminder).toBeNull();
    expect(saved.background.syncIntervalSecs).toBe(900);
    expect(saved.mail.markReadOnOpen).toBe(false);
    expect(saved.notifications.reminders).toBe(false);
  });

  it("läuft auf Wunsch bei geschlossenem Fenster weiter und lässt sich beenden", async () => {
    commands.returns("quit", null);
    await renderPage();
    await open("Hintergrund");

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

  it("zeigt immer nur einen Abschnitt und wechselt aus der Leiste, samt Fokus", async () => {
    await renderPage();
    const headings = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(headings()).toEqual(["Konten"]);

    await open("Kalender");
    expect(headings()).toEqual(["Kalender"]);
    expect(screen.getByRole("button", { name: "Kalender" }).getAttribute("aria-current")).toBe("page");
    expect(screen.getByRole("button", { name: "Konten" }).hasAttribute("aria-current")).toBe(false);
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Kalender" }));
    expect(screen.getByRole("group", { name: "Erinnerungen" })).toBeTruthy();
  });

  it("öffnet auf Wunsch gleich einen bestimmten Abschnitt", async () => {
    const { fixture } = await render(SettingsPage, {
      providers: [
        provideEnvironmentInitializer(() => inject(WorkspaceStore).openSettings("settings-absence")),
      ],
    });
    await fixture.whenStable();
    expect(screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent)).toEqual(["Abwesenheit"]);
    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Abwesenheit" }));
  });

  it("behält eine angefangene Regel beim Wechsel des Abschnitts", async () => {
    commands.returns("mail_rules", []);
    await renderPage();
    await open("Regeln");
    (await screen.findByRole("button", { name: "Neue Regel" })).click();
    await vi.waitFor(() => expect(screen.queryByRole("button", { name: "Neue Regel" })).toBeNull());
    expect(screen.queryByRole("heading", { name: "Aufräumen und Verlauf" })).toBeNull();

    await open("Mail");
    await open("Regeln");
    expect(screen.queryByRole("button", { name: "Neue Regel" })).toBeNull();
  });

  it("speichert die Bedenkzeit und bietet auch einen eigenen Wert an", async () => {
    commands.returns("settings", settingsState({ mail: { sendDelaySecs: 15 } }));
    const { fixture } = await renderPage();
    await open("Mail");
    expect(select("Bedenkzeit nach „Senden“").selectedOptions[0].textContent?.trim()).toBe("15 Sekunden");
    choose("Bedenkzeit nach „Senden“", "0");
    await fixture.whenStable();
    expect(commands.savedSettings()?.mail.sendDelaySecs).toBe(0);
  });

  it("speichert die Signatur beim Verlassen des Editors", async () => {
    const { fixture } = await renderPage();
    await open("Mail");
    const editor = fixture.debugElement.query(By.directive(MailEditor)).componentInstance as MailEditor;
    editor.value.set("<p>Viele Grüße</p>");
    await fixture.whenStable();
    screen.getByRole("textbox", { name: "Signatur" }).dispatchEvent(new Event("focusout", { bubbles: true }));
    await fixture.whenStable();
    expect(commands.savedSettings()?.mail.signatures).toEqual({ [ACCOUNT.id]: "<p>Viele Grüße</p>" });
    expect(screen.queryByRole("button", { name: "Bild einfügen" })).toBeNull();
  });
});

import { DOCUMENT } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { ReloadMemory } from "../../shared/reload-memory";
import { SelectMenus } from "../../shared/select-menu";
import { UnsavedInputs } from "../../shared/unsaved-question";
import { germanIn, inEnglish } from "../../testing/language";
import { ACCOUNT, MockCommands, settingsState, status } from "../../testing/mock-commands";
import { LanguageSwitch } from "../settings/language-switch";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { AccountHome } from "./account-home";
import { SessionStore } from "./session-store";

const CLIENT_ID = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

describe("Sprachwahl auf der Anmeldeseite", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status())
      .returns("settings", settingsState({ general: { language: "system" } }));
  });

  afterEach(() => {
    commands.clear();
    sessionStorage.clear();
  });

  async function open() {
    const result = await render(AccountHome);
    await TestBed.inject(SettingsStore).load();
    await result.fixture.whenStable();
    return result;
  }

  /** Neue Seite nach dem Speichern; jsdom lädt nicht selbst neu. */
  async function reload() {
    TestBed.inject(ReloadMemory).save();
    TestBed.resetTestingModule();
    return open();
  }

  const field = (label = "Anzeigesprache") =>
    screen.getByLabelText<HTMLSelectElement>(label, { selector: "select" });

  function choose(value: string): void {
    field().value = value;
    field().dispatchEvent(new Event("change", { bubbles: true }));
  }

  function type(label: string, value: string): void {
    const input = screen.getByLabelText<HTMLInputElement>(label);
    input.value = value;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }

  it("bietet dieselben Sprachen an wie die Einstellungen, jede in ihrer eigenen", async () => {
    await open();
    expect([...field().options].map((o) => [o.value, o.textContent.trim(), o.lang])).toEqual([
      ["system", "Wie das System", ""],
      ["de", "Deutsch", "de"],
      ["en", "English", "en"],
    ]);
    expect(field().value).toBe("system");

    // Auch die aufgeklappte Liste sagt Screenreadern, welche Sprache es ist.
    TestBed.inject(SelectMenus).open(field());
    expect(document.querySelector('[role="option"][lang="en"]')?.textContent).toContain("English");
    TestBed.inject(SelectMenus).close();
  });

  it("steht auch da, wenn die Client-ID fehlt oder die Datenbank beiseiteliegt", async () => {
    commands.returns("auth_status", status({ configured: false, setAside: "/alt.sqlite" }));
    await open();
    expect(screen.getByRole("heading", { name: "Client-ID fehlt" })).toBeTruthy();
    expect(field().disabled).toBe(false);
  });

  it("wechselt über denselben Weg wie die Einstellungen", async () => {
    await open();
    const request = vi.spyOn(TestBed.inject(LanguageSwitch), "request").mockResolvedValue();
    choose("de");
    expect(request).toHaveBeenCalledWith("de");
    expect(field().value).toBe("system");
  });

  it("sagt, warum sich die Wahl nicht speichern ließ, und bleibt bei der alten", async () => {
    commands.fails("update_settings", { kind: "other", message: "Einstellungen nicht gespeichert: voll" });
    const { fixture } = await open();
    choose("en");
    expect((await screen.findByRole("alert")).textContent).toContain("nicht gespeichert: voll");
    await vi.waitFor(() => expect(field().value).toBe("system"));

    screen.getByRole("button", { name: "Meldung schließen" }).click();
    await fixture.whenStable();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("ist gesperrt, solange die Anmeldung im Browser wartet, und sagt warum", async () => {
    const { fixture } = await open();
    const waiting = commands.waits("sign_in");
    const signingIn = TestBed.inject(SessionStore).signIn();
    await fixture.whenStable();
    expect(field().disabled).toBe(true);
    const note = document.getElementById(field().getAttribute("aria-describedby")!);
    expect(note?.textContent).toContain("sobald die Anmeldung fertig oder abgebrochen ist");

    waiting.resolve(ACCOUNT);
    await signingIn;
    await fixture.whenStable();
    expect(field().disabled).toBe(false);
    expect(field().hasAttribute("aria-describedby")).toBe(false);
  });

  it("zeigt die Rückfrage auch ohne Konto", async () => {
    await open();
    TestBed.inject(UnsavedInputs).add({ what: "Die Mail", unsaved: () => true });
    choose("en");
    expect(await screen.findByRole("dialog", { name: "Eingaben verwerfen?" })).toBeTruthy();
    expect(commands.count("update_settings")).toBe(0);
  });

  it("behält beim Neuladen Fokus und Eingaben, aber nur einmal", async () => {
    await open();
    expect(document.activeElement).not.toBe(field());
    type("Client-ID", CLIENT_ID);
    type("Tenant", "firma");

    await reload();
    expect(document.activeElement).toBe(field());
    expect(screen.getByLabelText<HTMLInputElement>("Client-ID").value).toBe(CLIENT_ID);
    expect(screen.getByLabelText<HTMLInputElement>("Tenant").value).toBe("firma");
    expect(screen.getByLabelText("Client-ID").closest("details")!.open).toBe(true);

    TestBed.resetTestingModule();
    await open();
    expect(document.activeElement).not.toBe(field());
    expect(screen.getByLabelText<HTMLInputElement>("Client-ID").value).toBe("");
    expect(screen.getByLabelText("Client-ID").closest("details")!.open).toBe(false);
  });

  it("zeigt nach dem Neuladen weiter, was die IT tun muss, und versucht dieselbe Anmeldung noch einmal", async () => {
    commands.fails("sign_in", { kind: "adminConsentRequired", message: "AADSTS90094" });
    await open();
    const registration = { clientId: CLIENT_ID, tenant: "firma.example" };
    await TestBed.inject(SessionStore).signIn({ registration });

    const { fixture } = await reload();
    expect(
      screen.getByRole("heading", { name: "Deine Organisation muss Daylane erst freigeben" }),
    ).toBeTruthy();
    expect(screen.getByText(new RegExp(`firma.example/adminconsent\\?client_id=${CLIENT_ID}`))).toBeTruthy();
    screen.getByRole("button", { name: "Noch einmal anmelden" }).click();
    await fixture.whenStable();
    expect(commands.calls.filter((c) => c.cmd === "sign_in").at(-1)!.args).toMatchObject({ registration });
  });

  it("öffnet nach der Anmeldung nicht die Einstellungen", async () => {
    const reloadPage = vi.fn();
    TestBed.overrideProvider(DOCUMENT, { useValue: { location: { reload: reloadPage } } });
    await TestBed.inject(LanguageSwitch).switchTo("en");
    expect(reloadPage).toHaveBeenCalledOnce();

    TestBed.resetTestingModule();
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("nennt sich Anzeigesprache und steht ohne deutsche Reste da", async () => {
      const { fixture, container } = await open();
      expect([...field("Display language").options].map((o) => o.textContent.trim())).toEqual([
        "Same as system",
        "Deutsch",
        "English",
      ]);
      commands.waits("sign_in");
      void TestBed.inject(SessionStore).signIn();
      await fixture.whenStable();
      expect(container.textContent).toContain("You can change the language again once sign-in");
      expect(germanIn(container)).toEqual([]);
    });
  });
});

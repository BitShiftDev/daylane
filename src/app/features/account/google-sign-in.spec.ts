import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  FOLDERS,
  GOOGLE_ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  status,
} from "../../testing/mock-commands";
import { MAIL_SYNC_FAILED_EVENT } from "../mail/mail-store";
import type { AuthStatus, SignInRequest } from "./account-api";
import { AccountHome } from "./account-home";
import { AccountList } from "./account-list";
import { SessionNotice } from "./session-notice";
import { SessionStore } from "./session-store";

const GOOGLE = "Mit Google anmelden";
const MICROSOFT = "Mit Microsoft anmelden";
const KEYRING = "Schlüsselbund nicht verfügbar: kein Secret Service";
const BLOCKED = {
  kind: "denied",
  message: "Deine Organisation erlaubt Daylane keinen Zugriff auf ihre Google-Konten",
} as const;

describe("Anmeldung bei Google", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("mail_folders", FOLDERS)
      .returns("sign_in", GOOGLE_ACCOUNT)
      .returns("cancel_sign_in", null);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  const signIns = () => commands.calls.filter((c) => c.cmd === "sign_in").map((c) => c.args);
  const button = (name: string) => screen.queryByRole<HTMLButtonElement>("button", { name });
  const page = () => document.body.textContent!;

  describe("auf der Anmeldeseite", () => {
    async function open(overrides: Partial<AuthStatus>) {
      commands.returns("auth_status", status(overrides));
      const { container, fixture } = await render(AccountHome);
      await fixture.whenStable();
      return {
        container,
        click: async (name: string) => {
          button(name)!.click();
          await fixture.whenStable();
        },
      };
    }

    it("ist ohne Einrichtung nirgends zu sehen", async () => {
      await open({});
      expect(button(MICROSOFT)).toBeTruthy();
      expect(page()).not.toContain("Google");
    });

    it("steht neben der bei Microsoft und nennt dem Kern den Anbieter", async () => {
      const { click } = await open({ googleConfigured: true });
      expect(button(MICROSOFT)).toBeTruthy();
      await click(GOOGLE);
      expect(signIns()).toEqual([{ accountId: null, registration: null, provider: "google" }]);
    });

    it("geht auch, wenn Microsoft nicht eingerichtet ist", async () => {
      const { click } = await open({
        configured: false,
        problem: "Keine Client-ID eingerichtet",
        googleConfigured: true,
      });
      expect(button(MICROSOFT)).toBeNull();
      expect(page()).not.toContain("App-Registrierung anmelden");
      expect(screen.getByRole("heading", { name: "Client-ID fehlt" })).toBeTruthy();
      expect(page()).toContain("Dein Google-Passwort sieht Daylane nie.");

      commands.waits("sign_in");
      await click(GOOGLE);
      expect(screen.queryByRole("heading", { name: "Client-ID fehlt" })).toBeNull();
      expect(screen.getByText("Warte auf Google …")).toBeTruthy();
    });

    it("nennt beim Warten nur Google und lässt abbrechen, ohne einen Fehler zu zeigen", async () => {
      const { click } = await open({ googleConfigured: true });
      const waiting = commands.waits("sign_in");
      await click(GOOGLE);
      expect(page()).toContain("Brich die Anmeldung dann hier ab.");
      expect(page()).not.toContain("Microsoft …");
      expect(page()).not.toContain("Bei Microsoft anmelden");

      await click("Abbrechen");
      expect(commands.count("cancel_sign_in")).toBe(1);
      waiting.resolve(Promise.reject({ kind: "cancelled", message: "Anmeldung abgebrochen" }));
      await vi.waitFor(() => expect(button(GOOGLE)).toBeTruthy());
      expect(screen.queryByRole("alert")).toBeNull();
    });

    it("sagt, warum sie nicht geht, und sperrt nur ihren Knopf", async () => {
      await open({ googleConfigured: true, googleProblem: KEYRING });
      expect(button(GOOGLE)!.disabled).toBe(true);
      expect(button(MICROSOFT)!.disabled).toBe(false);
      expect(page()).toContain(`Die Anmeldung bei Google ist nicht möglich: ${KEYRING}`);
    });

    it("nennt einen Grund, der beide betrifft, nur einmal", async () => {
      await open({ problem: KEYRING, googleConfigured: true, googleProblem: KEYRING });
      expect(button(GOOGLE)!.disabled).toBe(true);
      expect(screen.getAllByText(new RegExp(KEYRING))).toHaveLength(1);
    });

    it("zeigt eine falsche Client-ID auch ohne Knopf", async () => {
      const googleProblem = "Keine Client-ID von Google: abc";
      const { container } = await open({ googleProblem });
      expect(button(GOOGLE)).toBeNull();
      expect(container.textContent).toContain(googleProblem);
    });

    it("zeigt sie auch, wenn Microsoft ebenfalls nicht eingerichtet ist", async () => {
      const googleProblem = "Keine Client-ID von Google: abc";
      await open({ configured: false, problem: "Keine Client-ID eingerichtet", googleProblem });
      expect(screen.getAllByText(new RegExp(googleProblem))).toHaveLength(1);
    });
  });

  describe("in den Einstellungen", () => {
    async function open(overrides: Partial<AuthStatus>) {
      commands.returns("auth_status", status(overrides));
      const { fixture } = await render(AccountList);
      await fixture.whenStable();
      return fixture;
    }

    it("steht nur mit Einrichtung bei den weiteren Konten", async () => {
      await open({ accounts: [ACCOUNT] });
      expect(button("Microsoft-Konto")).toBeTruthy();
      expect(button(GOOGLE)).toBeNull();
    });

    it("bringt ein weiteres Konto", async () => {
      const fixture = await open({ accounts: [ACCOUNT], googleConfigured: true });
      button(GOOGLE)!.click();
      await fixture.whenStable();
      expect(signIns()).toEqual([{ accountId: null, registration: null, provider: "google" }]);
    });

    it("sagt, warum sie nicht geht", async () => {
      await open({ accounts: [ACCOUNT], googleConfigured: true, googleProblem: KEYRING });
      expect(button(GOOGLE)!.disabled).toBe(true);
      expect(page()).toContain(`Die Anmeldung bei Google ist nicht möglich: ${KEYRING}`);
    });

    it("erneuert ein abgelaufenes Konto bei Google, ohne nach einem Passwort zu fragen", async () => {
      const fixture = await open({ accounts: [ACCOUNT, GOOGLE_ACCOUNT], googleConfigured: true });
      const expired = { kind: "reauthRequired", message: "abgelaufen" };
      await commands.emit(MAIL_SYNC_FAILED_EVENT, expired, GOOGLE_ACCOUNT.id);
      await fixture.whenStable();
      const row = screen.getByText(GOOGLE_ACCOUNT.email).closest("li")!;
      expect(within(row).getByText("Anmeldung abgelaufen")).toBeTruthy();

      within(row).getByRole("button", { name: "Erneut anmelden" }).click();
      await fixture.whenStable();
      expect(signIns()).toMatchObject([{ accountId: GOOGLE_ACCOUNT.id, provider: "google" }]);
      expect(TestBed.inject(SessionStore).mailSignIn()).toBeNull();
      expect(within(row).queryByText("Anmeldung abgelaufen")).toBeNull();
    });

    it("bietet an einem Google-Konto weder geteilte Postfächer noch einen lokalen Kalender", async () => {
      await open({ accounts: [GOOGLE_ACCOUNT], googleConfigured: true });
      expect(page()).not.toContain("Geteiltes Postfach hinzufügen");
      expect(screen.queryByRole("switch")).toBeNull();
    });
  });

  describe("in der Leiste über der App", () => {
    async function signIn(error: object, request: SignInRequest) {
      commands
        .returns(
          "auth_status",
          status({ accounts: [ACCOUNT, GOOGLE_ACCOUNT], googleConfigured: true }),
        )
        .fails("sign_in", error as never);
      const { fixture } = await render(SessionNotice);
      await fixture.whenStable();
      await TestBed.inject(SessionStore).signIn(request);
      await fixture.whenStable();
      return fixture;
    }

    it("zeigt nach einer Absage bei Google nicht Microsofts Hilfe für die IT", async () => {
      await signIn(BLOCKED, { provider: "google" });
      expect(screen.getByRole("alert").textContent).toContain(BLOCKED.message);
      expect(page()).not.toContain("Microsoft");
      expect(page()).not.toContain("Administrator");
    });

    it("zeigt sie auch beim Erneuern eines Google-Kontos nicht", async () => {
      const fixture = await signIn(BLOCKED, {});
      expect(page()).toContain("Verlangt Microsoft die Genehmigung eines Administrators?");

      await TestBed.inject(SessionStore).renew(GOOGLE_ACCOUNT.id);
      await fixture.whenStable();
      expect(screen.getByRole("alert").textContent).toContain(BLOCKED.message);
      expect(page()).not.toContain("Microsoft");
    });

    it("fügt ein anderes Konto als das erwartete wieder bei Google hinzu", async () => {
      const fixture = await signIn(
        { kind: "otherAccount", message: "Im Browser war b@mail.example angemeldet" },
        { accountId: GOOGLE_ACCOUNT.id, provider: "google" },
      );
      button("Als weiteres Konto hinzufügen")!.click();
      await fixture.whenStable();
      expect(signIns().at(-1)).toEqual({ accountId: null, registration: null, provider: "google" });
    });

    it("nennt beim Warten Google", async () => {
      const fixture = await signIn({ kind: "cancelled", message: "" }, { provider: "google" });
      commands.waits("sign_in");
      void TestBed.inject(SessionStore).signIn({ provider: "google" });
      await fixture.whenStable();
      expect(screen.getByRole("status").textContent).toContain("Warte auf Google …");

      void TestBed.inject(SessionStore).signIn({ accountId: OTHER_ACCOUNT.id });
      await fixture.whenStable();
      expect(screen.getByRole("status").textContent).toContain("Warte auf Microsoft …");
    });
  });
});

describe("Anmeldung bei Google auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
    commands.waits("sign_in");
  });

  afterEach(() => commands.clear());

  it.each([
    ["neben Microsoft", {}],
    ["allein", { configured: false, problem: "No client ID set up" }],
  ])("zeigt Knopf und Warten %s", async (_, overrides) => {
    commands.returns("auth_status", status({ googleConfigured: true, ...overrides }));
    const { container, fixture } = await render(AccountHome);
    const google = await screen.findByRole("button", { name: "Sign in with Google" });
    expect(germanIn(container.querySelector("app-welcome main > .card")!)).toEqual([]);

    google.click();
    await fixture.whenStable();
    expect(screen.getByText("Waiting for Google…")).toBeTruthy();
    expect(container.textContent).toContain("Cancel here in that case.");
    expect(germanIn(container.querySelector("app-welcome main > .card")!)).toEqual([]);
  });

  it("sagt, warum sie nicht geht", async () => {
    const googleProblem = "Keyring unavailable: no Secret Service";
    commands.returns("auth_status", status({ googleConfigured: true, googleProblem }));
    await render(AccountHome);
    expect(
      await screen.findByText(`Signing in with Google isn’t possible: ${googleProblem}`),
    ).toBeTruthy();
  });
});

import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  LOCAL_CALENDAR_ACCOUNT,
  MAIL_ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  status,
} from "../../testing/mock-commands";
import { MAIL_SYNC_FAILED_EVENT } from "../mail/mail-store";
import { AccountList } from "./account-list";
import { SessionStore } from "./session-store";

const CLIENT_ID = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

describe("AccountList", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("sign_in", OTHER_ACCOUNT)
      .returns("sign_out", null);
  });

  afterEach(() => commands.clear());

  async function renderList() {
    const { fixture } = await render(AccountList);
    await fixture.whenStable();
    return fixture;
  }

  const row = (email: string) => screen.getByText(email).closest("li")!;
  const signIns = () => commands.calls.filter((c) => c.cmd === "sign_in").map((c) => c.args);

  function type(label: string, value: string): void {
    const input = screen.getByLabelText<HTMLInputElement>(label);
    input.value = value;
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new Event("blur"));
  }

  it("meldet nur das gewählte Konto ab, und erst nach Rückfrage", async () => {
    const fixture = await renderList();

    within(row(OTHER_ACCOUNT.email)).getByRole("button", { name: "Abmelden" }).click();
    await fixture.whenStable();
    expect(commands.count("sign_out")).toBe(0);
    const question = screen.getByRole("group", { name: "Abmelden bestätigen" });
    expect(question.textContent).toContain(`Abmelden entfernt ${OTHER_ACCOUNT.email}`);
    expect(question.textContent).toContain("Die anderen Konten");

    within(question).getByRole("button", { name: "Abmelden" }).click();
    await fixture.whenStable();
    expect(commands.calls.filter((c) => c.cmd === "sign_out").map((c) => c.accountId)).toEqual([
      OTHER_ACCOUNT.id,
    ]);
  });

  it("meldet ein weiteres Konto an", async () => {
    const fixture = await renderList();
    screen.getByRole("button", { name: "Microsoft-Konto" }).click();
    await fixture.whenStable();
    expect(signIns()).toEqual([{ accountId: null, registration: null, provider: null }]);

    screen.getByRole("button", { name: "Anderes Mailkonto" }).click();
    expect(TestBed.inject(SessionStore).mailSignIn()).toEqual({ account: null });
    expect(commands.count("sign_in")).toBe(1);
  });

  it("fragt bei einem abgelaufenen IMAP-Konto nach dem Passwort und nennt beim Abmelden nur Mails", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT, MAIL_ACCOUNT] }));
    const fixture = await renderList();
    const expired = { kind: "reauthRequired", message: "abgelaufen" };
    await commands.emit(MAIL_SYNC_FAILED_EVENT, expired, MAIL_ACCOUNT.id);
    await fixture.whenStable();
    const own = within(row(MAIL_ACCOUNT.email));
    own.getByRole("button", { name: "Erneut anmelden" }).click();
    expect(TestBed.inject(SessionStore).mailSignIn()).toEqual({ account: MAIL_ACCOUNT });
    expect(signIns()).toEqual([]);

    own.getByRole("button", { name: "Abmelden" }).click();
    await fixture.whenStable();
    const question = screen.getByRole("group", { name: "Abmelden bestätigen" });
    expect(question.textContent).toContain("gespeicherten Mails, auch");
  });

  it("schaltet den lokalen Kalender nur an einem IMAP-Konto und warnt vor dem Verlust der Termine", async () => {
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT, MAIL_ACCOUNT] }))
      .returns("set_local_calendar", null);
    const fixture = await renderList();
    const own = within(row(MAIL_ACCOUNT.email));
    const toggle = own.getByRole<HTMLInputElement>("switch", { name: "Lokaler Kalender" });
    expect(toggle.checked).toBe(false);
    expect(within(row(ACCOUNT.email)).queryByRole("switch")).toBeNull();

    own.getByRole("button", { name: "Abmelden" }).click();
    await fixture.whenStable();
    const question = () => screen.getByRole("group", { name: "Abmelden bestätigen" }).textContent;
    expect(question()).not.toContain("lokalen Kalender");

    commands.returns("auth_status", status({ accounts: [ACCOUNT, LOCAL_CALENDAR_ACCOUNT] }));
    toggle.click();
    await fixture.whenStable();
    const call = commands.calls.find((c) => c.cmd === "set_local_calendar");
    expect(call).toMatchObject({ accountId: MAIL_ACCOUNT.id, args: { on: true } });
    expect(toggle.checked).toBe(true);
    expect(question()).toContain("Sie gehen dabei endgültig verloren.");
  });

  it("meldet ein abgelaufenes Konto erneut an", async () => {
    const fixture = await renderList();
    expect(screen.queryByRole("button", { name: "Erneut anmelden" })).toBeNull();

    const expired = { kind: "reauthRequired", message: "abgelaufen" };
    await commands.emit(MAIL_SYNC_FAILED_EVENT, expired, OTHER_ACCOUNT.id);
    await fixture.whenStable();
    within(row(OTHER_ACCOUNT.email)).getByRole("button", { name: "Erneut anmelden" }).click();
    await fixture.whenStable();

    expect(signIns()).toMatchObject([{ accountId: OTHER_ACCOUNT.id }]);
    expect(screen.queryByText("Anmeldung abgelaufen")).toBeNull();
  });

  describe("mit eigener App-Registrierung", () => {
    const submit = () => screen.getByRole("button", { name: "Anmelden", hidden: true }).click();

    it("meldet mit Client-ID und Tenant an", async () => {
      const fixture = await renderList();
      type("Client-ID", ` ${CLIENT_ID} `);
      type("Tenant", "firma.example");
      submit();
      await fixture.whenStable();
      expect(signIns()).toMatchObject([
        { accountId: null, registration: { clientId: CLIENT_ID, tenant: "firma.example" } },
      ]);
    });

    it("sagt, was an den Angaben fehlt", async () => {
      const fixture = await renderList();
      type("Client-ID", "daylane");
      submit();
      await fixture.whenStable();
      expect(signIns()).toEqual([]);
      expect(screen.getByText(/Eine Client-ID sieht aus wie/).hidden).toBe(false);
      expect(screen.getByText("Bitte Tenant-ID oder Domain eintragen.").hidden).toBe(false);
    });

    it("fragt nicht nach dem Tenant, wenn die Installation ihn festlegt", async () => {
      commands.returns("auth_status", status({ accounts: [ACCOUNT], fixedTenant: "firma.example" }));
      const fixture = await renderList();
      expect(screen.queryByLabelText("Tenant")).toBeNull();
      type("Client-ID", CLIENT_ID);
      submit();
      await fixture.whenStable();
      expect(signIns()).toMatchObject([{ registration: { clientId: CLIENT_ID, tenant: null } }]);
    });

    it("bietet das nicht an, wenn die Installation es nicht erlaubt", async () => {
      commands.returns(
        "auth_status",
        status({ accounts: [ACCOUNT], ownRegistrationAllowed: false }),
      );
      await renderList();
      expect(screen.queryByText("Mit eigener App-Registrierung anmelden")).toBeNull();
    });
  });
});

import { Component, inject } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MAIL_ACCOUNT,
  MockCommands,
  signedIn,
  status,
} from "../../testing/mock-commands";
import type { MailServerLookup, OutgoingServer } from "./account-api";
import { MailSignInDialog } from "./mail-sign-in";
import { SessionStore } from "./session-store";

const ADDRESS = "nur-mail@example.net";
const SERVER = { host: "imap.example.net", port: 993, user: ADDRESS };
const OUTGOING: OutgoingServer = {
  host: "smtp.example.net",
  port: 465,
  encryption: "tls",
  user: ADDRESS,
};
const KNOWN: MailServerLookup = { server: SERVER, outgoing: OUTGOING, hint: null, microsoft: false };

/** Zeigt das Fenster wie `AccountHome`. */
@Component({
  imports: [MailSignInDialog],
  template: `
    @if (session.mailSignIn(); as request) {
      <app-mail-sign-in [request]="request" />
    }
  `,
})
class Host {
  protected readonly session = inject(SessionStore);
}

describe("MailSignInDialog", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("mail_folders", FOLDERS)
      .returns("find_mail_server", KNOWN)
      .returns("add_mail_account", MAIL_ACCOUNT)
      .returns("renew_mail_password", null);
  });

  afterEach(() => commands.clear());

  async function open(accountId?: string) {
    const { fixture } = await render(Host);
    await signedIn();
    const session = TestBed.inject(SessionStore);
    if (accountId) {
      await session.renew(accountId);
    } else {
      session.openMailSignIn();
    }
    await fixture.whenStable();
    return { fixture, session };
  }

  type Opened = Awaited<ReturnType<typeof open>>;

  async function press({ fixture }: Opened, name: string): Promise<void> {
    screen.getByRole("button", { name }).click();
    await fixture.whenStable();
  }

  function type(label: string, value: string): void {
    const input = screen.getByLabelText<HTMLInputElement>(label);
    input.value = value;
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new Event("change"));
    input.dispatchEvent(new Event("blur"));
  }

  async function search(opened: Opened, address = ADDRESS): Promise<void> {
    type("Mailadresse", address);
    await press(opened, "Weiter");
  }

  const sent = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd).map((c) => c.args);

  it("findet den Server und meldet mit dem Passwort an", async () => {
    const opened = await open();
    await search(opened, ` ${ADDRESS} `);
    expect(sent("find_mail_server")).toEqual([{ address: ADDRESS }]);
    expect(screen.getByText("Server: imap.example.net, smtp.example.net")).toBeTruthy();
    expect(screen.queryByLabelText("IMAP-Server")).toBeNull();
    expect(document.activeElement).toBe(screen.getByLabelText("Dein Name"));

    commands.returns("auth_status", status({ accounts: [ACCOUNT, MAIL_ACCOUNT] }));
    type("Dein Name", " Anna Berger ");
    type("Passwort", " geheim ");
    await press(opened, "Anmelden");

    expect(sent("add_mail_account")).toEqual([
      // Leerzeichen können zum Passwort gehören.
      {
        address: ADDRESS,
        name: "Anna Berger",
        password: " geheim ",
        server: SERVER,
        outgoing: { ...OUTGOING, user: "" },
      },
    ]);
    expect(opened.session.mailSignIn()).toBeNull();
    expect(opened.session.account()?.id).toBe(MAIL_ACCOUNT.id);
  });

  it("sagt, was an der Adresse fehlt, statt zu suchen", async () => {
    const opened = await open();
    await search(opened, "nur-mail");
    expect(screen.getByText("Das ist keine vollständige Mailadresse.").hidden).toBe(false);
    expect(commands.count("find_mail_server")).toBe(0);
  });

  it("fragt nach den Servern, wenn sich keiner findet", async () => {
    commands.returns("find_mail_server", {
      server: null,
      outgoing: null,
      hint: null,
      microsoft: false,
    });
    const opened = await open();
    await search(opened);
    expect(screen.getByLabelText<HTMLInputElement>("Benutzername").value).toBe(ADDRESS);
    expect(screen.getByLabelText<HTMLInputElement>("Port").value).toBe("993");

    type("Passwort", "geheim");
    type("Port", "99300");
    type("Port zum Senden", "smtp");
    await press(opened, "Anmelden");
    expect(screen.getByText("Bitte den Server eintragen.").hidden).toBe(false);
    expect(screen.getByText(/Der Port ist eine Zahl.*993/).hidden).toBe(false);
    expect(screen.getByText("Bitte den Server zum Senden eintragen.").hidden).toBe(false);
    expect(screen.getByText(/zum Senden meist 465 oder 587/).hidden).toBe(false);
    expect(commands.count("add_mail_account")).toBe(0);

    type("IMAP-Server", " mail.example.net ");
    type("Port", "1993");
    type("Benutzername", "anna");
    type("SMTP-Server", " mail.example.net ");
    type("Port zum Senden", "465");
    type("Verschlüsselung", "startTls");
    type("Benutzername zum Senden", ` ${ADDRESS} `);
    await press(opened, "Anmelden");
    expect(sent("add_mail_account")).toMatchObject([
      {
        server: { host: "mail.example.net", port: 1993, user: "anna" },
        // Der übliche Port wechselt mit der Verschlüsselung.
        outgoing: { host: "mail.example.net", port: 587, encryption: "startTls", user: ADDRESS },
      },
    ]);
  });

  it("fragt nur nach dem Server zum Senden, wenn allein der fehlt", async () => {
    commands.returns("find_mail_server", { ...KNOWN, outgoing: null });
    const opened = await open();
    await search(opened);
    expect(screen.getByText(/Den Server zum Senden hat Daylane nicht gefunden/)).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>("IMAP-Server").value).toBe(SERVER.host);
    expect(document.activeElement).toBe(screen.getByLabelText("SMTP-Server"));

    type("SMTP-Server", "smtp.example.net");
    type("Port zum Senden", "2465");
    type("Verschlüsselung", "startTls");
    type("Passwort", "geheim");
    await press(opened, "Anmelden");
    // Einen eigenen Port lässt die Verschlüsselung in Ruhe.
    expect(sent("add_mail_account")).toMatchObject([
      { server: SERVER, outgoing: { port: 2465, encryption: "startTls", user: "" } },
    ]);
  });

  it("übernimmt einen abweichenden Benutzernamen zum Senden", async () => {
    const server = { ...SERVER, user: "nur-mail" };
    commands.returns("find_mail_server", { ...KNOWN, server });
    const opened = await open();
    await search(opened);
    type("Passwort", "geheim");
    await press(opened, "Anmelden");
    expect(sent("add_mail_account")).toMatchObject([{ server, outgoing: OUTGOING }]);
  });

  it("schickt Adressen bei Microsoft in den Browser", async () => {
    commands
      .returns("find_mail_server", {
        server: null,
        outgoing: null,
        hint: null,
        microsoft: true,
      })
      .returns("sign_in", ACCOUNT);
    const opened = await open();
    await search(opened, "anna@outlook.com");
    expect(screen.queryByLabelText("Passwort")).toBeNull();

    await press(opened, "Mit Microsoft anmelden");
    expect(commands.count("sign_in")).toBe(1);
    expect(opened.session.mailSignIn()).toBeNull();
  });

  it("zeigt, was beim Anbieter vorher zu tun ist", async () => {
    const url = "https://hilfe.example/app-passwort";
    commands
      .returns("find_mail_server", {
        ...KNOWN,
        hint: { kind: "appPassword", provider: "Beispielpost", url },
      })
      .returns("open_link", null);
    const opened = await open();
    await search(opened);
    expect(screen.getByText(/Beispielpost verlangt hier ein App-Passwort/)).toBeTruthy();
    await press(opened, "Anleitung im Browser öffnen");
    expect(sent("open_link")).toEqual([{ url }]);
  });

  it("bleibt nach einem falschen Passwort offen und lässt es noch einmal eintragen", async () => {
    commands.fails("add_mail_account", { kind: "denied", message: "Abgelehnt: falsch" });
    const opened = await open();
    await search(opened);
    type("Passwort", "falsch");
    await press(opened, "Anmelden");

    expect(screen.getByRole("alert").textContent).toContain("Abgelehnt: falsch");
    expect(document.activeElement).toBe(screen.getByLabelText("Passwort"));
    expect(screen.queryByLabelText("IMAP-Server")).toBeNull();
    // Die Leiste über der App bleibt dafür still.
    expect(opened.session.error()).toBeNull();
    expect(opened.session.busy()).toBe("idle");
  });

  it("öffnet die Angaben zum Server, wenn er nicht antwortet", async () => {
    commands.fails("add_mail_account", { kind: "other", message: "nicht erreichbar" });
    const opened = await open();
    await search(opened);
    type("Passwort", "geheim");
    await press(opened, "Anmelden");
    expect(screen.getByLabelText<HTMLInputElement>("IMAP-Server").value).toBe(SERVER.host);
    expect(document.activeElement).toBe(screen.getByLabelText("IMAP-Server"));
  });

  it("vergisst das Passwort, wenn doch eine andere Adresse gemeint ist", async () => {
    const opened = await open();
    await search(opened);
    type("Passwort", "geheim");
    await press(opened, "Andere Adresse");
    await search(opened, "anna@example.net");
    expect(screen.getByLabelText<HTMLInputElement>("Passwort").value).toBe("");
  });

  it("lässt sich nicht schließen, während der Server das Passwort prüft", async () => {
    const answer = commands.waits("add_mail_account");
    const opened = await open();
    await search(opened);
    type("Passwort", "geheim");
    screen.getByRole("button", { name: "Anmelden" }).click();
    await vi.waitFor(() => expect(commands.count("add_mail_account")).toBe(1));
    screen.getByRole("dialog").dispatchEvent(new Event("cancel", { cancelable: true }));
    expect(opened.session.mailSignIn()).not.toBeNull();

    answer.resolve(MAIL_ACCOUNT);
    await vi.waitFor(() => expect(opened.session.mailSignIn()).toBeNull());
  });

  it("fragt bei einem abgelaufenen Konto nur nach dem neuen Passwort", async () => {
    commands.returns("auth_status", status({ accounts: [MAIL_ACCOUNT] }));
    const opened = await open(MAIL_ACCOUNT.id);
    expect(screen.getByRole("heading").textContent).toBe("Passwort erneuern");
    expect(screen.queryByRole("button", { name: "Server ändern" })).toBeNull();
    expect(screen.queryByLabelText("Dein Name")).toBeNull();

    type("Passwort", "neu");
    await press(opened, "Anmelden");
    expect(commands.calls.filter((c) => c.cmd === "renew_mail_password")).toMatchObject([
      { accountId: MAIL_ACCOUNT.id, args: { password: "neu" } },
    ]);
    // Danach gilt „abgelaufen“ nicht mehr.
    expect(opened.session.signIns(MAIL_ACCOUNT.id)).toBe(1);
    expect(opened.session.mailSignIn()).toBeNull();
    expect(commands.count("sign_in")).toBe(0);
  });
});

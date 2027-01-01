import { mockIPC } from "@tauri-apps/api/mocks";

import type {
  Account,
  AccountProvider,
  AuthStatus,
  MailServer,
  MailServerLookup,
  OutgoingServer,
  MailboxOptions,
  OwnRegistration,
  SharedMailbox,
  SignInRequest,
} from "../features/account/account-api";
import type { SavedFile } from "../features/mail/mail-api";
import { MAIL_SYNC_FAILED_EVENT } from "../features/mail/mail-store";
import type { Settings } from "../features/settings/settings-api";
import type { CommandError } from "../shared/command-error";
import { namedAccount, needsAccount } from "./account-commands";
import { DemoAccountBackend } from "./demo-account-backend";
import { DemoGmailBackend } from "./demo-gmail-backend";
import {
  type DemoAccount,
  clubAccount,
  furtherMailAccount,
  googleAccount,
  mailAccount,
  privateAccount,
  sharedMailbox,
  workAccount,
} from "./demo-accounts";
import { emitForAccount } from "./demo-events";
import { PRIVATE_ACCOUNT } from "./demo-private-data";
import { DemoSettings } from "./demo-settings";
import { say } from "./demo-text";

/** So lange „wartet“ die Demo auf die Anmeldung im Browser. */
const SIGN_IN_DELAY_MS = 1500;
/** Nach so kurzer Zeit gilt mit `?demo=abgelaufen` die Anmeldung des zweiten Kontos nicht mehr. */
const EXPIRY_DELAY_MS = 1500;
const EXPIRED: CommandError = {
  kind: "reauthRequired",
  message: say({
    de: "Anmeldung abgelaufen, bitte neu anmelden",
    en: "Sign-in expired, please sign in again",
  }),
};
const NO_ACCESS: CommandError = {
  kind: "noAccess",
  message: say({
    de: "Dein Konto hat keinen Zugriff auf dieses Postfach. Freigeben kann es deine IT; nötig ist Vollzugriff.",
    en: "Your account has no access to this mailbox. Your IT department can grant it; full access is required.",
  }),
};

/** Die Demo mit einem Konto über IMAP; mit `imap-passwort` braucht es gleich ein neues Passwort. */
const IMAP_VARIANTS = ["imap", "imap-passwort"];
/**
 * Die Demo mit eingerichteter Anmeldung bei Google: neben Microsoft, als einzige oder
 * mit einer Organisation, die Daylane sperrt.
 */
const GOOGLE_VARIANTS = ["google", "nur-google", "google-gesperrt"];
/** So lange „antwortet“ der Mailserver der Demo nicht. */
const MAIL_SERVER_DELAY_MS = 700;

interface SignedIn {
  account: Account;
  data: DemoAccount;
  provider: AccountProvider;
  ownRegistration: OwnRegistration | null;
  mailServer: MailServer | null;
  mailbox: SharedMailbox | null;
  /** Der lokale Kalender ist eingeschaltet; nur bei IMAP. */
  localCalendar: boolean;
  backend: DemoAccountBackend;
}

/**
 * Nachgebauter Rust-Kern für den Demo-Modus: hält die Anmeldungen und die
 * Einstellungen und reicht alles andere an das genannte Konto weiter.
 */
export class DemoBackend {
  private readonly accounts: SignedIn[] = [];
  /** Wer sich als Nächstes anmeldet. */
  private readonly waiting: DemoAccount[];
  private readonly settings: DemoSettings;
  private cancelSignIn: (() => void) | null = null;
  /** Konto, das sich erst nach einer neuen Anmeldung wieder abgleichen lässt. */
  private expiredId: string | null = null;
  /** Geteiltes Postfach, auf das der Zugriff fehlt. */
  private closedId: string | null = null;
  /** Konten, die geteilten Postfächern zugestimmt haben. */
  private readonly sharing = new Set<string>();

  private constructor(private readonly variant: string | null) {
    this.settings = new DemoSettings(this.configured);
    this.waiting = [workAccount(variant === "voller-tag"), privateAccount(), clubAccount()];
    if (this.withMailAccounts) {
      this.waiting.length = 1;
      this.keepMailAccount(mailAccount(), "imap.privat.example");
      if (variant === "imap-passwort") {
        setTimeout(() => this.expire(PRIVATE_ACCOUNT.id), EXPIRY_DELAY_MS);
      }
      return;
    }
    const signedOut = [
      "abgemeldet",
      "ohne-client-id",
      "alte-datenbank",
      "freigabe",
      ...GOOGLE_VARIANTS,
    ];
    if (!signedOut.includes(variant ?? "")) {
      this.admit(null);
      if (variant !== "ein-konto") {
        this.share(this.accounts[0]);
        this.admit(null);
      }
    }
    if (variant === "entzogen") {
      setTimeout(() => this.close(this.accounts[1].account.id), EXPIRY_DELAY_MS);
    }
    if (variant === "abgelaufen") {
      setTimeout(() => this.expire(this.accounts[2].account.id), EXPIRY_DELAY_MS);
    }
  }

  static install(variant: string | null): DemoBackend {
    const backend = new DemoBackend(variant);
    mockIPC((cmd, args) => backend.handle(cmd, (args ?? {}) as Record<string, unknown>), {
      shouldMockEvents: true,
    });
    return backend;
  }

  private get configured(): boolean {
    return this.variant !== "ohne-client-id" && this.variant !== "nur-google";
  }

  private get googleConfigured(): boolean {
    return GOOGLE_VARIANTS.includes(this.variant ?? "");
  }

  private get withMailAccounts(): boolean {
    return IMAP_VARIANTS.includes(this.variant ?? "");
  }

  private handle(cmd: string, args: Record<string, unknown>): unknown {
    if (needsAccount(cmd)) {
      const signedIn = this.find(namedAccount(args));
      if (!signedIn) {
        return reject({ kind: "signedOut", message: say({ de: "Nicht angemeldet", en: "Not signed in" }) });
      }
      switch (cmd) {
        case "sign_out":
          this.signOut(signedIn.account.id);
          return null;
        case "allow_shared_mailboxes":
          return this.allowSharing(signedIn);
        case "renew_mail_password":
          return this.renewMailPassword(signedIn, args["password"] as string);
        case "add_shared_mailbox":
          return this.addMailbox(signedIn, args["address"] as string);
        case "set_mailbox_options":
          Object.assign(signedIn.mailbox!, args["options"] as MailboxOptions);
          return null;
        case "set_local_calendar":
          signedIn.localCalendar = args["on"] as boolean;
          return null;
        case "change_draft_sender":
          return this.changeSender(signedIn, args["id"] as string, args["senderId"] as string);
        default:
          if (cmd.startsWith("sync_")) {
            if (signedIn.account.id === this.expiredId) {
              return reject(EXPIRED);
            }
            if (signedIn.account.id === this.closedId) {
              return reject(NO_ACCESS);
            }
          }
          return signedIn.backend.handle(cmd, args);
      }
    }
    switch (cmd) {
      case "auth_status":
        return this.authStatus();
      case "sign_in":
        return this.signIn(args as SignInRequest);
      case "find_mail_server":
        return this.findMailServer(args["address"] as string);
      case "add_mail_account":
        return this.addMailAccount(
          args["address"] as string,
          args["name"] as string,
          args["password"] as string,
          args["server"] as MailServer,
          args["outgoing"] as OutgoingServer,
        );
      case "joint_messages":
        return newestFirst(
          this.joint().flatMap(({ backend }) => backend.inboxMessages()),
          (m) => m.receivedAt,
        ).slice(0, args["limit"] as number);
      case "joint_conversations":
        return newestFirst(
          this.joint().flatMap(({ backend }) => backend.inboxConversations()),
          (c) => c.latest.receivedAt,
        ).slice(0, args["limit"] as number);
      case "cancel_sign_in":
        this.cancelSignIn?.();
        this.accounts.forEach(({ backend }) => backend.cancelAllow());
        return null;
      case "settings":
        return this.settings.state();
      case "update_settings":
        if (!(args["settings"] as Settings).mail.suggestRules) {
          this.accounts.forEach(({ backend }) => backend.forgetHabits());
        }
        return this.settings.update(args["settings"] as Settings);
      case "open_link":
        window.open(args["url"] as string, "_blank", "noopener");
        return null;
      case "print_mail":
        return printInBrowser(args["html"] as string);
      case "save_mail_pdf":
        return savePage(args["html"] as string, args["name"] as string);
      case "open_saved_file":
        console.info("Daylane-Demo: Öffnen", args["path"]);
        return null;
      case "quit":
        // Im Browser gibt es nichts zu beenden.
        return null;
      default:
        throw new Error(`Demo kennt das Kommando ${cmd} nicht`);
    }
  }

  /** Was unter „Alle Konten“ steht. */
  private joint(): SignedIn[] {
    return this.accounts.filter(({ mailbox }) => !mailbox || mailbox.joint);
  }

  private expire(accountId: string): void {
    this.expiredId = accountId;
    emitForAccount(accountId, MAIL_SYNC_FAILED_EVENT, EXPIRED);
  }

  private close(mailboxId: string): void {
    this.closedId = mailboxId;
    emitForAccount(mailboxId, MAIL_SYNC_FAILED_EVENT, NO_ACCESS);
  }

  /** Mit dem Konto gehen seine geteilten Postfächer. */
  private signOut(accountId: string): void {
    for (let i = this.accounts.length - 1; i >= 0; i--) {
      const { account, mailbox } = this.accounts[i];
      if (account.id === accountId || mailbox?.ownerId === accountId) {
        this.accounts.splice(i, 1);
      }
    }
  }

  private async allowSharing(owner: SignedIn): Promise<null> {
    if (await this.browserCancelled()) {
      return reject({ kind: "cancelled", message: say({
        de: "Anmeldung abgebrochen",
        en: "Sign-in cancelled",
      }) });
    }
    this.sharing.add(owner.account.id);
    return null;
  }

  /** Ein Postfach mit „gesperrt“ in der Adresse darf das Konto nicht öffnen. */
  private addMailbox(owner: SignedIn, address: string): string | Promise<never> {
    const known = this.accounts.find(
      ({ account, mailbox }) => mailbox?.ownerId === owner.account.id && account.email === address,
    );
    if (known) {
      return reject({
        kind: "invalid",
        message: say({
          de: "Dieses Postfach ist über das Konto schon in Daylane.",
          en: "This mailbox is already in Daylane through this account.",
        }),
      });
    }
    if (!this.sharing.has(owner.account.id)) {
      return reject({
        kind: "consentRequired",
        message: say({
          de: "Dafür fehlt noch deine Zustimmung bei Microsoft",
          en: "Microsoft still needs your consent for this",
        }),
      });
    }
    return /gesperrt|locked/.test(address) ? reject(NO_ACCESS) : this.share(owner, address);
  }

  /** Kennt jede Adresse außer einer mit „unbekannt“. */
  private async findMailServer(address: string): Promise<MailServerLookup> {
    await delay(MAIL_SERVER_DELAY_MS);
    const domain = address.slice(address.lastIndexOf("@") + 1).toLowerCase();
    if (/^(outlook|hotmail)\./.test(domain)) {
      return { server: null, outgoing: null, hint: null, microsoft: true };
    }
    if (/unbekannt|unknown/.test(address)) {
      return { server: null, outgoing: null, hint: null, microsoft: false };
    }
    return {
      server: { host: `imap.${domain}`, port: 993, user: address },
      outgoing: { host: `smtp.${domain}`, port: 465, encryption: "tls", user: address },
      hint: domain === "gmail.com"
        ? {
            kind: "appPassword",
            provider: "Gmail",
            url: "https://support.google.com/accounts/answer/185833",
          }
        : null,
      microsoft: false,
    };
  }

  /** Der Mailserver der Demo nimmt jedes Passwort außer „falsch“. */
  private async signInToMailServer(password: string, host: string): Promise<void> {
    await delay(MAIL_SERVER_DELAY_MS);
    if (/^(falsch|wrong)$/.test(password)) {
      await reject({
        kind: "denied",
        message: say({
          de: "Der Mailserver lehnt Adresse oder Passwort ab: Authentication failed.",
          en: "The mail server rejects the address or password: Authentication failed.",
        }),
      });
    }
    if (this.variant === "offline" || /unbekannt|unknown/.test(host)) {
      await reject({
        kind: "other",
        message: say({
          de: "Mailserver nicht erreichbar: zu diesem Namen gibt es keine Adresse",
          en: "Mail server can’t be reached: there is no address for this name",
        }),
      });
    }
  }

  private async addMailAccount(
    address: string,
    name: string,
    password: string,
    server: MailServer,
    outgoing: OutgoingServer,
  ): Promise<Account> {
    await this.signInToMailServer(password, `${server.host} ${outgoing.host}`);
    const email = address.toLowerCase();
    const known = this.accounts.find(({ account, provider }) => provider === "imap" && account.email === email);
    if (known) {
      return known.account;
    }
    const first = !this.accounts.some(({ account }) => account.id.startsWith("demo-imap-"));
    // Sonst ist das private Konto eines bei Microsoft und hätte dieselbe ID.
    const isPrivate = this.withMailAccounts && email === PRIVATE_ACCOUNT.email;
    const data = isPrivate ? mailAccount() : furtherMailAccount(email, name || null, first);
    this.keepMailAccount(data, server.host);
    return data.account;
  }

  private async renewMailPassword(signedIn: SignedIn, password: string): Promise<null> {
    await this.signInToMailServer(password, signedIn.mailServer!.host);
    this.expiredId = null;
    return null;
  }

  private keepMailAccount(data: DemoAccount, host: string): void {
    this.keep(data, "imap", { mailServer: { host, port: 993, user: data.account.email } });
  }

  private share(owner: SignedIn, address?: string): string {
    this.sharing.add(owner.account.id);
    const data = sharedMailbox(owner.data, address);
    const ownerId = owner.account.id;
    this.keep(data, owner.provider, {
      mailbox: { ownerId, notify: false, markRead: false, rules: false, joint: false },
    });
    return data.account.id;
  }

  private find(accountId: string | undefined): SignedIn | undefined {
    return this.accounts.find(({ account }) => account.id === accountId);
  }

  private authStatus(): AuthStatus {
    return {
      accounts: this.accounts.map(({ account, provider, ownRegistration, mailServer, mailbox, localCalendar, backend }) => ({
        ...account,
        provider,
        ownRegistration,
        mailServer,
        mailbox: mailbox && { ...mailbox },
        localCalendar: provider !== "imap" ? null : { on: localCalendar, hasEvents: backend.hasEvents() },
        capabilities: {
          calendar: provider === "imap" ? localCalendar : provider === "microsoft" && !mailbox,
          contacts: provider === "microsoft" && !mailbox,
          categories: provider === "microsoft",
          sharedMailboxes:
            provider === "microsoft" && !mailbox && account.id !== PRIVATE_ACCOUNT.id,
          autoReply: provider === "microsoft" && !mailbox,
          changesMail: true,
          changesFolders: provider !== "google",
          rules: provider !== "google",
          sends: provider !== "google",
          deletesForever: provider !== "google",
          labels: provider === "google",
        },
      })),
      configured: this.configured,
      problem: this.configured ? null : say({
        de: "Keine Client-ID eingetragen (Demo)",
        en: "No client ID set up (demo)",
      }),
      googleConfigured: this.googleConfigured,
      googleProblem: null,
      configPath: "~/.config/io.github.BitShiftDev.daylane/config.json",
      setAside:
        this.variant === "alte-datenbank"
          ? "~/.local/share/io.github.BitShiftDev.daylane/daylane-alt-20261223-091500.sqlite"
          : null,
      ownRegistrationAllowed: this.configured,
      fixedTenant: null,
    };
  }

  /** Meldet nach kurzer „Wartezeit im Browser“ das nächste Konto an oder erneut das genannte. */
  private async signIn({ accountId, registration, provider }: SignInRequest): Promise<Account> {
    if (await this.browserCancelled()) {
      return reject({ kind: "cancelled", message: say({
        de: "Anmeldung abgebrochen",
        en: "Sign-in cancelled",
      }) });
    }
    const known = this.find(accountId);
    if (known) {
      this.expiredId = this.expiredId === accountId ? null : this.expiredId;
      return known.account;
    }
    if (provider === "google") {
      return this.signInToGoogle();
    }
    // Mit eigener App-Registrierung geht es auch ohne Freigabe.
    if (this.variant === "freigabe" && !registration) {
      return reject({
        kind: "adminConsentRequired",
        message: say({
          de: "Microsoft verlangt die Zustimmung eines Administrators (Demo)",
          en: "Microsoft requires the consent of an administrator (demo)",
        }),
      });
    }
    return this.admit(registration ?? null);
  }

  /** Es gibt nur ein Google-Konto; wer sich noch einmal anmeldet, bekommt dasselbe. */
  private signInToGoogle(): Account | Promise<never> {
    if (this.variant === "google-gesperrt") {
      return reject({
        kind: "denied",
        message: say({
          de: "Deine Organisation erlaubt Daylane keinen Zugriff auf ihre Google-Konten",
          en: "Your organisation doesn’t allow Daylane to access its Google accounts",
        }),
      });
    }
    const known = this.accounts.find((signedIn) => signedIn.provider === "google");
    if (known) {
      return known.account;
    }
    const data = googleAccount();
    this.keep(data, "google");
    return data.account;
  }

  /** „Wartet“ auf den Browser; `true`, wenn jemand abbricht. */
  private async browserCancelled(): Promise<boolean> {
    const cancelled = await new Promise<boolean>((resolve) => {
      this.cancelSignIn = () => resolve(true);
      setTimeout(() => resolve(false), SIGN_IN_DELAY_MS);
    });
    this.cancelSignIn = null;
    return cancelled;
  }

  /** Ist niemand mehr übrig, meldet sich das letzte Konto noch einmal an. */
  private admit(ownRegistration: OwnRegistration | null): Account {
    const data = this.waiting.shift();
    if (!data) {
      return this.accounts[this.accounts.length - 1].account;
    }
    this.keep(data, "microsoft", { ownRegistration });
    return data.account;
  }

  private keep(
    data: DemoAccount,
    provider: AccountProvider,
    {
      ownRegistration = null,
      mailServer = null,
      mailbox = null,
    }: Partial<Pick<SignedIn, "ownRegistration" | "mailServer" | "mailbox">> = {},
  ): void {
    const { account } = data;
    const offline = this.variant === "offline";
    const Backend = provider === "google" ? DemoGmailBackend : DemoAccountBackend;
    const backend = new Backend(data, offline, () => this.settings.state().settings.mail);
    this.accounts.push({
      account,
      data,
      provider,
      ownRegistration,
      mailServer,
      mailbox,
      localCalendar: false,
      backend,
    });
  }

  private changeSender(from: SignedIn, id: string, senderId: string): null | Promise<never> {
    const to = this.find(senderId);
    const draft = to && from.backend.giveDraft(id);
    if (!draft) {
      return reject({ kind: "notFound", message: say({
        de: "Den Entwurf gibt es nicht mehr.",
        en: "This draft no longer exists.",
      }) });
    }
    to.backend.takeDraft(draft);
    return null;
  }
}

function newestFirst<T>(items: T[], at: (item: T) => string | null): T[] {
  return items.sort((a, b) => (at(b) ?? "").localeCompare(at(a) ?? ""));
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function reject(error: CommandError): Promise<never> {
  return Promise.reject<never>(error);
}

/** Druckdialog des Browsers für `html`, wie `print.rs` ohne Skripte. */
function printInBrowser(html: string): Promise<boolean> {
  const frame = document.createElement("iframe");
  frame.setAttribute("sandbox", "allow-same-origin allow-modals");
  frame.style.cssText = "position: fixed; right: 100%; width: 210mm; height: 297mm;";
  frame.srcdoc = html;
  return new Promise((resolve) => {
    frame.addEventListener("load", () => {
      frame.contentWindow?.print();
      frame.remove();
      resolve(true);
    });
    document.body.append(frame);
  });
}

/** Ein PDF kann die Demo nicht erzeugen; sie lädt dieselbe Seite als HTML herunter. */
function savePage(html: string, name: string): SavedFile {
  const file = name.replace(/[/\\:*?"<>|]/g, "_");
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([html], { type: "text/html" }));
  link.download = `${file}.html`;
  link.click();
  URL.revokeObjectURL(link.href);
  return { path: `~/Downloads/${file}.pdf`, name: `${file}.pdf`, canOpen: true };
}

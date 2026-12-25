import { mockIPC } from "@tauri-apps/api/mocks";

import type {
  Account,
  AuthStatus,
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
import {
  type DemoAccount,
  clubAccount,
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

interface SignedIn {
  account: Account;
  data: DemoAccount;
  ownRegistration: OwnRegistration | null;
  mailbox: SharedMailbox | null;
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
    const signedOut = ["abgemeldet", "ohne-client-id", "alte-datenbank", "freigabe"];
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
    return this.variant !== "ohne-client-id";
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
        case "add_shared_mailbox":
          return this.addMailbox(signedIn, args["address"] as string);
        case "set_mailbox_options":
          Object.assign(signedIn.mailbox!, args["options"] as MailboxOptions);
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

  private share(owner: SignedIn, address?: string): string {
    this.sharing.add(owner.account.id);
    const data = sharedMailbox(owner.data, address);
    const ownerId = owner.account.id;
    this.keep(data, null, { ownerId, notify: false, markRead: false, rules: false, joint: false });
    return data.account.id;
  }

  private find(accountId: string | undefined): SignedIn | undefined {
    return this.accounts.find(({ account }) => account.id === accountId);
  }

  private authStatus(): AuthStatus {
    return {
      accounts: this.accounts.map(({ account, ownRegistration, mailbox }) => ({
        ...account,
        ownRegistration,
        mailbox: mailbox && { ...mailbox },
        capabilities: {
          calendar: !mailbox,
          contacts: !mailbox,
          categories: true,
          sharedMailboxes: !mailbox && account.id !== PRIVATE_ACCOUNT.id,
          autoReply: !mailbox,
        },
      })),
      configured: this.configured,
      problem: this.configured ? null : say({
        de: "Keine Client-ID eingetragen (Demo)",
        en: "No client ID set up (demo)",
      }),
      configPath: "~/.config/io.github.BitShiftDev.daylane/config.json",
      setAside:
        this.variant === "alte-datenbank"
          ? "~/.local/share/io.github.BitShiftDev.daylane/daylane-alt-20261223-091500.sqlite"
          : null,
      ownRegistrationAllowed: true,
      fixedTenant: null,
    };
  }

  /** Meldet nach kurzer „Wartezeit im Browser“ das nächste Konto an oder erneut das genannte. */
  private async signIn({ accountId, registration }: SignInRequest): Promise<Account> {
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
    this.keep(data, ownRegistration, null);
    return data.account;
  }

  private keep(
    data: DemoAccount,
    ownRegistration: OwnRegistration | null,
    mailbox: SharedMailbox | null,
  ): void {
    const { account } = data;
    const offline = this.variant === "offline";
    const backend = new DemoAccountBackend(data, offline, () => this.settings.state().settings.mail);
    this.accounts.push({ account, data, ownRegistration, mailbox, backend });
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

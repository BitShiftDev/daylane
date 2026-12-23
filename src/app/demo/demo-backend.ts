import { mockIPC } from "@tauri-apps/api/mocks";

import type {
  Account,
  AuthStatus,
  OwnRegistration,
  SignInRequest,
} from "../features/account/account-api";
import type { SavedFile } from "../features/mail/mail-api";
import { MAIL_SYNC_FAILED_EVENT } from "../features/mail/mail-store";
import type { Settings } from "../features/settings/settings-api";
import type { CommandError } from "../shared/command-error";
import { namedAccount, needsAccount } from "./account-commands";
import { DemoAccountBackend } from "./demo-account-backend";
import { type DemoAccount, clubAccount, privateAccount, workAccount } from "./demo-accounts";
import { emitForAccount } from "./demo-events";
import { DemoSettings } from "./demo-settings";

/** So lange „wartet“ die Demo auf die Anmeldung im Browser. */
const SIGN_IN_DELAY_MS = 1500;
/** Nach so kurzer Zeit gilt mit `?demo=abgelaufen` die Anmeldung des zweiten Kontos nicht mehr. */
const EXPIRY_DELAY_MS = 1500;
const EXPIRED: CommandError = {
  kind: "reauthRequired",
  message: "Anmeldung abgelaufen, bitte neu anmelden",
};

interface SignedIn {
  account: Account;
  ownRegistration: OwnRegistration | null;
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

  private constructor(private readonly variant: string | null) {
    this.settings = new DemoSettings(this.configured);
    this.waiting = [workAccount(variant === "voller-tag"), privateAccount(), clubAccount()];
    const signedOut = ["abgemeldet", "ohne-client-id", "alte-datenbank", "freigabe"];
    if (!signedOut.includes(variant ?? "")) {
      this.admit(null);
      if (variant !== "ein-konto") {
        this.admit(null);
      }
    }
    if (variant === "abgelaufen") {
      setTimeout(() => this.expire(this.accounts[1].account.id), EXPIRY_DELAY_MS);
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
        return reject({ kind: "signedOut", message: "Nicht angemeldet" });
      }
      switch (cmd) {
        case "sign_out":
          this.accounts.splice(this.accounts.indexOf(signedIn), 1);
          return null;
        case "change_draft_sender":
          return this.changeSender(signedIn, args["id"] as string, args["senderId"] as string);
        default:
          return cmd.startsWith("sync_") && signedIn.account.id === this.expiredId
            ? reject(EXPIRED)
            : signedIn.backend.handle(cmd, args);
      }
    }
    switch (cmd) {
      case "auth_status":
        return this.authStatus();
      case "sign_in":
        return this.signIn(args as SignInRequest);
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

  private expire(accountId: string): void {
    this.expiredId = accountId;
    emitForAccount(accountId, MAIL_SYNC_FAILED_EVENT, EXPIRED);
  }

  private find(accountId: string | undefined): SignedIn | undefined {
    return this.accounts.find(({ account }) => account.id === accountId);
  }

  private authStatus(): AuthStatus {
    return {
      accounts: this.accounts.map(({ account, ownRegistration }) => ({
        ...account,
        ownRegistration,
      })),
      configured: this.configured,
      problem: this.configured ? null : "Keine Client-ID eingetragen (Demo)",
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
    const cancelled = await new Promise<boolean>((resolve) => {
      this.cancelSignIn = () => resolve(true);
      setTimeout(() => resolve(false), SIGN_IN_DELAY_MS);
    });
    this.cancelSignIn = null;
    if (cancelled) {
      return reject({ kind: "cancelled", message: "Anmeldung abgebrochen" });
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
        message: "Microsoft verlangt die Zustimmung eines Administrators (Demo)",
      });
    }
    return this.admit(registration ?? null);
  }

  /** Ist niemand mehr übrig, meldet sich das letzte Konto noch einmal an. */
  private admit(ownRegistration: OwnRegistration | null): Account {
    const data = this.waiting.shift();
    if (!data) {
      return this.accounts[this.accounts.length - 1].account;
    }
    const { account } = data;
    const offline = this.variant === "offline";
    const backend = new DemoAccountBackend(data, offline, () => this.settings.state().settings.mail);
    this.accounts.push({ account, ownRegistration, backend });
    return account;
  }

  private changeSender(from: SignedIn, id: string, senderId: string): null | Promise<never> {
    const to = this.find(senderId);
    const draft = to && from.backend.giveDraft(id);
    if (!draft) {
      return reject({ kind: "notFound", message: "Den Entwurf gibt es nicht mehr." });
    }
    to.backend.takeDraft(draft);
    return null;
  }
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

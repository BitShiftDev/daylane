import type { AutoReply } from "../features/auto-reply/auto-reply-api";
import type { CommandError } from "../shared/command-error";
import { say } from "./demo-text";

/** So lange „wartet“ die Demo auf die Zustimmung im Browser. */
const CONSENT_DELAY_MS = 2000;
const SAVE_DELAY_MS = 400;

/**
 * Abwesenheitsnotiz im Demo-Modus. Nach jedem Neuladen fehlt die Zustimmung
 * wieder, damit sich auch der erste Schritt ansehen lässt.
 */
export class DemoAutoReply {
  private allowed = false;
  private cancelAllow: (() => void) | null = null;
  private reply: AutoReply = {
    mode: "off",
    start: null,
    end: null,
    internalMessage: "",
    externalMessage: "",
    externalAudience: "all",
  };

  constructor(private readonly offline: boolean) {}

  load(): AutoReply {
    this.check();
    return this.reply;
  }

  async save(reply: AutoReply): Promise<AutoReply> {
    this.check();
    await new Promise((resolve) => setTimeout(resolve, SAVE_DELAY_MS));
    this.reply = reply;
    return reply;
  }

  allow(): Promise<null> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.allowed = true;
        resolve(null);
      }, CONSENT_DELAY_MS);
      this.cancelAllow = () => {
        clearTimeout(timer);
        reject(problem("cancelled", say({ de: "Anmeldung abgebrochen", en: "Sign-in cancelled" })));
      };
    });
  }

  cancel(): void {
    this.cancelAllow?.();
    this.cancelAllow = null;
  }

  private check(): void {
    if (this.offline) {
      throw problem("network", "Demo ohne Verbindung");
    }
    if (!this.allowed) {
      throw problem("consentRequired", say({
        de: "Dafür fehlt noch deine Zustimmung bei Microsoft",
        en: "Microsoft still needs your consent for this",
      }));
    }
  }
}

function problem(kind: CommandError["kind"], message: string): CommandError {
  return { kind, message };
}

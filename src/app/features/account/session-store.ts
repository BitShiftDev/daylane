import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SettingsStore } from "../settings/settings-store";
import { AccountApi, MailboxOptions, SignInRequest, SignedInAccount } from "./account-api";

type Busy = "idle" | "signingIn" | "allowing" | "adding" | "signingOut";

/** Worum es bei einem Weg über den Browser geht. */
export interface BrowserRequest extends SignInRequest {
  /** Zustimmung zu geteilten Postfächern statt einer Anmeldung. */
  sharing?: boolean;
}

/** Angemeldete Konten samt geteilten Postfächern und welches davon die Oberfläche zeigt. */
@Service()
export class SessionStore {
  private readonly api = inject(AccountApi);
  private readonly settings = inject(SettingsStore);

  readonly status = resource({ loader: () => this.api.authStatus() });

  /** In der Reihenfolge, in der sie dazukamen; sie ändert sich nie. */
  readonly byAge = computed<readonly SignedInAccount[]>(() =>
    this.status.hasValue() ? this.status.value().accounts : [],
  );
  /** Die angemeldeten Konten ohne geteilte Postfächer. */
  readonly ownAccounts = computed(() => this.byAge().filter((a) => !a.mailbox));
  /** Alles, was sich zeigen lässt: jedes Konto, gefolgt von seinen geteilten Postfächern. */
  readonly accounts = computed<readonly SignedInAccount[]>(() =>
    this.ownAccounts().flatMap((a) => [a, ...this.mailboxesOf(a.id)]),
  );
  readonly accountIds = computed(() => this.accounts().map((a) => a.id), {
    equal: (a, b) => a.join("\n") === b.join("\n"),
  });
  /** Mehr als ein Postfach; erst dann nennt und wechselt die Oberfläche sie. */
  readonly several = computed(() => this.accounts().length > 1);

  /** Das Konto, das die Oberfläche zeigt: das zuletzt gewählte, sonst das erste. */
  readonly account = computed<SignedInAccount | null>(() => {
    const accounts = this.accounts();
    const { lastAccount } = this.settings.settings().general;
    return accounts.find((a) => a.id === lastAccount) ?? accounts[0] ?? null;
  });

  private readonly signInsState = signal<ReadonlyMap<string, number>>(new Map());

  private readonly busyState = signal<Busy>("idle");
  readonly busy = this.busyState.asReadonly();

  private readonly requestState = signal<BrowserRequest>({});
  /** Worum es bei der laufenden oder letzten Anmeldung oder Zustimmung ging; dazu gehört auch `error`. */
  readonly request = this.requestState.asReadonly();
  /** Wiederholt, was zu `request` gehört. */
  private repeat: () => Promise<unknown> = () => this.signIn();

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  /** Zeigt ab jetzt dieses Konto; ein unbekanntes ändert nichts. */
  show(accountId: string): void {
    if (this.knows(accountId)) {
      this.settings.update("general", { lastAccount: accountId });
    }
  }

  /** Meldet ein Konto an und zeigt es: ein weiteres oder erneut das aus `request`. */
  async signIn(request: SignInRequest = {}): Promise<void> {
    this.requestState.set(request);
    this.repeat = () => this.signIn(request);
    await this.run("signingIn", async () => {
      const { id } = await this.api.signIn(request);
      this.countSignIn(id);
      await this.readStatus();
      // Wer ein geteiltes Postfach ansieht und dafür sein Konto neu anmeldet, bleibt dort.
      if (this.account()?.mailbox?.ownerId !== id) {
        this.show(id);
      }
    });
  }

  /** Versucht noch einmal, woran `error` liegt. */
  async retry(): Promise<void> {
    await this.repeat();
  }

  /**
   * Meldet das gezeigte Konto erneut an, wenn seine Anmeldung abgelaufen ist;
   * bei einem geteilten Postfach das Konto dahinter.
   */
  async renew(): Promise<void> {
    await this.signIn({ accountId: this.ownerOf(this.requireAccountId()) });
  }

  /**
   * Fügt ein geteiltes Postfach hinzu. Hat das Konto noch nicht zugestimmt,
   * öffnet sich dafür zuerst Microsofts Seite. `false`, wenn es nicht klappte.
   */
  addMailbox(ownerId: string, address: string): Promise<boolean> {
    this.requestState.set({ accountId: ownerId, sharing: true });
    this.repeat = () => this.addMailbox(ownerId, address);
    return this.run("adding", async () => {
      try {
        await this.api.addSharedMailbox(ownerId, address);
      } catch (error) {
        if (toCommandError(error).kind !== "consentRequired") {
          throw error;
        }
        await this.consent(ownerId);
        this.busyState.set("adding");
        await this.api.addSharedMailbox(ownerId, address);
      }
      await this.readStatus();
    });
  }

  /** Holt die Zustimmung zu geteilten Postfächern für das Konto hinter `accountId` nach. */
  async allowSharing(accountId: string): Promise<boolean> {
    const ownerId = this.ownerOf(accountId);
    this.requestState.set({ accountId: ownerId, sharing: true });
    this.repeat = () => this.allowSharing(ownerId);
    return this.run("allowing", () => this.consent(ownerId));
  }

  private async consent(ownerId: string): Promise<void> {
    this.busyState.set("allowing");
    await this.api.allowSharedMailboxes(ownerId);
    this.countSignIn(ownerId);
  }

  /** Stellt ein, was Daylane in einem geteilten Postfach von selbst tut. */
  async setMailboxOptions(accountId: string, change: Partial<MailboxOptions>): Promise<void> {
    const mailbox = this.byAge().find((a) => a.id === accountId)?.mailbox;
    if (!mailbox) {
      return;
    }
    const { notify, markRead, rules } = { ...mailbox, ...change };
    try {
      await this.api.setMailboxOptions(accountId, { notify, markRead, rules });
    } catch (error) {
      this.errorState.set(toCommandError(error));
    }
    await this.readStatus();
  }

  async cancelSignIn(): Promise<void> {
    await this.api.cancelSignIn();
  }

  /**
   * Meldet nur dieses Konto mit seinen geteilten Postfächern ab oder entfernt
   * ein geteiltes Postfach; seine lokalen Daten verschwinden, die anderen bleiben.
   */
  async signOut(accountId: string): Promise<void> {
    await this.run("signingOut", async () => {
      try {
        await this.api.signOut(accountId);
      } finally {
        // Auch nach einem Fehler: Der Kern kann das Konto trotzdem schon entfernt haben.
        await this.readStatus();
      }
    });
  }

  /**
   * ID des gezeigten Kontos für eine Aktion; wirft wie der Rust-Kern, wenn
   * keines angemeldet ist. Aktionen mit mehreren Schritten und „Rückgängig“
   * fragen am Anfang einmal, damit alles beim selben Konto bleibt.
   */
  requireAccountId(): string {
    const account = this.account();
    if (!account) {
      throw { kind: "signedOut", message: "Nicht angemeldet" } satisfies CommandError;
    }
    return account.id;
  }

  /** Ob die Oberfläche dieses Konto noch zeigt; für Antworten, auf die eine Aktion gewartet hat. */
  shows(accountId: string): boolean {
    return this.account()?.id === accountId;
  }

  /** Ob dieses Konto angemeldet ist, gezeigt oder nicht. */
  knows(accountId: string): boolean {
    return this.accountIds().includes(accountId);
  }

  /** Geteilte Postfächer dieses Kontos. */
  mailboxesOf(ownerId: string): SignedInAccount[] {
    return this.byAge().filter((a) => a.mailbox?.ownerId === ownerId);
  }

  /** ID des Kontos, über dessen Anmeldung das Postfach läuft; ein Konto läuft über seine eigene. */
  ownerOf(accountId: string): string {
    return this.byAge().find((a) => a.id === accountId)?.mailbox?.ownerId ?? accountId;
  }

  /**
   * Wie oft sich das Konto hinter `accountId` seit dem Start angemeldet oder
   * zugestimmt hat; danach gelten „abgelaufen“ und „nicht zugestimmt“ nicht mehr.
   */
  signIns(accountId: string | undefined): number {
    return (accountId && this.signInsState().get(this.ownerOf(accountId))) || 0;
  }

  /** Adresse zum Unterscheiden; `null`, solange es nur ein Konto gibt. */
  distinguishingName(accountId: string): string | null {
    return this.several()
      ? (this.accounts().find((a) => a.id === accountId)?.email ?? null)
      : null;
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private countSignIn(accountId: string): void {
    this.signInsState.update((all) => new Map(all).set(accountId, (all.get(accountId) ?? 0) + 1));
  }

  private async readStatus(): Promise<void> {
    this.status.set(await this.api.authStatus());
  }

  /** `false`, wenn `action` scheiterte oder jemand abbrach. */
  private async run(busy: Busy, action: () => Promise<void>): Promise<boolean> {
    this.busyState.set(busy);
    this.errorState.set(null);
    try {
      await action();
      return true;
    } catch (error) {
      const commandError = toCommandError(error);
      // Abbrechen ist eine Entscheidung, kein Fehler.
      if (commandError.kind !== "cancelled") {
        this.errorState.set(commandError);
      }
      return false;
    } finally {
      this.busyState.set("idle");
    }
  }
}

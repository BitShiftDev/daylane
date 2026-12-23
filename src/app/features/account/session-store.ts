import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SettingsStore } from "../settings/settings-store";
import { AccountApi, SignInRequest, SignedInAccount } from "./account-api";

type Busy = "idle" | "signingIn" | "signingOut";

/** Angemeldete Konten und welches davon die Oberfläche zeigt. */
@Service()
export class SessionStore {
  private readonly api = inject(AccountApi);
  private readonly settings = inject(SettingsStore);

  readonly status = resource({ loader: () => this.api.authStatus() });

  /** Alle angemeldeten Konten in der Reihenfolge ihrer Anmeldung. */
  readonly accounts = computed<readonly SignedInAccount[]>(() =>
    this.status.hasValue() ? this.status.value().accounts : [],
  );
  readonly accountIds = computed(() => this.accounts().map((a) => a.id), {
    equal: (a, b) => a.join("\n") === b.join("\n"),
  });
  /** Mehr als ein Konto; erst dann nennt und wechselt die Oberfläche sie. */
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

  private readonly requestState = signal<SignInRequest>({});
  /** Worum es bei der laufenden oder letzten Anmeldung ging; dazu gehört auch `error`. */
  readonly request = this.requestState.asReadonly();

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
    await this.run("signingIn", async () => {
      const { id } = await this.api.signIn(request);
      this.signInsState.update((all) => new Map(all).set(id, (all.get(id) ?? 0) + 1));
      await this.readStatus();
      this.show(id);
    });
  }

  /** Meldet das gezeigte Konto erneut an, wenn seine Anmeldung abgelaufen ist. */
  async renew(): Promise<void> {
    await this.signIn({ accountId: this.requireAccountId() });
  }

  async cancelSignIn(): Promise<void> {
    await this.api.cancelSignIn();
  }

  /** Meldet nur dieses Konto ab; seine lokalen Daten verschwinden, die anderen bleiben. */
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

  /** Wie oft sich das Konto seit dem Start angemeldet hat; danach gilt „abgelaufen“ nicht mehr. */
  signIns(accountId: string | undefined): number {
    return (accountId && this.signInsState().get(accountId)) || 0;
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

  private async readStatus(): Promise<void> {
    this.status.set(await this.api.authStatus());
  }

  private async run(busy: Busy, action: () => Promise<void>): Promise<void> {
    this.busyState.set(busy);
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      const commandError = toCommandError(error);
      // Abbrechen ist eine Entscheidung, kein Fehler.
      if (commandError.kind !== "cancelled") {
        this.errorState.set(commandError);
      }
    } finally {
      this.busyState.set("idle");
    }
  }
}

import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { keepOverReload } from "../../shared/reload-memory";
import { texts } from "../../texts/texts";
import { SettingsStore } from "../settings/settings-store";
import {
  AccountApi,
  BrowserProvider,
  MailServer,
  MailboxOptions,
  OutgoingServer,
  SignInRequest,
  SignedInAccount,
} from "./account-api";
import { OwnedId, ownedKey } from "./owned";

/** Wert von `SessionStore.view` für „Alle Konten“; Konto-IDs sehen anders aus. */
export const JOINT_VIEW = "all";

type Busy = "idle" | "signingIn" | "allowing" | "adding" | "connecting" | "signingOut";

/** Worum es bei einem Weg über den Browser geht. */
export interface BrowserRequest extends SignInRequest {
  /** Zustimmung zu geteilten Postfächern statt einer Anmeldung. */
  sharing?: boolean;
}

/** Wofür das Fenster fragt, in dem sich Konten über IMAP anmelden. */
export interface MailSignIn {
  /** Dieses Konto braucht ein neues Passwort; `null`, wenn eins dazukommt. */
  account: SignedInAccount | null;
}

/** Eine gescheiterte Anmeldung: worum es ging und warum. */
interface FailedSignIn {
  request: SignInRequest;
  error: CommandError;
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

  /** Konten und Postfächer, aus denen sich Mails senden lassen. */
  readonly senders = computed(() => this.accounts().filter((a) => this.sends(a.id)));

  /** Was unter „Alle Konten“ steht: jedes Konto, von den geteilten Postfächern nur die eingeschalteten. */
  readonly jointAccounts = computed(() =>
    this.accounts().filter((a) => !a.mailbox || a.mailbox.joint),
  );
  /** Es gibt mindestens zwei, die „Alle Konten“ zusammen zeigen kann. */
  readonly canJoin = computed(() => this.jointAccounts().length > 1);
  /** Die Oberfläche zeigt „Alle Konten“. */
  readonly joint = computed(
    () => this.settings.settings().general.allAccounts && this.canJoin(),
  );

  /**
   * Das Konto, das die Oberfläche zeigt: das zuletzt gewählte, sonst das
   * erste. Unter „Alle Konten“ ist es das für alles, was zu genau einem
   * gehört und selbst keins nennt, etwa der Absender einer neuen Mail.
   */
  readonly account = computed<SignedInAccount | null>(() => {
    const accounts = this.joint() ? this.jointAccounts() : this.accounts();
    const { lastAccount } = this.settings.settings().general;
    return accounts.find((a) => a.id === lastAccount) ?? accounts[0] ?? null;
  });

  /** Die Mails und Ordner von `account` lassen sich nur ansehen. */
  readonly readOnly = computed(() => this.account()?.capabilities.changesMail === false);

  /** IDs aller Konten, die die Oberfläche zeigt: eines oder unter „Alle Konten“ mehrere. */
  readonly shownIds = computed<readonly string[]>(
    () => {
      const account = this.account();
      return this.joint() ? this.jointAccounts().map((a) => a.id) : account ? [account.id] : [];
    },
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );
  /** Woran sich ein Wechsel erkennen lässt; `undefined` ohne Konto. */
  readonly view = computed(() => (this.joint() ? JOINT_VIEW : this.account()?.id));

  private readonly signInsState = signal<ReadonlyMap<string, number>>(new Map());

  private readonly busyState = signal<Busy>("idle");
  readonly busy = this.busyState.asReadonly();

  /** Im Browser wartet eine Anmeldung oder Zustimmung; ein Neuladen der Oberfläche verlöre sie aus den Augen. */
  readonly inBrowser = computed(() => this.busy() === "signingIn" || this.busy() === "allowing");

  /**
   * Woran die letzte Anmeldung scheiterte, übersteht einen Wechsel der Sprache:
   * Vielleicht will jemand gerade das lesen. Was der Kern dazu schrieb, behält
   * seine Sprache.
   */
  private readonly failed: FailedSignIn | null = keepOverReload("failedSignIn", () => {
    const error = this.error();
    const { sharing, ...request } = this.request();
    return error && !sharing ? { request, error } : null;
  });

  private readonly requestState = signal<BrowserRequest>(this.failed?.request ?? {});
  /** Worum es bei der laufenden oder letzten Anmeldung oder Zustimmung ging; dazu gehört auch `error`. */
  readonly request = this.requestState.asReadonly();
  /** Bei wem sich zu `request` jemand anmeldet oder zustimmt. */
  readonly requestProvider = computed<BrowserProvider>(
    () => this.request().provider ?? "microsoft",
  );
  /** Wiederholt, was zu `request` gehört. */
  private repeat: () => Promise<unknown> = () => this.signIn(this.failed?.request);

  private readonly errorState = signal<CommandError | null>(this.failed?.error ?? null);
  readonly error = this.errorState.asReadonly();

  private readonly mailSignInState = signal<MailSignIn | null>(null);
  /** Das offene Fenster für ein IMAP-Konto; seine Fehler zeigt es selbst. */
  readonly mailSignIn = this.mailSignInState.asReadonly();

  /** Zeigt ab jetzt dieses Konto; ein unbekanntes ändert nichts. */
  show(accountId: string): void {
    if (this.knows(accountId)) {
      this.settings.update("general", { lastAccount: accountId, allAccounts: false });
    }
  }

  /** Wie `show`; ist das Konto schon allein zu sehen, ändert sich nichts. */
  showOnly(accountId: string): void {
    if (this.joint() || !this.shows(accountId)) {
      this.show(accountId);
    }
  }

  /** Zeigt ab jetzt alle Konten zusammen. */
  showAll(): void {
    this.settings.update("general", { allAccounts: true });
  }

  /** Zeigt dieses Konto, wenn es nicht schon mit anderen zusammen zu sehen ist. */
  reveal(accountId: string): void {
    if (!this.shows(accountId)) {
      this.show(accountId);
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
        this.reveal(id);
      }
    });
  }

  /** Versucht noch einmal, woran `error` liegt. */
  async retry(): Promise<void> {
    await this.repeat();
  }

  /**
   * Meldet das Konto erneut an, wenn seine Anmeldung abgelaufen ist; bei
   * einem geteilten Postfach das Konto dahinter. Ein IMAP-Konto fragt in
   * seinem Fenster nach dem neuen Passwort.
   */
  async renew(accountId = this.requireAccountId()): Promise<void> {
    const account = this.find(accountId);
    if (account?.provider === "imap") {
      this.mailSignInState.set({ account });
      return;
    }
    await this.signIn({ accountId: this.ownerOf(accountId), provider: account?.provider });
  }

  /** Öffnet das Fenster, in dem ein Konto über IMAP dazukommt. */
  openMailSignIn(): void {
    this.mailSignInState.set({ account: null });
  }

  closeMailSignIn(): void {
    this.mailSignInState.set(null);
  }

  /** Fügt ein Konto über IMAP hinzu und zeigt es. Fehler gehen an den Aufrufer. */
  async addMailAccount(
    address: string,
    name: string,
    password: string,
    server: MailServer,
    outgoing: OutgoingServer,
  ): Promise<void> {
    await this.connect(async () => {
      const { id } = await this.api.addMailAccount(address, name, password, server, outgoing);
      this.countSignIn(id);
      await this.readStatus();
      this.reveal(id);
    });
  }

  /** Meldet ein IMAP-Konto mit einem neuen Passwort an. Fehler gehen an den Aufrufer. */
  async renewMailPassword(accountId: string, password: string): Promise<void> {
    await this.connect(async () => {
      await this.api.renewMailPassword(accountId, password);
      this.countSignIn(accountId);
    });
  }

  private async connect(action: () => Promise<void>): Promise<void> {
    this.busyState.set("connecting");
    this.errorState.set(null);
    try {
      await action();
    } finally {
      this.busyState.set("idle");
    }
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
    const mailbox = this.find(accountId)?.mailbox;
    if (!mailbox) {
      return;
    }
    const { notify, markRead, rules, joint } = { ...mailbox, ...change };
    try {
      await this.api.setMailboxOptions(accountId, { notify, markRead, rules, joint });
    } catch (error) {
      this.errorState.set(toCommandError(error));
    }
    await this.readStatus();
  }

  /** Schaltet den lokalen Kalender eines IMAP-Kontos ein oder aus. */
  async setLocalCalendar(accountId: string, on: boolean): Promise<void> {
    try {
      await this.api.setLocalCalendar(accountId, on);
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
      throw { kind: "signedOut", message: texts.common.errors.signedOut } satisfies CommandError;
    }
    return account.id;
  }

  /** Ob die Oberfläche dieses Konto noch zeigt, auch neben anderen; für Antworten, auf die eine Aktion gewartet hat. */
  shows(accountId: string): boolean {
    return this.shownIds().includes(accountId);
  }

  /**
   * Schlüssel für eine Zeile in dem, was gerade zu sehen ist. Unter „Alle
   * Konten“ genügt die ID nicht: Läuft ein Postfach über zwei Konten, haben
   * seine Mails in beiden dieselbe.
   */
  keyOf(accountId: string, id: string): string {
    return this.joint() ? ownedKey(accountId, id) : id;
  }

  /** Konto und ID hinter einem Schlüssel aus `keyOf`; eine bloße ID gehört zum gezeigten Konto. */
  resolve(key: string): OwnedId {
    const space = key.indexOf(" ");
    const accountId = key.slice(0, Math.max(space, 0));
    return this.knows(accountId)
      ? { accountId, id: key.slice(space + 1) }
      : { accountId: this.requireAccountId(), id: key };
  }

  /** Ob dieses Konto angemeldet ist, gezeigt oder nicht. */
  knows(accountId: string): boolean {
    return this.accountIds().includes(accountId);
  }

  /** Das angemeldete Konto mit dieser ID. */
  find(accountId: string): SignedInAccount | undefined {
    return this.byAge().find((a) => a.id === accountId);
  }

  /** Ob sich Mails und Ordner dieses Kontos ändern lassen; sonst zeigt Daylane sie nur. */
  changesMail(accountId: string): boolean {
    return this.find(accountId)?.capabilities.changesMail !== false;
  }

  /** Ob aus diesem Konto Mails und Antworten hinausgehen. Bei Google kann der Kern das noch nicht. */
  sends(accountId: string): boolean {
    return this.find(accountId)?.provider !== "google";
  }

  /** Ob es Texte und Anhänge der Mails gibt. Bei Google kann der Kern sie noch nicht holen. */
  hasText(accountId: string): boolean {
    return this.find(accountId)?.provider !== "google";
  }

  /** Geteilte Postfächer dieses Kontos. */
  mailboxesOf(ownerId: string): SignedInAccount[] {
    return this.byAge().filter((a) => a.mailbox?.ownerId === ownerId);
  }

  /** ID des Kontos, über dessen Anmeldung das Postfach läuft; ein Konto läuft über seine eigene. */
  ownerOf(accountId: string): string {
    return this.find(accountId)?.mailbox?.ownerId ?? accountId;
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

  /** Adresse des Kontos an einer Zeile; `null`, solange nur eines zu sehen ist. */
  shownName(accountId: string): string | null {
    return this.joint() ? (this.find(accountId)?.email ?? null) : null;
  }

  /** Ob die Mail von ihrem eigenen Konto kommt. */
  isOwn({ accountId, fromAddress }: { accountId: string; fromAddress: string | null }): boolean {
    const own = this.find(accountId)?.email;
    return own !== undefined && own.toLowerCase() === fromAddress?.toLowerCase();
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

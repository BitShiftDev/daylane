import { Service, computed, effect, inject, signal, untracked } from "@angular/core";

import { Clock } from "../../shared/clock";
import { toCommandError } from "../../shared/command-error";
import { AccountApi } from "../account/account-api";
import { OwnAccount } from "../account/own-account";
import { AccountErrors, PerAccount } from "../account/per-account";
import { SettingsStore } from "../settings/settings-store";
import { AutoReply, AutoReplyApi } from "./auto-reply-api";
import { AutoReplyForm, isActive, toForm, toReply } from "./auto-reply-form";

type Busy = "idle" | "loading" | "saving" | "allowing";

const HOUR_MS = 3_600_000;

/**
 * Die Abwesenheitsnotiz, wie sie beim Anbieter steht, und die Eingaben dazu.
 * Hat das Konto schon zugestimmt, fragt der Store beim Start und danach jede
 * Stunde nach, denn auch Outlook kann sie ein- und ausschalten.
 */
@Service()
export class AutoReplyStore {
  private readonly api = inject(AutoReplyApi);
  private readonly accountApi = inject(AccountApi);
  private readonly session = inject(OwnAccount);
  private readonly settings = inject(SettingsStore);
  private readonly clock = inject(Clock);

  readonly accountId = computed(() => this.session.account()?.id ?? null);
  private readonly hour = computed(() => Math.floor(this.clock.now().getTime() / HOUR_MS));

  private readonly loaded = new PerAccount<AutoReply | null>(null, this.session);
  /** `null`, solange sie nicht geladen ist. */
  readonly reply = this.loaded.shown;
  readonly active = computed(() => {
    const reply = this.reply();
    return reply !== null && isActive(reply, this.clock.now());
  });

  private readonly drafts = new PerAccount<AutoReplyForm | null>(null, this.session);
  /** Es gibt Eingaben, die noch nicht gespeichert sind; sie überstehen einen Wechsel des Bereichs oder Kontos. */
  readonly unsaved = computed(() => this.reply() !== null && this.drafts.shown() !== null);
  readonly form = computed(() => {
    const reply = this.reply();
    return reply && (this.drafts.shown() ?? toForm(reply, untracked(this.clock.now)));
  });
  private readonly versionState = signal(0);
  /** Zählt hoch, wenn das Formular von außen einen neuen Stand bekommt; die Editoren entstehen dann neu. */
  readonly version = this.versionState.asReadonly();

  private readonly consent = new PerAccount<"unknown" | "missing">("unknown", this.session);
  /** Microsoft braucht erst eine Zustimmung. */
  readonly consentMissing = computed(() => this.consent.shown() === "missing");

  /** Laufende Anfrage; Speichern wartet auf sie, statt verloren zu gehen. */
  private readonly running = new PerAccount<Promise<void>>(Promise.resolve(), this.session);
  private readonly busyStates = new PerAccount<Busy>("idle", this.session);
  readonly busy = this.busyStates.shown;

  private readonly errors = new AccountErrors(this.session);
  readonly error = this.errors.shown;

  constructor() {
    effect(() => {
      this.hour();
      const accountId = this.accountId();
      if (accountId && this.settings.settings().mail.autoReplyAccounts.includes(accountId)) {
        untracked(() => void this.load());
      }
    });
  }

  /** Lädt den Stand; ungespeicherte Eingaben bleiben. */
  load(): Promise<void> {
    return this.run("loading", async (accountId) =>
      this.accept(accountId, await this.api.load(accountId)),
    );
  }

  edit(patch: Partial<AutoReplyForm>): void {
    const form = this.form();
    if (form) {
      this.drafts.setShown({ ...form, ...patch });
    }
  }

  discard(): void {
    this.drafts.setShown(null);
    this.versionState.update((v) => v + 1);
    this.errors.setShown();
  }

  /** Speichert die Eingaben; `true`, wenn sie jetzt gelten. */
  async save(): Promise<boolean> {
    const form = this.form();
    return form !== null && this.store(toReply(form));
  }

  /** Schaltet die Notiz aus; der Text bleibt für das nächste Mal. */
  async turnOff(): Promise<boolean> {
    const reply = this.reply();
    return reply !== null && this.store({ ...reply, mode: "off", start: null, end: null });
  }

  /** Holt im Browser die Zustimmung ein und lädt danach. */
  async allow(): Promise<void> {
    await this.run("allowing", async (accountId) => {
      await this.api.allow(accountId);
      this.accept(accountId, await this.api.load(accountId));
    });
  }

  async cancelAllow(): Promise<void> {
    await this.accountApi.cancelSignIn();
  }

  private async store(reply: AutoReply): Promise<boolean> {
    let saved = false;
    await this.run("saving", async (accountId) => {
      const current = await this.api.save(accountId, reply);
      this.drafts.set(accountId, null);
      this.accept(accountId, current);
      saved = true;
    });
    return saved;
  }

  private accept(accountId: string, reply: AutoReply): void {
    this.loaded.set(accountId, reply);
    this.consent.set(accountId, "unknown");
    if (!this.drafts.of(accountId)) {
      this.versionState.update((v) => v + 1);
    }
    this.remember(accountId, true);
  }

  /** Merkt sich, ob das Konto zugestimmt hat; nur dann fragt der Store von selbst nach. */
  private remember(accountId: string, allowed: boolean): void {
    const { autoReplyAccounts } = this.settings.settings().mail;
    if (autoReplyAccounts.includes(accountId) !== allowed) {
      this.settings.update("mail", {
        autoReplyAccounts: allowed
          ? [...autoReplyAccounts, accountId]
          : autoReplyAccounts.filter((id) => id !== accountId),
      });
    }
  }

  /** `action` bekommt das Konto, das beim Aufruf galt, auch wenn sie erst warten muss. */
  private async run(busy: Busy, action: (accountId: string) => Promise<void>): Promise<void> {
    const accountId = this.accountId();
    if (!accountId) {
      return;
    }
    while (this.busyStates.of(accountId) !== "idle") {
      if (busy === "loading") {
        return;
      }
      await this.running.of(accountId);
    }
    const running = this.perform(busy, accountId, action);
    this.running.set(accountId, running);
    await running;
  }

  private async perform(
    busy: Busy,
    accountId: string,
    action: (accountId: string) => Promise<void>,
  ): Promise<void> {
    this.busyStates.set(accountId, busy);
    this.errors.set(accountId, null);
    try {
      await action(accountId);
    } catch (error) {
      const commandError = toCommandError(error);
      if (commandError.kind === "consentRequired") {
        this.loaded.set(accountId, null);
        this.consent.set(accountId, "missing");
        this.remember(accountId, false);
      } else if (commandError.kind !== "cancelled") {
        this.errors.set(accountId, commandError);
      }
    } finally {
      this.busyStates.set(accountId, "idle");
    }
  }
}

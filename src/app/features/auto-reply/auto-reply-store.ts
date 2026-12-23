import { Service, computed, effect, inject, signal, untracked } from "@angular/core";

import { Clock } from "../../shared/clock";
import { CommandError, toCommandError } from "../../shared/command-error";
import { AccountApi } from "../account/account-api";
import { SessionStore } from "../account/session-store";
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
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);
  private readonly clock = inject(Clock);

  readonly accountId = computed(() => this.session.account()?.id ?? null);
  private readonly hour = computed(() => Math.floor(this.clock.now().getTime() / HOUR_MS));

  /** Mit dem Konto, zu dem sie gehört: Nach einem Wechsel gilt sie nicht mehr. */
  private readonly loaded = signal<{ accountId: string | null; reply: AutoReply } | null>(null);
  /** `null`, solange sie nicht geladen ist. */
  readonly reply = computed(() => {
    const loaded = this.loaded();
    return loaded && loaded.accountId === this.accountId() ? loaded.reply : null;
  });
  readonly active = computed(() => {
    const reply = this.reply();
    return reply !== null && isActive(reply, this.clock.now());
  });

  private readonly draftState = signal<{ accountId: string | null; form: AutoReplyForm } | null>(null);
  private readonly draft = computed(() => {
    const draft = this.draftState();
    return draft && draft.accountId === this.accountId() ? draft.form : null;
  });
  /** Es gibt Eingaben, die noch nicht gespeichert sind; sie überstehen einen Wechsel des Bereichs. */
  readonly unsaved = computed(() => this.reply() !== null && this.draft() !== null);
  readonly form = computed(() => {
    const reply = this.reply();
    return reply && (this.draft() ?? toForm(reply, untracked(this.clock.now)));
  });
  private readonly versionState = signal(0);
  /** Zählt hoch, wenn das Formular von außen einen neuen Stand bekommt; die Editoren entstehen dann neu. */
  readonly version = this.versionState.asReadonly();

  private readonly consentState = signal(false);
  /** Microsoft braucht erst eine Zustimmung. */
  readonly consentMissing = this.consentState.asReadonly();

  /** Laufende Anfrage; Speichern wartet auf sie, statt verloren zu gehen. */
  private running: Promise<void> = Promise.resolve();
  private readonly busyState = signal<Busy>("idle");
  readonly busy = this.busyState.asReadonly();

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  constructor() {
    effect(() => {
      this.hour();
      const accountId = this.accountId();
      if (accountId && this.settings.settings().mail.autoReplyAccount === accountId) {
        untracked(() => void this.load());
      }
    });
  }

  /** Lädt den Stand; ungespeicherte Eingaben bleiben. */
  load(): Promise<void> {
    return this.run("loading", async () => this.accept(await this.api.load()));
  }

  edit(patch: Partial<AutoReplyForm>): void {
    const form = this.form();
    if (form) {
      this.draftState.set({ accountId: this.accountId(), form: { ...form, ...patch } });
    }
  }

  discard(): void {
    this.draftState.set(null);
    this.versionState.update((v) => v + 1);
    this.errorState.set(null);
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
    await this.run("allowing", async () => {
      await this.api.allow();
      this.accept(await this.api.load());
    });
  }

  async cancelAllow(): Promise<void> {
    await this.accountApi.cancelSignIn();
  }

  private async store(reply: AutoReply): Promise<boolean> {
    let saved = false;
    await this.run("saving", async () => {
      const current = await this.api.save(reply);
      this.draftState.set(null);
      this.accept(current);
      saved = true;
    });
    return saved;
  }

  private accept(reply: AutoReply): void {
    const accountId = this.accountId();
    this.loaded.set({ accountId, reply });
    this.consentState.set(false);
    if (!this.draft()) {
      this.versionState.update((v) => v + 1);
    }
    this.settings.update("mail", { autoReplyAccount: accountId });
  }

  private async run(busy: Busy, action: () => Promise<void>): Promise<void> {
    while (this.busyState() !== "idle") {
      if (busy === "loading") {
        return;
      }
      await this.running;
    }
    this.running = this.perform(busy, action);
    await this.running;
  }

  private async perform(busy: Busy, action: () => Promise<void>): Promise<void> {
    this.busyState.set(busy);
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      const commandError = toCommandError(error);
      if (commandError.kind === "consentRequired") {
        this.loaded.set(null);
        this.consentState.set(true);
        this.settings.update("mail", { autoReplyAccount: null });
      } else if (commandError.kind !== "cancelled") {
        this.errorState.set(commandError);
      }
    } finally {
      this.busyState.set("idle");
    }
  }
}

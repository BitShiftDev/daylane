import { Service, computed, effect, inject, linkedSignal, signal, untracked } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import type { UndoStep } from "../lane/mail-undo";
import { SettingsStore } from "../settings/settings-store";
import { ComposeDraft, draftFor, draftFromDetail, newDraft, reopenedDraft } from "./compose-draft";
import {
  ComposeKind,
  DraftDetail,
  MailApi,
  MessageDetail,
  MessageSummary,
  Recipient,
} from "./mail-api";
import { formatRecipients } from "./recipients";

/** Hier steht der verworfene Entwurf, bis er im Kern gelöscht ist, auch über einen Neustart hinweg. */
const DISCARDED_KEY = "daylane.discardedDraft";

/** Das offene Verfassen-Formular. Es ersetzt den Lesebereich, bis es gesendet oder verworfen ist. */
@Service()
export class ComposeStore {
  private readonly session = inject(SessionStore);
  private readonly api = inject(MailApi);
  private readonly settings = inject(SettingsStore);

  private readonly draftState = signal<ComposeDraft | null>(null);
  readonly draft = this.draftState.asReadonly();
  /** Höchstens ein Formular; als Liste, damit jedes neue Formular frisch entsteht. */
  readonly open = computed(() => {
    const draft = this.draft();
    return draft ? [draft] : [];
  });

  private readonly draftsChangedState = signal(0);
  /** Zählt gespeicherte, gesendete und verworfene Entwürfe; die Entwurfsliste lädt dann neu. */
  readonly draftsChanged = this.draftsChangedState.asReadonly();

  private readonly openErrorState = signal<CommandError | null>(null);
  /** Warum sich ein Entwurf nicht öffnen ließ. */
  readonly openError = this.openErrorState.asReadonly();

  private readonly strandedState = linkedSignal<unknown, readonly ComposeDraft[]>({
    source: () => this.session.account()?.id,
    computation: () => [],
  });
  /** Mails, deren Formular schon weg ist, die sich aber nicht speichern ließen. */
  readonly stranded = this.strandedState.asReadonly();

  private readonly discardedState = linkedSignal<unknown, ComposeDraft | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });
  /**
   * Zuletzt verworfene Mail, solange sie sich zurückholen lässt. Ihr
   * gespeicherter Entwurf wird erst mit `finishDiscard` gelöscht.
   */
  readonly discarded = computed<UndoStep | null>(() => {
    const draft = this.discardedState();
    if (!draft) {
      return null;
    }
    const subject = draft.subject.trim();
    return {
      text: subject ? `„${subject}“ verworfen` : "Mail verworfen",
      key: "",
      run: async () => {
        this.restoreDiscarded();
      },
    };
  });
  /** Gespeicherter Entwurf, der schon als gelöscht gilt; die Entwurfsliste lässt ihn weg. */
  readonly discardedId = computed(() => this.discardedState()?.outboxId ?? null);

  constructor() {
    // Beim letzten Mal beendet, solange „Rückgängig“ noch dastand.
    effect(() => {
      const account = this.session.account();
      const left = account ? localStorage.getItem(DISCARDED_KEY) : null;
      if (left && left !== untracked(this.discardedId)) {
        void this.deleteDraft(left);
      }
    });
  }

  openNew(): void {
    this.openErrorState.set(null);
    this.draftState.set(newDraft(this.mailSettings().signature));
  }

  /** Neue Mail an `to`, etwa aus den Kontakten. */
  openNewTo(to: readonly Recipient[]): void {
    this.openErrorState.set(null);
    this.draftState.set({
      ...newDraft(this.mailSettings().signature),
      to: formatRecipients(to),
    });
  }

  /** Antwort oder Weiterleitung; `detail` liefert die Empfänger für „Allen antworten“. */
  openFor(
    kind: Exclude<ComposeKind, "new">,
    source: MessageSummary,
    detail: MessageDetail | null,
  ): void {
    this.openErrorState.set(null);
    const { signature, signatureOnReplies } = this.mailSettings();
    this.draftState.set(
      draftFor(
        kind,
        source,
        detail,
        this.session.account()?.email ?? null,
        signatureOnReplies ? signature : "",
      ),
    );
  }

  /** Wie `openFor`, lädt aber die Empfänger; offline ohne gespeicherten Text geht es ohne sie. */
  async openForMessage(kind: Exclude<ComposeKind, "new">, source: MessageSummary): Promise<void> {
    let detail: MessageDetail | null = null;
    try {
      detail = await this.api.messageDetail(source.id);
    } catch {
      // Dann antwortet man nur dem Absender.
    }
    this.openFor(kind, source, detail);
  }

  /** Öffnet einen lokalen Entwurf zum Weiterbearbeiten. */
  openDraft(outboxId: string): Promise<void> {
    return this.load(() => this.api.openDraft(outboxId));
  }

  /** Öffnet einen Entwurf aus dem Entwurfsordner, auch einen in Outlook angefangenen. */
  adoptDraft(messageId: string): Promise<void> {
    return this.load(() => this.api.adoptDraft(messageId));
  }

  /** Holt eine Mail zurück, die noch nicht gesendet ist, und öffnet sie wieder. */
  recall(outboxId: string): Promise<void> {
    return this.load(() => this.api.recallOutboxItem(outboxId));
  }

  /** Ein Entwurf wurde gespeichert, gesendet oder verworfen. */
  notifyDraftsChanged(): void {
    this.draftsChangedState.update((n) => n + 1);
  }

  /** Verwirft die Mail; bis zur nächsten Aktion holt `restoreDiscarded` sie zurück. */
  discard(draft: ComposeDraft): void {
    this.finishDiscard();
    this.discardedState.set(draft);
    if (draft.outboxId) {
      localStorage.setItem(DISCARDED_KEY, draft.outboxId);
      this.notifyDraftsChanged();
    }
  }

  /** Öffnet die verworfene Mail wieder im Formular; `false`, wenn es keine gibt. */
  restoreDiscarded(): boolean {
    const draft = this.discardedState();
    if (!draft) {
      return false;
    }
    this.forgetDiscarded();
    this.openErrorState.set(null);
    this.draftState.set(reopenedDraft(draft));
    return true;
  }

  /** Löscht die verworfene Mail endgültig. */
  finishDiscard(): void {
    const id = this.discardedId();
    this.discardedState.set(null);
    if (id) {
      void this.deleteDraft(id);
    }
  }

  close(): void {
    this.draftState.set(null);
  }

  /**
   * Das Formular verschwindet, ohne dass es jemand geschlossen hat. Ist seine
   * Mail noch offen (Bereichswechsel), geht es später mit `draft` weiter. Sonst
   * bleibt eine Mail, die sich nicht speichern ließ, unter `stranded`.
   */
  keep(draft: ComposeDraft): void {
    if (!this.session.account()) {
      this.close();
    } else if (this.draft()?.id === draft.id) {
      this.draftState.set(draft);
    } else if (draft.unsaved) {
      this.strandedState.update((list) => [...list.filter((d) => d.id !== draft.id), draft]);
    }
  }

  /** Öffnet eine Mail aus `stranded` wieder. */
  reopen(draft: ComposeDraft): void {
    this.strandedState.update((list) => list.filter((d) => d.id !== draft.id));
    this.draftState.set(draft);
  }

  dismissOpenError(): void {
    this.openErrorState.set(null);
  }

  private mailSettings() {
    return this.settings.settings().mail;
  }

  private forgetDiscarded(): void {
    this.discardedState.set(null);
    localStorage.removeItem(DISCARDED_KEY);
    this.notifyDraftsChanged();
  }

  private async deleteDraft(id: string): Promise<void> {
    if (localStorage.getItem(DISCARDED_KEY) === id) {
      localStorage.removeItem(DISCARDED_KEY);
    }
    try {
      await this.api.discardOutboxItem(id);
    } catch {
      // Der Entwurf bleibt dann liegen und steht wieder in der Liste.
    }
    this.notifyDraftsChanged();
  }

  private async load(fetch: () => Promise<DraftDetail>): Promise<void> {
    this.openErrorState.set(null);
    try {
      const detail = await fetch();
      if (detail.id === this.discardedId()) {
        // Über die Suche doch wieder geöffnet: Dann gilt das Verwerfen nicht mehr.
        this.forgetDiscarded();
      }
      this.draftState.set(draftFromDetail(detail));
      // Ein übernommener Entwurf aus Outlook steht jetzt auch lokal.
      this.notifyDraftsChanged();
    } catch (error) {
      this.openErrorState.set(toCommandError(error));
    }
  }
}

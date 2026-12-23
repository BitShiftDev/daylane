import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { ComposeDraft, draftFor, draftFromDetail, newDraft } from "./compose-draft";
import {
  ComposeKind,
  DraftDetail,
  MailApi,
  MessageDetail,
  MessageSummary,
  Recipient,
} from "./mail-api";
import { formatRecipients } from "./recipients";

/** Das offene Verfassen-Formular. Es ersetzt den Lesebereich, bis es gesendet oder verworfen ist. */
@Service()
export class ComposeStore {
  private readonly session = inject(SessionStore);
  private readonly api = inject(MailApi);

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

  openNew(): void {
    this.openErrorState.set(null);
    this.draftState.set(newDraft());
  }

  /** Neue Mail an `to`, etwa aus den Kontakten. */
  openNewTo(to: readonly Recipient[]): void {
    this.openErrorState.set(null);
    this.draftState.set({ ...newDraft(), to: formatRecipients(to) });
  }

  /** Antwort oder Weiterleitung; `detail` liefert die Empfänger für „Allen antworten“. */
  openFor(
    kind: Exclude<ComposeKind, "new">,
    source: MessageSummary,
    detail: MessageDetail | null,
  ): void {
    this.openErrorState.set(null);
    this.draftState.set(draftFor(kind, source, detail, this.session.account()?.email ?? null));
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

  /** Ein Entwurf wurde gespeichert, gesendet oder verworfen. */
  notifyDraftsChanged(): void {
    this.draftsChangedState.update((n) => n + 1);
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

  private async load(fetch: () => Promise<DraftDetail>): Promise<void> {
    this.openErrorState.set(null);
    try {
      const detail = await fetch();
      this.draftState.set(draftFromDetail(detail));
      // Ein übernommener Entwurf aus Outlook steht jetzt auch lokal.
      this.notifyDraftsChanged();
    } catch (error) {
      this.openErrorState.set(toCommandError(error));
    }
  }
}

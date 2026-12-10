import { Service, computed, inject, signal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { ComposeDraft, draftFor, newDraft } from "./compose-draft";
import { ComposeKind, MessageDetail, MessageSummary } from "./mail-api";

/** Das offene Verfassen-Formular. Es ersetzt den Lesebereich, bis es gesendet oder verworfen ist. */
@Service()
export class ComposeStore {
  private readonly session = inject(SessionStore);

  private readonly draftState = signal<ComposeDraft | null>(null);
  readonly draft = this.draftState.asReadonly();
  /** Höchstens ein Formular; als Liste, damit jedes neue Formular frisch entsteht. */
  readonly open = computed(() => {
    const draft = this.draft();
    return draft ? [draft] : [];
  });

  openNew(): void {
    this.draftState.set(newDraft());
  }

  /** Antwort oder Weiterleitung; `detail` liefert die Empfänger für „Allen antworten“. */
  openFor(
    kind: Exclude<ComposeKind, "new">,
    source: MessageSummary,
    detail: MessageDetail | null,
  ): void {
    this.draftState.set(draftFor(kind, source, detail, this.session.account()?.email ?? null));
  }

  close(): void {
    this.draftState.set(null);
  }
}

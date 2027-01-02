import { Service, computed, effect, inject, linkedSignal, signal, untracked } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { noteUnsaved } from "../../shared/unsaved-question";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import type { UndoStep } from "../lane/mail-undo";
import { SignatureStore } from "../settings/signature-store";
import {
  ComposeDraft,
  draftFor,
  draftFromDetail,
  newDraft,
  reopenedDraft,
} from "./compose-draft";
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

interface StoredDraft {
  accountId: string;
  outboxId: string;
}

/** Der gemerkte Entwurf; ältere Fassungen schrieben nur seine ID, er gehört dann zu `accountId`. */
function storedDiscard(accountId: string): StoredDraft | null {
  const stored = localStorage.getItem(DISCARDED_KEY);
  if (!stored?.startsWith("{")) {
    return stored ? { accountId, outboxId: stored } : null;
  }
  try {
    return JSON.parse(stored) as StoredDraft;
  } catch {
    return null;
  }
}

/**
 * Das offene Verfassen-Formular. Es ersetzt den Lesebereich, bis es gesendet
 * oder verworfen ist, und behält sein Konto, auch wenn jemand umschaltet.
 */
@Service()
export class ComposeStore {
  private readonly session = inject(SessionStore);
  private readonly api = inject(MailApi);
  private readonly signatures = inject(SignatureStore);

  private readonly draftState = signal<ComposeDraft | null>(null);
  /** Mit dem Abmelden ihres Kontos verschwindet auch die offene Mail. */
  readonly draft = computed(() => {
    const draft = this.draftState();
    return draft && this.session.knows(draft.accountId) ? draft : null;
  });
  /** Höchstens ein Formular; als Liste, damit jedes neue Formular frisch entsteht. */
  readonly open = computed(() => {
    const draft = this.draft();
    return draft ? [draft] : [];
  });

  /** Entwurf, den das offene Formular selbst angelegt hat; in `draft` steht er erst, wenn es geht. */
  private readonly savedState = signal<{ draftId: number; outboxId: string } | null>(null);
  /** Gespeicherter Entwurf zum offenen Formular, auch zu einer neuen Mail; `null` ohne einen. */
  readonly openId = computed(() => {
    const draft = this.draft();
    const saved = this.savedState();
    return draft && saved?.draftId === draft.id ? saved.outboxId : (draft?.outboxId ?? null);
  });

  /** Es gibt ein Konto, aus dem sich eine neue Mail senden lässt. */
  readonly canWrite = computed(() => this.session.senders().length > 0);

  private readonly draftsChangedState = signal(0);
  /** Zählt gespeicherte, gesendete und verworfene Entwürfe; die Entwurfsliste lädt dann neu. */
  readonly draftsChanged = this.draftsChangedState.asReadonly();

  private readonly openErrorState = signal<CommandError | null>(null);
  /** Warum sich ein Entwurf nicht öffnen ließ. */
  readonly openError = this.openErrorState.asReadonly();

  private readonly strandedState = signal<readonly ComposeDraft[]>([]);
  /** Mails aller Konten, deren Formular schon weg ist, die sich aber nicht speichern ließen. */
  readonly stranded = computed(() =>
    this.strandedState().filter((d) => this.session.knows(d.accountId)),
  );

  private readonly discardedState = linkedSignal<unknown, ComposeDraft | null>({
    source: () => this.session.view(),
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
      text: texts.compose.discarded(subject),
      key: "",
      run: async () => {
        this.restoreDiscarded();
      },
    };
  });
  /** Gespeicherter Entwurf, der schon als gelöscht gilt; die Entwurfsliste lässt ihn weg. */
  readonly discardedId = computed(() => this.discardedState()?.outboxId ?? null);

  /** Zuletzt gesendete Mail, damit „Rückgängig“ ihre Signatur nicht am Text erraten muss. */
  private sent: ComposeDraft | null = null;

  /** Formulare, die schon weg sind und noch speichern. */
  private settling: Promise<unknown> = Promise.resolve();

  constructor() {
    noteUnsaved(
      texts.common.unsaved.mail,
      () => this.draft()?.unsaved === true || this.stranded().length > 0,
      () => this.settling,
    );
    // Beim letzten Mal beendet, solange „Rückgängig“ noch dastand.
    effect(() => {
      const account = this.session.account();
      const left = account && storedDiscard(account.id);
      if (left && left.outboxId !== untracked(this.discardedId)) {
        void this.deleteDraft(left);
      }
    });
  }

  /** Ob sich diese Mail beantworten und weiterleiten lässt; das geht aus ihrem eigenen Konto. */
  canAnswer({ accountId }: MessageSummary): boolean {
    return this.session.allows("sends", accountId);
  }

  /** Ohne `canWrite` ändert sich nichts. */
  openNew(): void {
    if (!this.canWrite()) {
      return;
    }
    this.openErrorState.set(null);
    this.draftState.set(this.newDraft());
  }

  /** Neue Mail an `to`, etwa aus den Kontakten. */
  openNewTo(to: readonly Recipient[]): void {
    if (!this.canWrite()) {
      return;
    }
    this.openErrorState.set(null);
    this.draftState.set({
      ...this.newDraft(),
      to: formatRecipients(to),
    });
  }

  /** Antwort oder Weiterleitung aus dem Konto der Mail; `detail` liefert die Empfänger für „Allen antworten“. */
  openFor(
    kind: Exclude<ComposeKind, "new">,
    source: MessageSummary,
    detail: MessageDetail | null,
  ): void {
    const account = this.session.find(source.accountId);
    if (!account || !this.canAnswer(source)) {
      return;
    }
    this.openErrorState.set(null);
    const signature = this.signatures.defaultFor(account.id, "replies");
    this.draftState.set(draftFor(account, kind, source, detail, signature));
  }

  /** Wie `openFor`, lädt aber die Empfänger; offline ohne gespeicherten Text geht es ohne sie. */
  async openForMessage(kind: Exclude<ComposeKind, "new">, source: MessageSummary): Promise<void> {
    const { accountId } = source;
    let detail: MessageDetail | null = null;
    try {
      detail = await this.api.messageDetail(accountId, source.id);
    } catch {
      // Dann antwortet man nur dem Absender.
    }
    if (this.session.shows(accountId)) {
      this.openFor(kind, source, detail);
    }
  }

  /**
   * Dieselbe offene Mail, ab jetzt aus einem anderen Konto. `draft` ist ihr
   * Stand im Formular, schon mit dem neuen Konto und dessen Signatur; auch einen
   * gespeicherten Entwurf hat der Aufrufer umgezogen.
   */
  changeSender(draft: ComposeDraft): void {
    if (this.draft()?.id === draft.id) {
      this.draftState.set(draft);
    }
  }

  /** Öffnet einen lokalen Entwurf zum Weiterbearbeiten. */
  openDraft(outboxId: string): Promise<void> {
    return this.load(this.session.account()?.id, (id) => this.api.openDraft(id, outboxId));
  }

  /** Öffnet einen Entwurf aus dem Entwurfsordner, auch einen in Outlook angefangenen. */
  adoptDraft(messageId: string): Promise<void> {
    return this.load(this.session.account()?.id, (id) => this.api.adoptDraft(id, messageId));
  }

  /** Holt eine Mail zurück, die noch nicht gesendet ist, und öffnet sie wieder. */
  recall(accountId: string, outboxId: string): Promise<void> {
    return this.load(accountId, (id) => this.api.recallOutboxItem(id, outboxId));
  }

  /** `draft` liegt jetzt unter seiner `outboxId` im Postausgang. */
  noteSent(draft: ComposeDraft): void {
    this.sent = draft;
  }

  /** Das Formular zu `draft` hat seinen Entwurf unter `outboxId` gespeichert. */
  noteSaved(draft: ComposeDraft, outboxId: string): void {
    // Ein verdrängtes Formular speichert noch, wenn schon das nächste offen ist.
    if (this.draft()?.id === draft.id) {
      this.savedState.set({ draftId: draft.id, outboxId });
    }
  }

  /** Ein Entwurf wurde gespeichert, gesendet oder verworfen. */
  notifyDraftsChanged(): void {
    this.draftsChangedState.update((n) => n + 1);
  }

  /** Verwirft die Mail; bis zur nächsten Aktion holt `restoreDiscarded` sie zurück. */
  discard(draft: ComposeDraft): void {
    this.finishDiscard();
    this.discardedState.set(draft);
    const { accountId, outboxId } = draft;
    if (outboxId) {
      localStorage.setItem(
        DISCARDED_KEY,
        JSON.stringify({ accountId, outboxId } satisfies StoredDraft),
      );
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
    const draft = this.discardedState();
    this.discardedState.set(null);
    if (draft?.outboxId) {
      void this.deleteDraft({ accountId: draft.accountId, outboxId: draft.outboxId });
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
    if (!this.session.knows(draft.accountId)) {
      this.draftState.update((open) => (open?.id === draft.id ? null : open));
    } else if (this.draft()?.id === draft.id) {
      this.draftState.set(draft);
    } else if (draft.unsaved) {
      this.strandedState.update((list) => [...list.filter((d) => d.id !== draft.id), draft]);
    }
  }

  /** Das Formular ist weg, `saving` speichert noch, was darin stand. */
  settle(saving: Promise<void>): void {
    this.settling = Promise.all([this.settling, saving]);
  }

  /** Öffnet eine Mail aus `stranded` wieder. */
  reopen(draft: ComposeDraft): void {
    this.strandedState.update((list) => list.filter((d) => d.id !== draft.id));
    this.draftState.set(draft);
  }

  dismissOpenError(): void {
    this.openErrorState.set(null);
  }

  /** Kann das gezeigte Konto nicht senden, schreibt man aus dem ersten, das es kann. */
  private newDraft(): ComposeDraft {
    const shownId = this.session.requireAccountId();
    const senders = this.session.senders();
    const accountId = (senders.find((a) => a.id === shownId) ?? senders[0]).id;
    return newDraft(accountId, this.signatures.defaultFor(accountId, "newMail"));
  }

  private savedDraft(accountId: string, detail: DraftDetail): ComposeDraft {
    const use = detail.kind === "new" ? "newMail" : "replies";
    const preset = this.signatures.defaultFor(accountId, use);
    const draft = draftFromDetail(accountId, detail, preset?.id);
    const { sent } = this;
    return sent?.outboxId === draft.outboxId && sent.body === draft.body
      ? { ...draft, signature: sent.signature, defaultSignature: sent.defaultSignature }
      : draft;
  }

  private forgetDiscarded(): void {
    this.discardedState.set(null);
    localStorage.removeItem(DISCARDED_KEY);
    this.notifyDraftsChanged();
  }

  private async deleteDraft({ accountId, outboxId }: StoredDraft): Promise<void> {
    if (storedDiscard(accountId)?.outboxId === outboxId) {
      localStorage.removeItem(DISCARDED_KEY);
    }
    try {
      await this.api.discardOutboxItem(accountId, outboxId);
    } catch {
      // Der Entwurf bleibt dann liegen und steht wieder in der Liste.
    }
    this.notifyDraftsChanged();
  }

  private async load(
    accountId: string | undefined,
    fetch: (accountId: string) => Promise<DraftDetail>,
  ): Promise<void> {
    if (!accountId) {
      return;
    }
    this.openErrorState.set(null);
    try {
      const detail = await fetch(accountId);
      if (detail.id === this.discardedId()) {
        // Über die Suche doch wieder geöffnet: Dann gilt das Verwerfen nicht mehr.
        this.forgetDiscarded();
      }
      this.draftState.set(this.savedDraft(accountId, detail));
      // Ein übernommener Entwurf aus Outlook steht jetzt auch lokal.
      this.notifyDraftsChanged();
    } catch (error) {
      this.openErrorState.set(toCommandError(error));
    }
  }
}

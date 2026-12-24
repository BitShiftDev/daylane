import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { texts } from "../../texts/texts";
import type { OwnedId } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { planLabel } from "../lane/plan-format";
import { ComposeStore } from "./compose-store";
import type { OutboxItem } from "./mail-api";
import { OutboxStore } from "./outbox-store";

/** So lange steht bei „Später senden“ die Meldung mit „Rückgängig“ da. */
export const SCHEDULED_NOTE_MS = 10_000;

interface Waiting {
  accountId: string;
  id: string;
  text: string;
}

/**
 * „Rückgängig“ nach „Senden“: Während der Bedenkzeit, oder kurz nach „Später
 * senden“, holt es die Mail zurück ins Formular. Danach steht eine geplante
 * Mail im Postausgang. Wer das Konto wechselt, kann trotzdem noch zurücknehmen.
 */
@Service()
export class SendUndo {
  private readonly session = inject(SessionStore);
  private readonly compose = inject(ComposeStore);
  private readonly outbox = inject(OutboxStore);

  private readonly state = signal<Waiting | null>(null);
  /** Zuletzt gesendete Mail, solange die Meldung zu ihr dasteht. */
  readonly step = computed(() => {
    const waiting = this.state();
    return waiting && this.session.knows(waiting.accountId) ? waiting : null;
  });

  /** Seit dem Senden gab es keine andere Aktion; dann gilt ihm das Kürzel. */
  private readonly latest = linkedSignal(() => this.step() !== null);

  /** Mails im Postausgang ohne die, zu der gerade die Meldung dasteht. */
  readonly otherOutbox = computed(() => {
    const step = this.step();
    return this.outbox
      .list()
      .filter((item) => item.id !== step?.id || item.accountId !== step.accountId);
  });

  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Bietet „Rückgängig“ für `item` an, sofern es nicht sofort hinausgeht. */
  offer(accountId: string, item: OutboxItem, scheduled: boolean): void {
    this.dismiss();
    const at = new Date(item.nextAttemptAt);
    const wait = at.getTime() - Date.now();
    if (!(wait > 0)) {
      return;
    }
    // Eine vorher verworfene Mail ist damit endgültig verworfen, wie nach jeder Aktion.
    this.compose.finishDiscard();
    const subject = item.subject.trim();
    this.state.set({
      accountId,
      id: item.id,
      text: scheduled
        ? texts.compose.sendsAt(subject, planLabel(at, new Date()))
        : texts.compose.sendsSoon(subject),
    });
    this.timer = setTimeout(() => this.dismiss(), scheduled ? Math.min(wait, SCHEDULED_NOTE_MS) : wait);
  }

  /** Eine andere Aktion kam danach; das Kürzel gilt zuerst ihr. */
  yieldShortcut(): void {
    this.latest.set(false);
  }

  /** Die Aktion eben gehörte noch zum Senden; das Kürzel gilt wieder ihm. */
  reclaimShortcut(): void {
    this.latest.set(this.step() !== null);
  }

  /**
   * Kürzel für „Rückgängig“: nimmt das Jüngste zurück, das Senden oder die
   * Aktion, für die `undoAction` steht (`null`, wenn es keine gibt).
   */
  undoLatest(undoAction: (() => unknown) | null): boolean {
    if (this.step() && (this.latest() || !undoAction)) {
      void this.undo();
      return true;
    }
    undoAction?.();
    return undoAction !== null;
  }

  async undo(): Promise<void> {
    const waiting = this.step();
    if (waiting) {
      await this.reopen(waiting.accountId, waiting.id);
    }
  }

  /** Öffnet eine wartende Mail wieder im Formular; sie wird dann nicht gesendet. */
  async recall({ accountId, id }: OwnedId): Promise<void> {
    await this.reopen(accountId, id);
  }

  private async reopen(accountId: string, id: string): Promise<void> {
    if (this.state()?.id === id) {
      this.dismiss();
    }
    await this.compose.recall(accountId, id);
    this.outbox.items.reload();
  }

  dismiss(): void {
    clearTimeout(this.timer);
    this.state.set(null);
  }
}

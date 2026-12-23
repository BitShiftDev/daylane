import { Service, computed, inject, linkedSignal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { planLabel } from "../lane/plan-format";
import { ComposeStore } from "./compose-store";
import type { OutboxItem } from "./mail-api";
import { OutboxStore } from "./outbox-store";

/** So lange steht bei „Später senden“ die Meldung mit „Rückgängig“ da. */
export const SCHEDULED_NOTE_MS = 10_000;

interface Waiting {
  id: string;
  text: string;
}

/**
 * „Rückgängig“ nach „Senden“: Während der Bedenkzeit, oder kurz nach „Später
 * senden“, holt es die Mail zurück ins Formular. Danach steht eine geplante
 * Mail im Postausgang.
 */
@Service()
export class SendUndo {
  private readonly session = inject(SessionStore);
  private readonly compose = inject(ComposeStore);
  private readonly outbox = inject(OutboxStore);

  private readonly state = linkedSignal<unknown, Waiting | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });
  /** Zuletzt gesendete Mail, solange die Meldung zu ihr dasteht. */
  readonly step = this.state.asReadonly();

  /** Seit dem Senden gab es keine andere Aktion; dann gilt ihm das Kürzel. */
  private readonly latest = linkedSignal(() => this.state() !== null);

  /** Mails im Postausgang ohne die, zu der gerade die Meldung dasteht. */
  readonly otherOutbox = computed(() => {
    const id = this.state()?.id;
    return this.outbox.list().filter((item) => item.id !== id);
  });

  private timer: ReturnType<typeof setTimeout> | undefined;

  /** Bietet „Rückgängig“ für `item` an, sofern es nicht sofort hinausgeht. */
  offer(item: OutboxItem, scheduled: boolean): void {
    this.dismiss();
    const at = new Date(item.nextAttemptAt);
    const wait = at.getTime() - Date.now();
    if (!(wait > 0)) {
      return;
    }
    // Eine vorher verworfene Mail ist damit endgültig verworfen, wie nach jeder Aktion.
    this.compose.finishDiscard();
    const subject = item.subject.trim();
    const when = scheduled ? planLabel(at, new Date()) : "gleich";
    this.state.set({
      id: item.id,
      text: `${subject ? `„${subject}“` : "Die Mail"} wird ${when} gesendet`,
    });
    this.timer = setTimeout(() => this.dismiss(), scheduled ? Math.min(wait, SCHEDULED_NOTE_MS) : wait);
  }

  /** Eine andere Aktion kam danach; das Kürzel gilt zuerst ihr. */
  yieldShortcut(): void {
    this.latest.set(false);
  }

  /** Die Aktion eben gehörte noch zum Senden; das Kürzel gilt wieder ihm. */
  reclaimShortcut(): void {
    this.latest.set(this.state() !== null);
  }

  /**
   * Kürzel für „Rückgängig“: nimmt das Jüngste zurück, das Senden oder die
   * Aktion, für die `undoAction` steht (`null`, wenn es keine gibt).
   */
  undoLatest(undoAction: (() => unknown) | null): boolean {
    if (this.state() && (this.latest() || !undoAction)) {
      void this.undo();
      return true;
    }
    undoAction?.();
    return undoAction !== null;
  }

  async undo(): Promise<void> {
    const id = this.state()?.id;
    if (id) {
      await this.recall(id);
    }
  }

  /** Öffnet eine wartende Mail wieder im Formular; sie wird dann nicht gesendet. */
  async recall(id: string): Promise<void> {
    if (this.state()?.id === id) {
      this.dismiss();
    }
    await this.compose.recall(id);
    this.outbox.items.reload();
  }

  dismiss(): void {
    clearTimeout(this.timer);
    this.state.set(null);
  }
}

import { Service, computed, inject, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { onAccountEvent } from "../account/account-events";
import { SessionStore } from "../account/session-store";
import { MailApi, OutboxItem, OutgoingMail } from "./mail-api";

/** Ereignis des Rust-Kerns, wenn sich die Outbox verändert hat; Spiegel von `OUTBOX_CHANGED_EVENT`. */
export const OUTBOX_CHANGED_EVENT = "outbox-changed";

/** Mails auf dem Weg zum Anbieter: ablegen, anzeigen, erneut versuchen, verwerfen. */
@Service()
export class OutboxStore {
  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);

  readonly items = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.outboxItems(accountId),
  });

  /** Einträge oder eine leere Liste, solange nichts geladen ist. */
  readonly list = computed(() => (this.items.hasValue() ? this.items.value() : []));

  private readonly errorState = signal<CommandError | null>(null);
  /** Fehler beim Erneut-Versuchen oder Verwerfen. */
  readonly error = this.errorState.asReadonly();

  constructor() {
    onAccountEvent(OUTBOX_CHANGED_EVENT, () => this.items.reload());
  }

  /** Legt eine Mail in die Outbox. Fehler (etwa ein ungültiger Empfänger) gehen an den Aufrufer. */
  async queue(accountId: string, mail: OutgoingMail): Promise<OutboxItem> {
    const item = await this.api.queueMail(accountId, mail);
    this.items.reload();
    return item;
  }

  async retry(id: string): Promise<void> {
    await this.run(() => this.api.retryOutboxItem(this.session.requireAccountId(), id));
  }

  async discard(id: string): Promise<void> {
    await this.run(() => this.api.discardOutboxItem(this.session.requireAccountId(), id));
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      this.errorState.set(toCommandError(error));
    } finally {
      this.items.reload();
    }
  }
}

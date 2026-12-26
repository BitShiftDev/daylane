import { Service, computed, inject, resource } from "@angular/core";

import { onAccountEvent } from "../account/account-events";
import { OwnedId, loadOwned } from "../account/owned";
import { AccountErrors } from "../account/per-account";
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
    params: () => this.session.shownIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.outboxItems(id)),
  });

  /** Einträge oder eine leere Liste, solange nichts geladen ist. */
  readonly list = computed(() => (this.items.hasValue() ? this.items.value() : []));

  private readonly errors = new AccountErrors();
  /** Fehler beim Erneut-Versuchen, Ablegen oder Verwerfen. */
  readonly error = this.errors.shown;

  constructor() {
    onAccountEvent(OUTBOX_CHANGED_EVENT, () => this.items.reload());
  }

  /** Legt eine Mail in die Outbox. Fehler (etwa ein ungültiger Empfänger) gehen an den Aufrufer. */
  async queue(accountId: string, mail: OutgoingMail): Promise<OutboxItem> {
    const item = await this.api.queueMail(accountId, mail);
    this.items.reload();
    return item;
  }

  async retry({ accountId, id }: OwnedId): Promise<void> {
    await this.errors.attempt(() => this.api.retryOutboxItem(accountId, id), accountId);
    this.items.reload();
  }

  /** Legt eine Mail, bei der offen ist, ob sie hinausging, als gesendet ab. */
  async confirm({ accountId, id }: OwnedId): Promise<void> {
    await this.errors.attempt(() => this.api.confirmOutboxItem(accountId, id), accountId);
    this.items.reload();
  }

  async discard({ accountId, id }: OwnedId): Promise<void> {
    await this.errors.attempt(() => this.api.discardOutboxItem(accountId, id), accountId);
    this.items.reload();
  }
}

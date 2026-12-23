import { DestroyRef, Service, computed, inject, resource, signal } from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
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
    loader: () => this.api.outboxItems(),
  });

  /** Einträge oder eine leere Liste, solange nichts geladen ist. */
  readonly list = computed(() => (this.items.hasValue() ? this.items.value() : []));

  private readonly errorState = signal<CommandError | null>(null);
  /** Fehler beim Erneut-Versuchen oder Verwerfen. */
  readonly error = this.errorState.asReadonly();

  constructor() {
    const unlisten = listen(OUTBOX_CHANGED_EVENT, () => this.items.reload());
    inject(DestroyRef).onDestroy(() => {
      void unlisten.then((stop) => stop()).catch(() => undefined);
    });
  }

  /** Legt eine Mail in die Outbox. Fehler (etwa ein ungültiger Empfänger) gehen an den Aufrufer. */
  async queue(mail: OutgoingMail): Promise<OutboxItem> {
    const item = await this.api.queueMail(mail);
    this.items.reload();
    return item;
  }

  async retry(id: string): Promise<void> {
    await this.run(() => this.api.retryOutboxItem(id));
  }

  async discard(id: string): Promise<void> {
    await this.run(() => this.api.discardOutboxItem(id));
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

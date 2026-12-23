import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import type { CommandError } from "../../shared/command-error";
import { CALENDAR_SYNC_FAILED_EVENT } from "../calendar/calendar-store";
import { CONTACTS_SYNC_FAILED_EVENT } from "../contacts/contacts-store";
import { MailApi } from "../mail/mail-api";
import { MAIL_CHANGES_EVENT, MAIL_SYNCED_EVENT, MAIL_SYNC_FAILED_EVENT } from "../mail/mail-store";
import { onAnyAccountEvent } from "./account-events";
import { AccountErrors } from "./per-account";
import { SessionStore } from "./session-store";

/** Was die Oberfläche von allen Konten auf einmal weiß: Ungelesenes und abgelaufene Anmeldungen. */
@Service()
export class AccountOverview {
  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);

  private readonly expiries = new AccountErrors();
  private readonly revision = signal(0);

  /** Ungelesene Mails im Posteingang je Konto; nur bei mehreren Konten. */
  private readonly unreadCounts = resource({
    params: () =>
      this.session.several()
        ? { ids: this.session.accountIds(), revision: this.revision() }
        : undefined,
    loader: async ({ params: { ids } }) =>
      new Map(await Promise.all(ids.map(async (id) => [id, await this.countUnread(id)] as const))),
  });
  /** Bleibt beim Neuzählen stehen. */
  private readonly counts = linkedSignal<
    ReadonlyMap<string, number> | null,
    ReadonlyMap<string, number>
  >({
    source: () => (this.unreadCounts.hasValue() ? this.unreadCounts.value() : null),
    computation: (counts, previous) => counts ?? previous?.value ?? new Map(),
  });

  /** Ein nicht gezeigtes Konto hat Ungelesenes oder braucht eine neue Anmeldung. */
  readonly attention = computed(() =>
    this.session
      .accountIds()
      .some((id) => !this.session.shows(id) && (this.unread(id) > 0 || this.expired(id))),
  );

  constructor() {
    const refresh = () => this.revision.update((n) => n + 1);
    onAnyAccountEvent(MAIL_SYNCED_EVENT, refresh);
    onAnyAccountEvent(MAIL_CHANGES_EVENT, refresh);
    for (const event of [
      MAIL_SYNC_FAILED_EVENT,
      CALENDAR_SYNC_FAILED_EVENT,
      CONTACTS_SYNC_FAILED_EVENT,
    ]) {
      onAnyAccountEvent<CommandError>(event, (error, accountId) =>
        this.expiries.noteSyncFailed(accountId, error),
      );
    }
  }

  unread(accountId: string): number {
    return this.counts().get(accountId) ?? 0;
  }

  /** Das Konto lässt sich erst nach einer neuen Anmeldung wieder abgleichen. */
  expired(accountId: string): boolean {
    return this.expiries.of(accountId) !== null;
  }

  private async countUnread(accountId: string): Promise<number> {
    try {
      const folders = await this.api.mailFolders(accountId);
      return folders.find((f) => f.role === "inbox")?.unreadCount ?? 0;
    } catch {
      return 0;
    }
  }
}

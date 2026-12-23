import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import type { CommandError, ErrorKind } from "../../shared/command-error";
import { CALENDAR_SYNC_FAILED_EVENT } from "../calendar/calendar-store";
import { CONTACTS_SYNC_FAILED_EVENT } from "../contacts/contacts-store";
import { MailApi } from "../mail/mail-api";
import { MAIL_CHANGES_EVENT, MAIL_SYNCED_EVENT, MAIL_SYNC_FAILED_EVENT } from "../mail/mail-store";
import { onAnyAccountEvent } from "./account-events";
import { SessionStore } from "./session-store";
import { SyncProblems } from "./sync-problems";

/** Was unter einem Konto steht, solange es sich nicht abgleichen lässt. */
const PROBLEMS: Partial<Record<ErrorKind, string>> = {
  reauthRequired: "Anmeldung abgelaufen",
  consentRequired: "Zustimmung fehlt",
  noAccess: "Kein Zugriff mehr",
};

/** Was die Oberfläche von allen Konten auf einmal weiß: Ungelesenes und warum sich eins nicht abgleichen lässt. */
@Service()
export class AccountOverview {
  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);

  private readonly problems = inject(SyncProblems);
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

  /** Ein nicht gezeigtes Konto hat Ungelesenes oder lässt sich nicht abgleichen. */
  readonly attention = computed(() =>
    this.session
      .accountIds()
      .some((id) => !this.session.shows(id) && (this.unread(id) > 0 || this.problem(id) !== null)),
  );

  constructor() {
    const refresh = () => this.revision.update((n) => n + 1);
    onAnyAccountEvent(MAIL_SYNCED_EVENT, (_, accountId) => {
      this.problems.noteSynced(accountId);
      refresh();
    });
    onAnyAccountEvent(MAIL_CHANGES_EVENT, refresh);
    for (const event of [
      MAIL_SYNC_FAILED_EVENT,
      CALENDAR_SYNC_FAILED_EVENT,
      CONTACTS_SYNC_FAILED_EVENT,
    ]) {
      onAnyAccountEvent<CommandError>(event, (error, accountId) =>
        this.problems.noteSyncFailed(accountId, error),
      );
    }
  }

  unread(accountId: string): number {
    return this.counts().get(accountId) ?? 0;
  }

  /** Ungelesenes in allem, was „Alle Konten“ zusammen zeigt. */
  readonly unreadTogether = computed(() =>
    this.session.jointAccounts().reduce((sum, account) => sum + this.unread(account.id), 0),
  );

  /** Das Konto lässt sich erst nach einer neuen Anmeldung wieder abgleichen. */
  expired(accountId: string): boolean {
    return this.problems.of(accountId)?.kind === "reauthRequired";
  }

  /** Warum sich das Konto nicht abgleichen lässt, in zwei, drei Worten; sonst `null`. */
  problem(accountId: string): string | null {
    const kind = this.problems.of(accountId)?.kind;
    return (kind && PROBLEMS[kind]) ?? null;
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

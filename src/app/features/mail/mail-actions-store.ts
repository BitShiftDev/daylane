import { Service, computed, inject, resource } from "@angular/core";

import { onAccountEvent } from "../account/account-events";
import { Owned, OwnedId, groupBy, loadOwned } from "../account/owned";
import { AccountErrors } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { SettingsStore } from "../settings/settings-store";
import { ComposeStore } from "./compose-store";
import { MailAction, MailApi, MailChange } from "./mail-api";
import { MAIL_CHANGES_EVENT, MailListEntry, MailStore } from "./mail-store";
import { SendUndo } from "./send-undo";

/** Aktionen, nach denen die Mail nicht mehr im Ordner steht. */
export function removes(action: MailAction): boolean {
  return action.action === "archive" || action.action === "delete" || action.action === "move";
}

/** Zeilen, die in demselben Ordner desselben Kontos stehen. */
export interface Place {
  accountId: string;
  folderId: string;
  entries: MailListEntry[];
}

/** Zerlegt Zeilen nach Konto und Ordner; Ordner-IDs gelten nur in ihrem Konto. */
export function byPlace(entries: readonly MailListEntry[]): Place[] {
  return groupBy(entries, ({ latest }) => `${latest.accountId} ${latest.folderId}`).map(
    (group) => ({
      accountId: group[0].latest.accountId,
      folderId: group[0].latest.folderId,
      entries: group,
    }),
  );
}

/**
 * Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Verschieben,
 * Archivieren und Löschen, für eine Zeile oder mehrere. Sie wirken sofort, der
 * Rust-Kern schickt sie im Hintergrund an den Anbieter; was er ablehnt, steht
 * in `failedChanges`.
 */
@Service()
export class MailActionsStore {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly sending = inject(SendUndo);
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  /** Änderungen an Mails, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.session.shownIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.mailChanges(id)),
  });

  /** Vom Anbieter abgelehnte Änderungen; warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failedChanges = computed<(MailChange & Owned)[]>(() =>
    this.changes.hasValue() ? this.changes.value().filter((c) => c.status === "failed") : [],
  );

  /** Zahl der Änderungen, die schon einmal am Netz gescheitert sind und warten. */
  readonly deferredChanges = computed(() =>
    this.changes.hasValue()
      ? this.changes.value().filter((c) => c.status === "queued" && c.attempts > 0).length
      : 0,
  );

  private readonly errors = new AccountErrors();
  /** Warum die letzte Aktion nicht ausgeführt wurde. */
  readonly error = this.errors.shown;

  constructor() {
    onAccountEvent(MAIL_CHANGES_EVENT, () => this.changes.reload());
  }

  /**
   * Öffnet eine Zeile im Lesebereich. Eine ungelesene Konversation bzw. Mail
   * gilt damit als gelesen, sofern die Einstellungen das nicht abschalten. In
   * einem geteilten Postfach sehen das alle, deshalb gilt dort sein eigener
   * Schalter. Entwürfe öffnen sich im Formular.
   */
  open(key: string): void {
    this.mail.selectEntry(key);
    const entry = this.mail.selectedEntry();
    const mailbox = entry && this.session.find(entry.latest.accountId)?.mailbox;
    const markRead = mailbox ? mailbox.markRead : this.settings.settings().mail.markReadOnOpen;
    if (markRead && entry && !entry.draft && entry.unreadCount > 0) {
      void this.applyTo([entry], { action: "markRead" });
    }
  }

  /** Strg+Klick: nimmt eine Zeile zur Auswahl dazu oder heraus. */
  toggle(key: string): void {
    this.choose(this.mail.toggledSelection(key));
  }

  /** Umschalt+Klick oder Umschalt+Pfeil: wählt alle Zeilen bis `key`. */
  extendTo(key: string): void {
    this.choose(this.mail.rangeTo(key));
  }

  /** Strg+A in der Liste. */
  selectAll(): void {
    this.choose(this.mail.allKeys());
  }

  /** Mehrere Zeilen bilden eine Mehrfachauswahl, eine einzelne öffnet sich, keine hebt die Wahl auf. */
  private choose(keys: string[]): void {
    if (keys.length > 1) {
      this.mail.selectMany(keys);
    } else if (keys.length === 1) {
      this.open(keys[0]);
    } else {
      this.mail.clearSelection();
    }
  }

  /**
   * Wendet eine Aktion auf `entries` an, ohne danach eine andere Zeile zu
   * öffnen. In der nach Konversationen gruppierten Liste gilt sie der ganzen
   * Konversation (wie genau, entscheidet der Rust-Kern), sonst der einzelnen
   * Mail. Zeilen aus mehreren Ordnern oder Konten gehen je Ordner an den
   * Kern. `false`, wenn sie nicht (ganz) ausgeführt wurde; den Grund nennt `error`.
   */
  async applyTo(entries: readonly MailListEntry[], action: MailAction): Promise<boolean> {
    const searching = this.mail.searching();
    const wholeConversations = this.mail.threaded() && !searching;
    const places = byPlace(entries);
    return this.change(async () => {
      for (const { accountId, folderId, entries } of places) {
        const messageIds = entries.map((e) => e.latest.id);
        await this.api.applyMailAction(
          accountId,
          folderId,
          messageIds,
          wholeConversations,
          action,
        );
        if (searching) {
          entries.forEach((e) => this.mail.patchSearchResults(e.latest, action));
        }
      }
    }, places[0]?.accountId);
  }

  /**
   * Führt Änderungen an Mails aus und liest danach alles neu; `false` bei
   * einem Fehler, der dann bei `accountId` steht, ohne Angabe beim gezeigten Konto.
   */
  async change(run: () => Promise<void>, accountId?: string): Promise<boolean> {
    // „Rückgängig“ gilt ab jetzt dieser Änderung, nicht mehr einer verworfenen Mail.
    this.compose.finishDiscard();
    this.sending.yieldShortcut();
    const done = await this.errors.attempt(run, accountId);
    this.mail.refresh();
    this.changes.reload();
    return done;
  }

  async retry({ accountId, id }: OwnedId): Promise<void> {
    await this.errors.attempt(() => this.api.retryMailChange(accountId, id), accountId);
    this.changes.reload();
  }

  /** Verwirft eine Änderung; die Mail zeigt danach wieder den Stand des Anbieters. */
  async discard({ accountId, id }: OwnedId): Promise<void> {
    await this.errors.attempt(() => this.api.discardMailChange(accountId, id), accountId);
    this.changes.reload();
    this.mail.refresh();
  }

  dismissError(): void {
    this.errors.setShown();
  }
}

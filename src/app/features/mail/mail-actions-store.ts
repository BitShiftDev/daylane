import { DestroyRef, Service, computed, inject, resource, signal } from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { SettingsStore } from "../settings/settings-store";
import { MailAction, MailApi, MailChange } from "./mail-api";
import { MAIL_CHANGES_EVENT, MailListEntry, MailStore } from "./mail-store";

/** Aktionen, nach denen die Mail nicht mehr im Ordner steht. */
function removes(action: MailAction): boolean {
  return action.action === "archive" || action.action === "delete" || action.action === "move";
}

/**
 * Mail-Aktionen: Gelesen und Ungelesen, Kennzeichnen, Verschieben,
 * Archivieren und Löschen. Sie wirken sofort, der Rust-Kern schickt sie im
 * Hintergrund an den Anbieter; was er ablehnt, steht in `failedChanges`.
 */
@Service()
export class MailActionsStore {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  /** Änderungen an Mails, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.session.account()?.id,
    loader: () => this.api.mailChanges(),
  });

  /** Vom Anbieter abgelehnte Änderungen; warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failedChanges = computed<MailChange[]>(() =>
    this.changes.hasValue() ? this.changes.value().filter((c) => c.status === "failed") : [],
  );

  /** Zahl der Änderungen, die schon einmal am Netz gescheitert sind und warten. */
  readonly deferredChanges = computed(() =>
    this.changes.hasValue()
      ? this.changes.value().filter((c) => c.status === "queued" && c.attempts > 0).length
      : 0,
  );

  private readonly errorState = signal<CommandError | null>(null);
  /** Warum die letzte Aktion nicht ausgeführt wurde. */
  readonly error = this.errorState.asReadonly();

  constructor() {
    const unlisten = listen(MAIL_CHANGES_EVENT, () => this.changes.reload());
    inject(DestroyRef).onDestroy(() => {
      void unlisten.then((stop) => stop()).catch(() => undefined);
    });
  }

  /**
   * Öffnet eine Zeile im Lesebereich. Eine ungelesene Konversation bzw. Mail
   * gilt damit als gelesen, sofern die Einstellungen das nicht abschalten;
   * Entwürfe öffnen sich im Formular.
   */
  open(key: string): void {
    this.mail.selectEntry(key);
    const entry = this.mail.selectedEntry();
    const markRead = this.settings.settings().mail.markReadOnOpen;
    if (markRead && entry && !entry.draft && entry.unreadCount > 0) {
      void this.apply({ action: "markRead" }, entry);
    }
  }

  /**
   * Wendet eine Aktion auf eine Zeile an, ohne Angabe auf die gewählte. In
   * der nach Konversationen gruppierten Liste gilt sie der Konversation (wie
   * genau, entscheidet der Rust-Kern), sonst der einzelnen Mail. Verschwindet
   * die gewählte Zeile aus dem Ordner, rückt die nächste nach.
   */
  async apply(action: MailAction, entry = this.mail.selectedEntry()): Promise<void> {
    if (!entry || entry.draft) {
      return;
    }
    const searching = this.mail.searching();
    const folderId = searching ? entry.latest.folderId : this.mail.selectedFolderId();
    if (!folderId) {
      return;
    }
    const next =
      removes(action) && entry.key === this.mail.selectedKey()
        ? { entry: this.mail.neighbour(entry.key) }
        : null;
    this.errorState.set(null);
    try {
      await this.api.applyMailAction(
        folderId,
        [entry.latest.id],
        this.mail.threaded() && !searching,
        action,
      );
    } catch (error) {
      this.errorState.set(toCommandError(error));
      return;
    }
    if (searching) {
      this.mail.patchSearchResults(entry.latest.id, action);
    }
    this.mail.refresh();
    this.changes.reload();
    if (next) {
      this.advanceTo(next.entry);
    }
  }

  async retry(id: string): Promise<void> {
    await this.run(() => this.api.retryMailChange(id));
  }

  /** Verwirft eine Änderung; die Mail zeigt danach wieder den Stand des Anbieters. */
  async discard(id: string): Promise<void> {
    await this.run(() => this.api.discardMailChange(id));
    this.mail.refresh();
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  /** Nach dem Wegräumen einer Mail: die Nachbarzeile öffnen oder nichts. */
  private advanceTo(entry: MailListEntry | null): void {
    if (entry && !entry.draft) {
      this.open(entry.key);
    } else {
      this.mail.selectedKey.set(null);
    }
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      this.errorState.set(toCommandError(error));
    } finally {
      this.changes.reload();
    }
  }
}

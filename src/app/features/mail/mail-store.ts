import {
  DestroyRef,
  Service,
  computed,
  inject,
  linkedSignal,
  resource,
  signal,
} from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { FolderSummary, MailApi, SyncSummary } from "./mail-api";

/** So viele Mails lädt die Liste eines Ordners aus der Datenbank. */
export const FOLDER_MESSAGE_LIMIT = 2000;

/** Ereignisse des Abrufs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands`. */
export const MAIL_SYNCED_EVENT = "mail-synced";
export const MAIL_SYNC_FAILED_EVENT = "mail-sync-failed";

/** Ordner, Mails und Abgleich für die Mailansicht. */
@Service()
export class MailStore {
  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);

  readonly folders = resource({
    params: () => this.session.account()?.id,
    loader: () => this.api.mailFolders(),
  });

  private readonly folderList = computed(() =>
    this.folders.hasValue() ? this.folders.value() : [],
  );

  /** Gewählter Ordner; bleibt nach dem Neuladen erhalten, sonst der Posteingang. */
  readonly selectedFolderId = linkedSignal<FolderSummary[], string | null>({
    source: this.folderList,
    computation: (folders, previous) => {
      const kept = previous?.value;
      if (kept && folders.some((f) => f.id === kept)) {
        return kept;
      }
      return folders.find((f) => f.role === "inbox")?.id ?? folders[0]?.id ?? null;
    },
  });

  readonly selectedFolder = computed(
    () => this.folderList().find((f) => f.id === this.selectedFolderId()) ?? null,
  );

  readonly messages = resource({
    params: () => {
      const folderId = this.selectedFolderId();
      return this.session.account() && folderId ? { folderId } : undefined;
    },
    loader: ({ params }) =>
      this.api.folderMessages(params.folderId, FOLDER_MESSAGE_LIMIT),
  });

  /** Gewählte Mail; ein Ordnerwechsel hebt die Auswahl auf. */
  readonly selectedMessageId = linkedSignal<string | null, string | null>({
    source: this.selectedFolderId,
    computation: () => null,
  });

  readonly selectedMessage = computed(() => {
    const id = this.selectedMessageId();
    if (!id || !this.messages.hasValue()) {
      return null;
    }
    return this.messages.value().find((m) => m.id === id) ?? null;
  });

  /** Empfänger und Text der gewählten Mail; offline nur, wenn schon gespeichert. */
  readonly detail = resource({
    params: () => {
      const messageId = this.selectedMessageId();
      return this.session.account() && messageId ? { messageId } : undefined;
    },
    loader: ({ params }) => this.api.messageDetail(params.messageId),
  });

  /** Warum der Text fehlt, als `CommandError` des Rust-Kommandos. */
  readonly detailError = computed(() => {
    const error = this.detail.error();
    if (!error) {
      return null;
    }
    // `resource` verpackt Ablehnungen, die kein `Error` sind, in `cause`.
    return toCommandError("cause" in error && error.cause ? error.cause : error);
  });

  private readonly pending = signal(0);
  /** Ein Abgleich läuft. */
  readonly syncing = computed(() => this.pending() > 0);

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  /** Ergebnis des letzten vollständigen Abrufs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, SyncSummary | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  constructor() {
    const listeners = [
      listen<SyncSummary>(MAIL_SYNCED_EVENT, (event) => this.onBackgroundSync(event.payload)),
      listen<CommandError>(MAIL_SYNC_FAILED_EVENT, (event) =>
        this.onBackgroundSyncFailed(event.payload),
      ),
    ];
    inject(DestroyRef).onDestroy(() => {
      for (const listener of listeners) {
        void listener.then((unlisten) => unlisten()).catch(() => undefined);
      }
    });
  }

  /** Ordnerliste und Posteingang abgleichen, dazu den gewählten Ordner. */
  async syncAll(): Promise<void> {
    await this.run(async () => {
      this.lastSync.set(await this.api.syncMail());
      this.folders.reload();
      const folder = this.selectedFolder();
      if (folder && folder.role !== "inbox") {
        await this.api.syncFolder(folder.id);
      }
      this.messages.reload();
    });
  }

  /** Zeigt sofort den lokalen Stand des Ordners und gleicht ihn dann ab. */
  async selectFolder(folderId: string): Promise<void> {
    this.selectedFolderId.set(folderId);
    await this.run(async () => {
      if ((await this.api.syncFolder(folderId)) > 0) {
        this.messages.reload();
      }
    });
  }

  selectMessage(messageId: string): void {
    this.selectedMessageId.set(messageId);
  }

  /** Öffnet einen Link aus einer Mail im Systembrowser. */
  async openLink(url: string): Promise<void> {
    try {
      await this.api.openLink(url);
    } catch (error) {
      this.errorState.set(toCommandError(error));
    }
  }

  /** Neue Mails aus dem Abruf im Hintergrund erscheinen ohne Zutun. */
  private onBackgroundSync(summary: SyncSummary): void {
    this.lastSync.set(summary);
    if (summary.foldersChanged > 0 || summary.messagesChanged > 0) {
      this.folders.reload();
      this.messages.reload();
    }
  }

  /**
   * Nur eine abgelaufene Anmeldung wird gemeldet. Netzfehler im Hintergrund
   * bleiben still, sonst erschiene offline jede Minute eine Meldung.
   */
  private onBackgroundSyncFailed(error: CommandError): void {
    if (error.kind === "reauthRequired") {
      this.errorState.set(error);
    }
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private async run(action: () => Promise<void>): Promise<void> {
    this.pending.update((n) => n + 1);
    this.errorState.set(null);
    try {
      await action();
    } catch (error) {
      this.errorState.set(toCommandError(error));
    } finally {
      this.pending.update((n) => n - 1);
    }
  }
}

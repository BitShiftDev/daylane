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
import {
  ConversationSummary,
  FolderSummary,
  MailApi,
  MessageSummary,
  SyncSummary,
} from "./mail-api";

/** So viele Zeilen lädt die Liste eines Ordners aus der Datenbank. */
export const FOLDER_MESSAGE_LIMIT = 2000;

/** Ereignisse des Abrufs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands`. */
export const MAIL_SYNCED_EVENT = "mail-synced";
export const MAIL_SYNC_FAILED_EVENT = "mail-sync-failed";

/** Ob die Liste nach Konversationen gruppiert; gemerkt im `localStorage`. */
export const THREADED_STORAGE_KEY = "daylane.mail.threaded";

/** Eine Zeile der Mailliste: eine Konversation oder, ungruppiert, eine einzelne Mail. */
export interface MailListEntry {
  /** Bleibt beim Neuladen gleich: Konversations-ID bzw. Mail-ID. */
  key: string;
  /** Neueste Mail der Konversation in diesem Ordner, ungruppiert die Mail selbst. */
  latest: MessageSummary;
  messageCount: number;
  unreadCount: number;
  hasAttachments: boolean;
  isFlagged: boolean;
}

function conversationEntry(c: ConversationSummary): MailListEntry {
  return {
    key: c.latest.conversationId ?? `#${c.latest.id}`,
    latest: c.latest,
    messageCount: c.messageCount,
    unreadCount: c.unreadCount,
    hasAttachments: c.hasAttachments,
    isFlagged: c.isFlagged,
  };
}

function messageEntry(m: MessageSummary): MailListEntry {
  return {
    key: m.id,
    latest: m,
    messageCount: 1,
    unreadCount: m.isRead ? 0 : 1,
    hasAttachments: m.hasAttachments,
    isFlagged: m.isFlagged,
  };
}

interface ThreadParams {
  folderId: string;
  messageId: string;
  messageCount: number;
  /** Nur eine Mail: Der Verlauf ist die Zeile selbst, ohne Abfrage. */
  single: MessageSummary | null;
}

/** Gleich, solange dieselbe Mail mit derselben Zahl an Mails die Zeile bildet. */
function sameThread(a: ThreadParams | undefined, b: ThreadParams | undefined): boolean {
  return (
    a?.folderId === b?.folderId &&
    a?.messageId === b?.messageId &&
    a?.messageCount === b?.messageCount &&
    !a?.single === !b?.single
  );
}

/** Ordner, Mails, Konversationen und Abgleich für die Mailansicht. */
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

  private readonly threadedState = signal(readThreaded());
  /** Liste nach Konversationen gruppiert (Standard) oder jede Mail einzeln. */
  readonly threaded = this.threadedState.asReadonly();

  /** Zeilen der Mailliste des gewählten Ordners. */
  readonly entries = resource({
    params: () => {
      const folderId = this.selectedFolderId();
      return this.session.account() && folderId
        ? { folderId, threaded: this.threaded() }
        : undefined;
    },
    loader: async ({ params }) =>
      params.threaded
        ? (await this.api.folderConversations(params.folderId, FOLDER_MESSAGE_LIMIT)).map(
            conversationEntry,
          )
        : (await this.api.folderMessages(params.folderId, FOLDER_MESSAGE_LIMIT)).map(
            messageEntry,
          ),
  });

  /** Gewählte Zeile; ein Ordnerwechsel oder Umschalten der Gruppierung hebt sie auf. */
  readonly selectedKey = linkedSignal<unknown, string | null>({
    source: () => [this.selectedFolderId(), this.threaded()],
    computation: () => null,
  });

  readonly selectedEntry = computed(() => {
    const key = this.selectedKey();
    if (!key || !this.entries.hasValue()) {
      return null;
    }
    return this.entries.value().find((e) => e.key === key) ?? null;
  });

  private readonly threadParams = computed<ThreadParams | undefined>(
    () => {
      const entry = this.selectedEntry();
      const folderId = this.selectedFolderId();
      if (!this.session.account() || !entry || !folderId) {
        return undefined;
      }
      return {
        folderId,
        messageId: entry.latest.id,
        messageCount: entry.messageCount,
        single: entry.messageCount <= 1 ? entry.latest : null,
      };
    },
    { equal: sameThread },
  );

  /** Mails der gewählten Konversation, älteste zuerst. */
  readonly thread = resource({
    params: () => this.threadParams(),
    loader: async ({ params }) =>
      params.single
        ? [params.single]
        : this.api.conversationMessages(params.folderId, params.messageId),
  });

  /**
   * Verlauf für den Lesebereich. Kommt eine Mail hinzu, bleibt der bisherige
   * Verlauf stehen, bis der neue geladen ist, statt kurz zu verschwinden.
   */
  readonly threadMessages = linkedSignal<
    { key: string | null; messages: MessageSummary[] | null },
    MessageSummary[] | null
  >({
    source: () => ({
      key: this.selectedKey(),
      messages: this.thread.hasValue() ? this.thread.value() : null,
    }),
    computation: (current, previous) =>
      current.messages ?? (previous?.source.key === current.key ? previous.value : null),
  });

  /** Warum der Verlauf fehlt, als `CommandError` des Rust-Kommandos. */
  readonly threadError = computed(() => resourceError(this.thread.error()));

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

  /**
   * Ordnerliste, Posteingang und Gesendete abgleichen, dazu den gewählten
   * Ordner, wenn er keiner von beiden ist.
   */
  async syncAll(): Promise<void> {
    await this.run(async () => {
      this.lastSync.set(await this.api.syncMail());
      this.folders.reload();
      const folder = this.selectedFolder();
      if (folder && folder.role !== "inbox" && folder.role !== "sentitems") {
        await this.api.syncFolder(folder.id);
      }
      this.reloadMail();
    });
  }

  /** Zeigt sofort den lokalen Stand des Ordners und gleicht ihn dann ab. */
  async selectFolder(folderId: string): Promise<void> {
    this.selectedFolderId.set(folderId);
    await this.run(async () => {
      if ((await this.api.syncFolder(folderId)) > 0) {
        this.reloadMail();
      }
    });
  }

  /** Wählt eine Zeile der Mailliste über ihren `key`. */
  selectEntry(key: string): void {
    this.selectedKey.set(key);
  }

  /** Gruppiert die Liste nach Konversationen oder zeigt jede Mail einzeln. */
  setThreaded(threaded: boolean): void {
    this.threadedState.set(threaded);
    try {
      localStorage.setItem(THREADED_STORAGE_KEY, String(threaded));
    } catch {
      // Ohne Speicher gilt die Wahl nur bis zum Neustart.
    }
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
      this.reloadMail();
    }
  }

  /** Liste und Verlauf neu lesen; beide behalten bis dahin ihren Stand. */
  private reloadMail(): void {
    this.entries.reload();
    this.thread.reload();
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

function readThreaded(): boolean {
  try {
    return localStorage.getItem(THREADED_STORAGE_KEY) !== "false";
  } catch {
    return true;
  }
}

/** Fehler einer `resource` als `CommandError`; `resource` verpackt Ablehnungen in `cause`. */
export function resourceError(error: Error | undefined): CommandError | null {
  if (!error) {
    return null;
  }
  return toCommandError("cause" in error && error.cause ? error.cause : error);
}

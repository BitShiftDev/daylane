import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { onAccountEvent, onAnyAccountEvent } from "../account/account-events";
import { AccountErrors, PerAccount } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { SyncProblems } from "../account/sync-problems";
import { SettingsStore } from "../settings/settings-store";
import { ComposeStore } from "./compose-store";
import {
  ConversationSummary,
  DraftItem,
  FolderSummary,
  MailAction,
  MailApi,
  MessageSummary,
  SyncSummary,
} from "./mail-api";
import { OutboxStore } from "./outbox-store";

/** So viele Zeilen lädt die Liste eines Ordners zuerst und mit jedem Nachladen mehr. */
export const FOLDER_MESSAGE_STEP = 2000;

/** Ereignisse des Abrufs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands`. */
export const MAIL_SYNCED_EVENT = "mail-synced";
export const MAIL_SYNC_FAILED_EVENT = "mail-sync-failed";
/** Eigene Änderungen an Mails haben sich verändert; Spiegel von `MAIL_CHANGES_EVENT`. */
export const MAIL_CHANGES_EVENT = "mail-changes";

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
  /** Ein Entwurf: Anklicken öffnet ihn im Formular statt im Lesebereich. */
  draft?: { outboxId: string } | { messageId: string };
}

/** Wartezeit nach der letzten Eingabe, bevor gesucht wird. */
export const SEARCH_DELAY_MS = 300;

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

/** Zeile für einen lokalen Entwurf; der Absender steht für die Empfänger. */
function localDraftEntry(d: DraftItem, folderId: string): MailListEntry {
  const to = d.to.map((r) => r.name || r.address).filter(Boolean).join(", ");
  return {
    key: `draft:${d.id}`,
    latest: {
      id: `draft:${d.id}`,
      folderId,
      conversationId: null,
      subject: d.subject || null,
      fromName: to ? `An: ${to}` : "Noch ohne Empfänger",
      fromAddress: null,
      receivedAt: d.updatedAt,
      isRead: true,
      hasAttachments: d.hasAttachments,
      isFlagged: false,
      preview: d.lastError ? `Nicht beim Anbieter gespeichert: ${d.lastError}` : d.preview,
      categories: [],
      fromPerson: true,
    },
    messageCount: 1,
    unreadCount: 0,
    hasAttachments: d.hasAttachments,
    isFlagged: false,
    draft: { outboxId: d.id },
  };
}

/**
 * Entwurfsordner: lokale Entwürfe zuerst, dann die beim Anbieter. Hat ein
 * lokaler Entwurf schon sein Gegenstück beim Anbieter, steht er nur einmal da.
 */
export function mergeDrafts(
  local: DraftItem[],
  remote: MessageSummary[],
  folderId: string,
): MailListEntry[] {
  const uploaded = new Set(local.map((d) => d.remoteDraftId).filter(Boolean));
  return [
    ...local.map((d) => localDraftEntry(d, folderId)),
    ...remote
      .filter((m) => !uploaded.has(m.id))
      .map((m) => ({ ...messageEntry(m), draft: { messageId: m.id } })),
  ];
}

interface ThreadParams {
  accountId: string;
  folderId: string;
  messageId: string;
  messageCount: number;
  /** Nur eine Mail: Der Verlauf ist die Zeile selbst, ohne Abfrage. */
  single: MessageSummary | null;
}

/** Gleich, solange dieselbe Mail mit derselben Zahl an Mails die Zeile bildet. */
function sameThread(a: ThreadParams | undefined, b: ThreadParams | undefined): boolean {
  return (
    a?.accountId === b?.accountId &&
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
  private readonly compose = inject(ComposeStore);
  private readonly outbox = inject(OutboxStore);
  private readonly problems = inject(SyncProblems);
  private readonly settings = inject(SettingsStore);

  readonly folders = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.mailFolders(accountId),
  });

  private readonly folderList = computed(() =>
    this.folders.hasValue() ? this.folders.value() : [],
  );

  /** Gewählter Ordner; bleibt nach dem Neuladen erhalten, sonst der Posteingang. */
  readonly selectedFolderId = linkedSignal<
    { accountId: string | undefined; folders: FolderSummary[] },
    string | null
  >({
    source: () => ({ accountId: this.session.account()?.id, folders: this.folderList() }),
    computation: ({ accountId, folders }, previous) => {
      const kept = previous && previous.source.accountId === accountId ? previous.value : null;
      if (kept && folders.some((f) => f.id === kept)) {
        return kept;
      }
      return folders.find((f) => f.role === "inbox")?.id ?? folders[0]?.id ?? null;
    },
  });

  readonly selectedFolder = computed(
    () => this.folderList().find((f) => f.id === this.selectedFolderId()) ?? null,
  );

  /** Liste nach Konversationen gruppiert (Standard) oder jede Mail einzeln; aus den Einstellungen. */
  readonly threaded = computed(() => this.settings.settings().mail.threaded);

  /** Der Entwurfsordner ist gewählt; er zeigt jede Mail einzeln und die lokalen Entwürfe. */
  readonly inDrafts = computed(() => this.selectedFolder()?.role === "drafts");

  /** So viele Zeilen liest die Liste; wächst mit `loadMore`, bis Ordner oder Gruppierung wechseln. */
  private readonly limit = linkedSignal<unknown, number>({
    source: () => [this.session.account()?.id, this.selectedFolderId(), this.threaded()],
    computation: () => FOLDER_MESSAGE_STEP,
  });
  /** Der letzte Lesevorgang schöpfte `limit` aus. */
  private readonly full = signal(false);
  /** Der Ordner hat ältere Mails, die `loadMore` nachlädt. */
  readonly hasMore = computed(
    () => !this.searching() && this.entries.hasValue() && this.full(),
  );

  /** Zeilen der Mailliste des gewählten Ordners. */
  readonly entries = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const folderId = this.selectedFolderId();
      if (!accountId || !folderId) {
        return undefined;
      }
      return this.inDrafts()
        ? { accountId, folderId, threaded: false, drafts: this.compose.draftsChanged() }
        : { accountId, folderId, threaded: this.threaded(), drafts: null };
    },
    loader: async ({ params, abortSignal }) => {
      const { accountId, folderId } = params;
      const limit = this.limit();
      const note = <T>(rows: T[]): T[] => {
        if (!abortSignal.aborted) {
          this.full.set(rows.length >= limit);
        }
        return rows;
      };
      if (params.drafts !== null) {
        const [local, remote] = await Promise.all([
          this.api.drafts(accountId),
          this.api.folderMessages(accountId, folderId, limit).then(note),
        ]);
        const discarded = this.compose.discardedId();
        return mergeDrafts(local, remote, folderId).filter((e) => e.key !== `draft:${discarded}`);
      }
      return params.threaded
        ? note(await this.api.folderConversations(accountId, folderId, limit)).map(
            conversationEntry,
          )
        : note(await this.api.folderMessages(accountId, folderId, limit)).map(messageEntry);
    },
  });

  /** Ein Kontowechsel beendet die Suche. */
  private readonly searchInput = linkedSignal({
    source: () => this.session.account()?.id,
    computation: () => "",
  });
  /** Eingabe im Suchfeld, sofort. */
  readonly searchText = this.searchInput.asReadonly();
  private readonly searchQuery = linkedSignal({
    source: () => this.session.account()?.id,
    computation: () => "",
  });
  /** Suchbegriff nach kurzer Pause; leer, solange nicht gesucht wird. */
  readonly query = this.searchQuery.asReadonly();
  readonly searching = computed(() => this.searchQuery().trim().length > 0);
  private searchTimer: ReturnType<typeof setTimeout> | undefined;

  private readonly searchParams = computed(
    () => {
      const accountId = this.session.account()?.id;
      return accountId && this.searching() ? { accountId, query: this.searchQuery() } : undefined;
    },
    { equal: (a, b) => a?.accountId === b?.accountId && a?.query === b?.query },
  );

  /** Treffer aus der lokalen Datenbank; sofort da, auch offline. */
  private readonly localResults = resource({
    params: () => this.searchParams(),
    loader: ({ params }) => this.api.searchMessages(params.accountId, params.query, false),
  });

  /** Treffer samt Suche beim Anbieter; ersetzen die lokalen, sobald sie da sind. */
  private readonly serverResults = resource({
    params: () => this.searchParams(),
    loader: ({ params }) => this.api.searchMessages(params.accountId, params.query, true),
  });

  /** Stand der Suche für die Kopfzeile der Liste. */
  readonly searchStatus = computed(() => {
    if (!this.searching()) {
      return null;
    }
    if (this.serverResults.isLoading()) {
      return { done: false, serverError: null };
    }
    return { done: true, serverError: resourceError(this.serverResults.error()) };
  });

  /** Zeilen der Liste: Suchtreffer oder die Mails des Ordners. */
  readonly listEntries = computed<MailListEntry[] | null>(() => {
    if (this.searching()) {
      const results = this.serverResults.hasValue()
        ? this.serverResults.value()
        : this.localResults.hasValue()
          ? this.localResults.value()
          : null;
      return results?.map(messageEntry) ?? null;
    }
    const entries = this.entries.hasValue() ? this.entries.value() : null;
    // Beim Anbieter ist eine Mail bis zum Senden noch ein Entwurf; hier steht sie im Postausgang.
    const leaving = new Set(this.outbox.list().map((item) => item.remoteDraftId));
    return leaving.size > 0 && this.inDrafts()
      ? (entries?.filter((e) => !leaving.has(e.latest.id)) ?? null)
      : entries;
  });

  private readonly place = () => [
    this.session.account()?.id,
    this.selectedFolderId(),
    this.threaded(),
    this.searchQuery(),
  ];

  /** Gewählte Zeile; Konto- und Ordnerwechsel, Gruppierung oder neue Suche heben sie auf. */
  readonly selectedKey = linkedSignal<unknown, string | null>({
    source: this.place,
    computation: () => null,
  });

  /**
   * Mehrfachauswahl (Strg- bzw. Umschalt+Klick): die gewählten Zeilen, solange
   * es mehr als eine ist; dann ist keine Zeile im Lesebereich offen. Leer,
   * solange nur `selectedKey` gilt. Hebt sich auf wie `selectedKey`.
   */
  readonly checkedKeys = linkedSignal<unknown, ReadonlySet<string>>({
    source: this.place,
    computation: () => new Set(),
  });

  /** Ausgangszeile für Umschalt+Klick: die zuletzt angeklickte. */
  private readonly anchorKey = linkedSignal<unknown, string | null>({
    source: this.place,
    computation: () => null,
  });

  /** Es sind mehrere Zeilen gewählt. */
  readonly multiSelection = computed(() => this.checkedKeys().size > 0);

  /** Gewählte Zeilen in der Reihenfolge der Liste: die Mehrfachauswahl oder die offene Zeile. */
  readonly selectedEntries = computed<MailListEntry[]>(() => {
    const checked = this.checkedKeys();
    if (checked.size === 0) {
      const entry = this.selectedEntry();
      return entry ? [entry] : [];
    }
    return (this.listEntries() ?? []).filter((e) => checked.has(e.key));
  });

  readonly selectedEntry = computed(() => {
    const key = this.selectedKey();
    const entries = this.listEntries();
    if (!key || !entries) {
      return null;
    }
    return entries.find((e) => e.key === key) ?? null;
  });

  /** Ordner, aus dessen Sicht der Verlauf gezeigt wird; bei Suchtreffern ihr eigener. */
  readonly threadFolderId = computed(() =>
    this.searching()
      ? (this.selectedEntry()?.latest.folderId ?? null)
      : this.selectedFolderId(),
  );

  private readonly threadParams = computed<ThreadParams | undefined>(
    () => {
      const accountId = this.session.account()?.id;
      const entry = this.selectedEntry();
      const folderId = this.threadFolderId();
      if (!accountId || !entry || !folderId || entry.draft) {
        return undefined;
      }
      return {
        accountId,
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
        : this.api.conversationMessages(params.accountId, params.folderId, params.messageId),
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

  /** Dasselbe als Satz für den Lesebereich. */
  readonly threadProblem = computed(() => {
    const error = this.threadError();
    if (!error) {
      return null;
    }
    return error.kind === "notFound" ? "Diese Mail gibt es nicht mehr." : describeError(error);
  });

  private readonly revisionState = signal(0);
  /** Zählt, wie oft Liste und Verlauf neu gelesen wurden; wer mehr zu Mails anzeigt, liest dann mit. */
  readonly revision = this.revisionState.asReadonly();

  private readonly pending = new PerAccount(0);
  /** Ein Abgleich des gezeigten Kontos läuft. */
  readonly syncing = computed(() => this.pending.shown() > 0);

  private readonly errors = new AccountErrors();
  readonly error = this.errors.shown;

  /** Ergebnis des letzten vollständigen Abrufs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, SyncSummary | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  constructor() {
    onAccountEvent<SyncSummary>(MAIL_SYNCED_EVENT, (summary) => this.onBackgroundSync(summary));
    onAnyAccountEvent(MAIL_SYNCED_EVENT, (_, accountId) => this.errors.noteSynced(accountId));
    onAnyAccountEvent<CommandError>(MAIL_SYNC_FAILED_EVENT, (error, accountId) =>
      this.errors.noteSyncFailed(accountId, error),
    );
    // Angenommene Änderungen bringen den Stand des Anbieters, verworfene den alten.
    onAccountEvent(MAIL_CHANGES_EVENT, () => this.refresh());
  }

  /** Lädt ältere Mails des Ordners dazu; die Liste behält bis dahin ihren Stand. */
  loadMore(): void {
    if (this.hasMore() && !this.entries.isLoading()) {
      this.limit.update((n) => n + FOLDER_MESSAGE_STEP);
      this.entries.reload();
    }
  }

  /**
   * Ordnerliste, Posteingang und Gesendete abgleichen, dazu den gewählten
   * Ordner, wenn er keiner von beiden ist.
   */
  async syncAll(): Promise<void> {
    await this.run(async (accountId) => {
      const summary = await this.api.syncMail(accountId);
      this.problems.noteSynced(accountId);
      if (!this.session.shows(accountId)) {
        return;
      }
      this.lastSync.set(summary);
      this.folders.reload();
      const folder = this.selectedFolder();
      if (folder && folder.role !== "inbox" && folder.role !== "sentitems") {
        await this.api.syncFolder(accountId, folder.id);
      }
      this.reloadMail();
    });
  }

  /** Zeigt sofort den lokalen Stand des Ordners und gleicht ihn dann ab; beendet eine Suche. */
  async selectFolder(folderId: string): Promise<void> {
    this.clearSearch();
    this.selectedFolderId.set(folderId);
    await this.run(async (accountId) => {
      if ((await this.api.syncFolder(accountId, folderId)) > 0) {
        this.reloadMail();
      }
    });
  }

  /**
   * Wählt eine Zeile der Mailliste über ihren `key` und hebt eine
   * Mehrfachauswahl auf; ein Entwurf öffnet sich im Formular.
   */
  selectEntry(key: string): void {
    this.checkedKeys.set(new Set());
    this.anchorKey.set(key);
    const entry = this.listEntries()?.find((e) => e.key === key);
    const draft = entry?.draft;
    if (draft) {
      void ("outboxId" in draft
        ? this.compose.openDraft(draft.outboxId)
        : this.compose.adoptDraft(draft.messageId));
      return;
    }
    this.compose.close();
    this.selectedKey.set(key);
  }

  /**
   * Öffnet eine Mail aus einer Benachrichtigung: beendet die Suche, wählt
   * ihren Ordner und ihre Zeile (in Konversationen die ihrer Konversation)
   * und liest die Liste neu, damit die gerade abgeglichene Mail darin steht.
   */
  openMessage(folderId: string, messageId: string, conversationId: string | null): void {
    this.compose.close();
    this.openFolder(folderId);
    const key = this.threaded() ? (conversationId ?? `#${messageId}`) : messageId;
    // Erst die geänderte Quelle auswerten lassen; sonst höbe sie die Wahl gleich wieder auf.
    this.selectedKey();
    this.selectedKey.set(key);
    this.checkedKeys();
    this.checkedKeys.set(new Set());
  }

  /**
   * Gewählte Zeilen, wenn eine weitere dazukommt oder herausfällt: bisher
   * gewählte (oder die offene) mit bzw. ohne `key`. `key` wird Ausgangszeile
   * für Umschalt+Klick.
   */
  toggledSelection(key: string): string[] {
    const checked = this.checkedKeys();
    const open = this.selectedKey();
    const keys = new Set(checked.size > 0 ? checked : open ? [open] : []);
    if (!keys.delete(key)) {
      keys.add(key);
    }
    this.anchorKey.set(key);
    return this.inListOrder(keys);
  }

  /**
   * Zeilen von der Ausgangszeile (zuletzt angeklickt, sonst die offene) bis
   * `key`. Ohne Ausgangszeile nur `key`.
   */
  rangeTo(key: string): string[] {
    const keys = (this.listEntries() ?? []).map((e) => e.key);
    const to = keys.indexOf(key);
    const from = keys.indexOf(this.anchorKey() ?? this.selectedKey() ?? key);
    if (to === -1) {
      return [];
    }
    if (from === -1) {
      return [key];
    }
    return keys.slice(Math.min(from, to), Math.max(from, to) + 1);
  }

  /** Alle Zeilen der Liste. */
  allKeys(): string[] {
    return (this.listEntries() ?? []).map((e) => e.key);
  }

  /**
   * Setzt die Mehrfachauswahl; der Lesebereich zeigt dann nur die
   * Aktionen. Ein offenes Formular schließt sich (der Entwurf bleibt).
   */
  selectMany(keys: readonly string[]): void {
    this.compose.close();
    this.selectedKey.set(null);
    this.checkedKeys.set(new Set(keys));
  }

  clearSelection(): void {
    this.selectedKey.set(null);
    this.checkedKeys.set(new Set());
  }

  private inListOrder(keys: ReadonlySet<string>): string[] {
    return this.allKeys().filter((k) => keys.has(k));
  }

  /** Zeigt einen Ordner aus einer Sammelmeldung, ohne Suche und neu gelesen. */
  openFolder(folderId: string): void {
    this.clearSearch();
    this.selectedFolderId.set(folderId);
    this.refresh();
  }

  /** Sucht nach kurzer Pause; ein leerer Begriff beendet die Suche sofort. */
  search(text: string): void {
    this.searchInput.set(text);
    clearTimeout(this.searchTimer);
    if (!text.trim()) {
      this.searchQuery.set("");
      return;
    }
    const accountId = this.session.account()?.id;
    this.searchTimer = setTimeout(() => {
      if (accountId === this.session.account()?.id) {
        this.searchQuery.set(text.trim());
      }
    }, SEARCH_DELAY_MS);
  }

  /** Sucht ohne Pause, etwa nach „Alle Treffer anzeigen“. */
  searchNow(text: string): void {
    this.search(text);
    clearTimeout(this.searchTimer);
    this.searchQuery.set(text.trim());
  }

  /** Zeigt die Suche nach `text` mit dem Treffer `messageId` offen. */
  showHit(text: string, messageId: string): void {
    this.compose.close();
    this.searchNow(text);
    // Wie in `openMessage`: erst die geänderte Quelle auswerten lassen.
    this.selectedKey();
    this.selectedKey.set(messageId);
  }

  /** Fragt den Anbieter noch einmal; bis dahin bleiben die Treffer stehen. */
  repeatSearch(): void {
    if (this.searching()) {
      this.serverResults.reload();
    }
  }

  clearSearch(): void {
    this.search("");
  }

  /** Gruppiert die Liste nach Konversationen oder zeigt jede Mail einzeln. */
  setThreaded(threaded: boolean): void {
    this.settings.update("mail", { threaded });
  }

  /** Öffnet einen Link aus einer Mail im Systembrowser. */
  async openLink(url: string): Promise<void> {
    try {
      await this.api.openLink(url);
    } catch (error) {
      this.errors.setShown(toCommandError(error));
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

  /** Ordner, Liste und Verlauf neu lesen, etwa nach einer Mail-Aktion. */
  refresh(): void {
    this.folders.reload();
    this.reloadMail();
  }

  /**
   * Nachrücker für weggeräumte Zeilen `keys`: die erste übrige nach der
   * obersten von ihnen, sonst die letzte davor; `null`, wenn keine bleibt.
   */
  neighbourOutside(keys: ReadonlySet<string>): MailListEntry | null {
    const entries = this.listEntries() ?? [];
    const first = entries.findIndex((e) => keys.has(e.key));
    if (first === -1) {
      return null;
    }
    const remains = (e: MailListEntry) => !keys.has(e.key);
    return (
      entries.slice(first).find(remains) ??
      entries
        .slice(0, first)
        .reverse()
        .find(remains) ??
      null
    );
  }

  /**
   * Übernimmt eine Aktion in die Treffer der Suche beim Anbieter, die sonst
   * bis zur nächsten Suche ihren alten Stand zeigten. Verschobene und
   * gelöschte Mails verschwinden aus den Treffern.
   */
  patchSearchResults(messageId: string, action: MailAction): void {
    if (!this.serverResults.hasValue()) {
      return;
    }
    this.serverResults.value.update((results) =>
      results.flatMap((m) => {
        if (m.id !== messageId) {
          return [m];
        }
        switch (action.action) {
          case "markRead":
          case "markUnread":
            return [{ ...m, isRead: action.action === "markRead" }];
          case "flag":
          case "unflag":
            return [{ ...m, isFlagged: action.action === "flag" }];
          default:
            return [];
        }
      }),
    );
  }

  /** Liste und Verlauf neu lesen; beide behalten bis dahin ihren Stand. */
  private reloadMail(): void {
    this.revisionState.update((n) => n + 1);
    this.entries.reload();
    this.thread.reload();
    if (this.searching()) {
      this.localResults.reload();
    }
  }

  dismissError(): void {
    this.errors.setShown();
  }

  private async run(action: (accountId: string) => Promise<void>): Promise<void> {
    const shown = this.session.account()?.id;
    this.pending.update(shown, (n) => n + 1);
    await this.errors.attempt(action);
    this.pending.update(shown, (n) => n - 1);
  }
}

/** Fehler einer `resource` als `CommandError`; `resource` verpackt Ablehnungen in `cause`. */
export function resourceError(error: Error | undefined): CommandError | null {
  if (!error) {
    return null;
  }
  return toCommandError("cause" in error && error.cause ? error.cause : error);
}

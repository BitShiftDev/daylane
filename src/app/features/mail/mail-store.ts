import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { texts } from "../../texts/texts";
import { onAccountEvent, onAnyAccountEvent } from "../account/account-events";
import { Owned, OwnedId, groupBy, loadOwned } from "../account/owned";
import { AccountErrors, PerAccount } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { SyncProblems } from "../account/sync-problems";
import { SettingsStore } from "../settings/settings-store";
import { ComposeStore } from "./compose-store";
import {
  ConversationSummary,
  DraftItem,
  FolderRole,
  FolderSummary,
  MailAction,
  MailApi,
  MessageSummary,
  SyncSummary,
} from "./mail-api";
import { MailLabel, MailLabelStore } from "./mail-label-store";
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
  /** IDs der Labels für diese Zeile, bei einer Konversation die aller ihrer Mails. */
  labels: readonly string[];
  /** Ordner der Mails, denen Verschieben, Archivieren und Löschen gelten (`ConversationSummary`). */
  folderIds: readonly string[];
  /** Ein Entwurf: Anklicken öffnet ihn im Formular statt im Lesebereich. */
  draft?: { outboxId: string } | { messageId: string };
}

/** Ein Ordner und das Konto, zu dem er gehört. */
export type OwnedFolder = FolderSummary & Owned;

/** Der gemeinsame Posteingang unter „Alle Konten“; seine Mails liegen in denen der Konten. */
const JOINT_INBOX = "alle-posteingang";

/** So viele Treffer zeigt eine Suche höchstens; Spiegel von `SEARCH_LIMIT` in Rust. */
const SEARCH_LIMIT = 200;

/** Treffer samt Suche beim Anbieter. */
interface ServerResults {
  messages: MessageSummary[];
  /** Hier ging es beim Anbieter nicht; seine Treffer sind die lokalen. */
  failed: { accountId: string; error: CommandError } | null;
}

/** Wartezeit nach der letzten Eingabe, bevor gesucht wird. */
export const SEARCH_DELAY_MS = 300;

/** Schlüssel der Zeile einer Konversation in ihrem Konto. */
function conversationKey({ id, conversationId }: Pick<MessageSummary, "id" | "conversationId">) {
  return conversationId ?? `#${id}`;
}

function conversationEntry(c: ConversationSummary): MailListEntry {
  return {
    key: conversationKey(c.latest),
    latest: c.latest,
    messageCount: c.messageCount,
    unreadCount: c.unreadCount,
    hasAttachments: c.hasAttachments,
    isFlagged: c.isFlagged,
    labels: c.labels,
    folderIds: c.folderIds,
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
    labels: m.labels,
    folderIds: [m.folderId],
  };
}

/** Der Entwurfsordner eines Kontos. */
type DraftPlace = Pick<MessageSummary, "accountId" | "folderId">;

/** Zeile für einen lokalen Entwurf; der Absender steht für die Empfänger. */
function localDraftEntry(d: DraftItem, { accountId, folderId }: DraftPlace): MailListEntry {
  const t = texts.mail.drafts;
  const to = d.to.map((r) => r.name || r.address).filter(Boolean).join(", ");
  return {
    key: `draft:${d.id}`,
    latest: {
      accountId,
      id: `draft:${d.id}`,
      folderId,
      conversationId: null,
      subject: d.subject || null,
      fromName: to ? t.to(to) : t.noRecipients,
      fromAddress: null,
      receivedAt: d.updatedAt,
      isRead: true,
      hasAttachments: d.hasAttachments,
      isFlagged: false,
      preview: d.lastError ? t.notUploaded(d.lastError) : d.preview,
      categories: [],
      labels: [],
      fromPerson: true,
    },
    messageCount: 1,
    unreadCount: 0,
    hasAttachments: d.hasAttachments,
    isFlagged: false,
    labels: [],
    folderIds: [folderId],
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
  place: DraftPlace,
): MailListEntry[] {
  const uploaded = new Set(local.map((d) => d.remoteDraftId).filter(Boolean));
  return [
    ...local.map((d) => localDraftEntry(d, place)),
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
  private readonly labels = inject(MailLabelStore);

  /** Ordner aller gezeigten Konten. */
  readonly folders = resource({
    params: () => this.session.shownIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.mailFolders(id)),
  });

  private readonly foldersByAccount = computed(() => {
    const folders: OwnedFolder[] = this.folders.hasValue() ? this.folders.value() : [];
    return new Map(groupBy(folders, (f) => f.accountId).map((own) => [own[0].accountId, own]));
  });

  /** Ordner eines gezeigten Kontos; leer, solange sie nicht geladen sind. */
  foldersOf(accountId: string | undefined): OwnedFolder[] {
    return this.foldersByAccount().get(accountId ?? "") ?? NO_FOLDERS;
  }

  /** Ordner der Konten, in denen `entries` liegen. */
  foldersFor(entries: readonly MailListEntry[]): OwnedFolder[] {
    return [...new Set(entries.map((e) => e.latest.accountId))].flatMap((id) => this.foldersOf(id));
  }

  /** Rolle des Ordners, in dem eine Mail liegt; `null` bei einem eigenen Ordner. */
  roleOf({ accountId, folderId }: MessageSummary): FolderRole | null {
    return this.foldersOf(accountId).find((f) => f.id === folderId)?.role ?? null;
  }

  /** Name des Ordners, in dem eine Mail liegt. */
  readonly folderName = ({ accountId, folderId }: MessageSummary): string | null =>
    this.foldersOf(accountId).find((f) => f.id === folderId)?.name ?? null;

  /** Ein Entwurf, an dem sich weiterschreiben lässt; sonst ist er eine Mail wie jede andere. */
  isDraft(message: MessageSummary): boolean {
    return this.roleOf(message) === "drafts" && this.session.allows("sends", message.accountId);
  }

  /**
   * Ein Entwurf, der sich nur löschen lässt, und das endgültig: Wo der Platz einer Mail aus ihren
   * Labels folgt, nimmt er keine an und kommt deshalb auch nicht in den Papierkorb.
   */
  readonly onlyDeletes = (message: MessageSummary): boolean =>
    this.session.allows("changesMail", message.accountId) &&
    this.isDraft(message) &&
    this.session.placesByLabel(message.accountId);

  /**
   * Ob sich an der Mail etwas ändern lässt. Entwürfe, an denen man nicht weiterschreiben kann oder
   * die sich nur löschen lassen (`onlyDeletes`), gehören nicht dazu.
   */
  readonly canChange = (message: MessageSummary): boolean =>
    this.session.allows("changesMail", message.accountId) &&
    (this.roleOf(message) !== "drafts" ||
      (this.isDraft(message) && !this.session.placesByLabel(message.accountId)));

  /**
   * Die Mail liegt schon dort, wohin „Archivieren“ sie legt. Folgt der Platz aus Labels, gilt
   * das auch für „Gesendet“.
   */
  isArchived(message: MessageSummary): boolean {
    const role = this.roleOf(message);
    return (
      role === "archive" || (role === "sentitems" && this.session.placesByLabel(message.accountId))
    );
  }

  /** Das Konto der Mail hat ein Archiv, und sie liegt noch nicht darin. */
  readonly canArchive = (message: MessageSummary): boolean =>
    this.canChange(message) &&
    !this.isArchived(message) &&
    this.foldersOf(message.accountId).some((f) => f.role === "archive");

  /** „Löschen“ verschiebt die Mail nur; in „Gelöschte Elemente“ wäre es endgültig. */
  readonly canTrash = (message: MessageSummary): boolean =>
    this.canChange(message) && this.roleOf(message) !== "deleteditems";

  /** Von keinem gezeigten Konto ist ein Ordner da, etwa bis zum Ende des ersten Abrufs. */
  readonly withoutFolders = computed(
    () => this.folders.hasValue() && this.folders.value().length === 0,
  );

  /** Ordner des Kontos, das für sich zu sehen ist oder unter „Alle Konten“ zuletzt für sich zu sehen war. */
  readonly folderList = computed(() => this.foldersOf(this.session.account()?.id));

  /** Labels desselben Kontos, auch in der Leiste ausgeblendete. */
  readonly labelList = computed(() => this.labels.of(this.session.account()?.id));

  /**
   * Was sich wählen lässt: Ordner und eigene Labels, unter „Alle Konten“ nur der gemeinsame
   * Posteingang. In `folderList` stehen Labels nicht, denn eine Mail liegt nie in einem.
   */
  private readonly choices = computed<FolderSummary[]>(() => {
    if (!this.session.joint()) {
      const folders = this.folderList();
      // Bis die Ordner da sind, soll eine Wahl noch nicht als verschwunden gelten.
      return folders.length > 0 ? [...folders, ...this.labelList().map(asFolder)] : folders;
    }
    const inboxes = [...this.foldersByAccount().values()].flatMap((folders) =>
      folders.filter((f) => f.role === "inbox"),
    );
    if (inboxes.length === 0) {
      return [];
    }
    return [
      {
        id: JOINT_INBOX,
        parentId: null,
        name: texts.mail.allInboxes,
        role: "inbox",
        unreadCount: inboxes.reduce((sum, f) => sum + f.unreadCount, 0),
        totalCount: inboxes.reduce((sum, f) => sum + f.totalCount, 0),
        olderMissing: inboxes.some((f) => f.olderMissing),
      },
    ];
  });

  /** Gewählter Ordner oder gewähltes Label; bleibt nach dem Neuladen erhalten, sonst der Posteingang. */
  readonly selectedFolderId = linkedSignal<
    { view: string | undefined; folders: FolderSummary[] },
    string | null
  >({
    source: () => ({ view: this.session.view(), folders: this.choices() }),
    computation: ({ view, folders }, previous) => {
      const kept = previous && previous.source.view === view ? previous.value : null;
      if (kept && folders.some((f) => f.id === kept)) {
        return kept;
      }
      return folders.find((f) => f.role === "inbox")?.id ?? folders[0]?.id ?? null;
    },
  });

  readonly selectedFolder = computed(
    () => this.choices().find((f) => f.id === this.selectedFolderId()) ?? null,
  );

  /** Statt eines Ordners ist ein Label gewählt. */
  readonly inLabel = computed(
    () =>
      !this.session.joint() && this.labelList().some((label) => label.id === this.selectedFolderId()),
  );

  /** Das Label, dessen Mails gerade in der Liste stehen. */
  readonly openLabelId = computed(() =>
    this.inLabel() && !this.searching() ? this.selectedFolderId() : null,
  );

  /** Liste nach Konversationen gruppiert (Standard) oder jede Mail einzeln; aus den Einstellungen. */
  readonly threaded = computed(() => this.settings.settings().mail.threaded);

  /**
   * Der Entwurfsordner ist gewählt; er zeigt jede Mail einzeln und die lokalen Entwürfe.
   * Wo man an Entwürfen nicht weiterschreiben kann, ist er ein Ordner wie jeder andere.
   */
  readonly inDrafts = computed(
    () => this.selectedFolder()?.role === "drafts" && this.session.allows("sends"),
  );

  /** Der gewählte Ordner ist ein Papierkorb, den nur der Anbieter leert. */
  readonly trashEmptiesItself = computed(
    () =>
      this.selectedFolder()?.role === "deleteditems" && !this.session.allows("deletesForever"),
  );

  /** So viele Zeilen liest die Liste; wächst mit `loadMore`, bis Ordner oder Gruppierung wechseln. */
  private readonly limit = linkedSignal<unknown, number>({
    source: () => [this.session.view(), this.selectedFolderId(), this.threaded()],
    computation: () => FOLDER_MESSAGE_STEP,
  });
  /** Der letzte Lesevorgang schöpfte `limit` aus. */
  private readonly full = signal(false);
  /** Der Ordner hat ältere Mails, die `loadMore` nachlädt. */
  readonly hasMore = computed(
    () => !this.searching() && this.entries.hasValue() && this.full(),
  );

  /** Alles, was schon da ist, steht in der Liste, und ältere Mails kommen noch nach. */
  readonly olderMissing = computed(
    () => !this.searching() && !this.hasMore() && this.selectedFolder()?.olderMissing === true,
  );

  /** Zeilen der Mailliste des gewählten Ordners. */
  readonly entries = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const folderId = this.selectedFolderId();
      if (!accountId || !folderId) {
        return undefined;
      }
      if (this.session.joint()) {
        return { joint: this.session.shownIds(), threaded: this.threaded() };
      }
      if (this.inLabel()) {
        return { accountId, labelId: folderId, threaded: this.threaded() };
      }
      return this.inDrafts()
        ? { accountId, folderId, threaded: false, drafts: this.compose.draftsChanged() }
        : { accountId, folderId, threaded: this.threaded(), drafts: null };
    },
    loader: async ({ params, abortSignal }) => {
      const limit = this.limit();
      const note = <T>(rows: T[]): T[] => {
        if (!abortSignal.aborted) {
          this.full.set(rows.length >= limit);
        }
        return rows;
      };
      if ("joint" in params) {
        const rows = params.threaded
          ? note(await this.api.jointConversations(limit)).map(conversationEntry)
          : note(await this.api.jointMessages(limit)).map(messageEntry);
        return rows.map((e) => this.inJointList(e));
      }
      if (params.labelId !== undefined) {
        const { accountId, labelId } = params;
        const rows = params.threaded
          ? note(await this.api.labelConversations(accountId, labelId, limit)).map(
              conversationEntry,
            )
          : note(await this.api.labelMessages(accountId, labelId, limit)).map(messageEntry);
        // Was über der Liste steht, muss nicht an jeder Zeile stehen.
        return rows.map((e) => ({ ...e, labels: e.labels.filter((id) => id !== labelId) }));
      }
      const { accountId, folderId } = params;
      if (params.drafts !== null) {
        const [local, remote] = await Promise.all([
          this.api.drafts(accountId),
          this.api.folderMessages(accountId, folderId, limit).then(note),
        ]);
        const discarded = this.compose.discardedId();
        return mergeDrafts(local, remote, { accountId, folderId }).filter(
          (e) => e.key !== `draft:${discarded}`,
        );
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
    source: () => this.session.view(),
    computation: () => "",
  });
  /** Eingabe im Suchfeld, sofort. */
  readonly searchText = this.searchInput.asReadonly();
  private readonly searchQuery = linkedSignal({
    source: () => this.session.view(),
    computation: () => "",
  });
  /** Suchbegriff nach kurzer Pause; leer, solange nicht gesucht wird. */
  readonly query = this.searchQuery.asReadonly();
  readonly searching = computed(() => this.searchQuery().trim().length > 0);
  private searchTimer: ReturnType<typeof setTimeout> | undefined;

  private readonly searchParams = computed(
    () => {
      const ids = this.session.shownIds();
      return ids.length > 0 && this.searching() ? { ids, query: this.searchQuery() } : undefined;
    },
    { equal: (a, b) => a?.ids === b?.ids && a?.query === b?.query },
  );

  /** Treffer aus der lokalen Datenbank; sofort da, auch offline. */
  private readonly localResults = resource({
    params: () => this.searchParams(),
    loader: async ({ params }) =>
      newestFirst(
        await Promise.all(
          params.ids.map((id) => this.api.searchMessages(id, params.query, false)),
        ),
      ),
  });

  /** Treffer samt Suche beim Anbieter; ersetzen die lokalen, sobald sie da sind. */
  private readonly serverResults = resource({
    params: () => this.searchParams(),
    loader: ({ params }) => this.searchServer(params.ids, params.query),
  });

  /** Stand der Suche für die Kopfzeile der Liste. */
  readonly searchStatus = computed(() => {
    if (!this.searching()) {
      return null;
    }
    if (this.serverResults.isLoading()) {
      return { done: false, serverError: null, failedIn: null };
    }
    const failed = this.serverResults.hasValue() ? this.serverResults.value().failed : null;
    return failed
      ? {
          done: true,
          serverError: failed.error,
          /** Nur in diesem Konto klappte die Suche beim Anbieter nicht. */
          failedIn: this.session.shownName(failed.accountId),
        }
      : { done: true, serverError: resourceError(this.serverResults.error()), failedIn: null };
  });

  /** Zeilen der Liste: Suchtreffer oder die Mails des Ordners. */
  readonly listEntries = computed<MailListEntry[] | null>(() => {
    if (this.searching()) {
      const results = this.serverResults.hasValue()
        ? this.serverResults.value().messages
        : this.localResults.hasValue()
          ? this.localResults.value()
          : null;
      return results?.map((m) => this.inJointList(messageEntry(m))) ?? null;
    }
    const entries = this.entries.hasValue() ? this.entries.value() : null;
    // Beim Anbieter ist eine Mail bis zum Senden noch ein Entwurf; hier steht sie im Postausgang.
    const leaving = new Set(this.outbox.list().map((item) => item.remoteDraftId));
    return leaving.size > 0 && this.inDrafts()
      ? (entries?.filter((e) => !leaving.has(e.latest.id)) ?? null)
      : entries;
  });

  private readonly place = () => [
    this.session.view(),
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

  /** Ordner, aus dessen Sicht der Verlauf gezeigt wird: der, in dem die Mail der Zeile liegt. */
  readonly threadFolderId = computed(
    () => this.selectedEntry()?.latest.folderId ?? this.selectedFolderId(),
  );

  /** Ordner des Kontos, zu dem der Verlauf gehört. */
  readonly threadFolders = computed(() => this.foldersOf(this.selectedEntry()?.latest.accountId));

  private readonly threadParams = computed<ThreadParams | undefined>(
    () => {
      const entry = this.selectedEntry();
      if (!entry || entry.draft) {
        return undefined;
      }
      return {
        accountId: entry.latest.accountId,
        folderId: entry.latest.folderId,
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
      messages: this.thread.hasValue() ? this.upToDate(this.thread.value()) : null,
    }),
    computation: (current, previous) =>
      current.messages ?? (previous?.source.key === current.key ? previous.value : null),
  });

  /**
   * Eine einzelne Mail ist die Zeile selbst, so wie die Liste sie zuletzt gelesen hat:
   * `thread` bleibt dann gleich und wüsste nichts von einem neuen Label.
   */
  private upToDate(messages: MessageSummary[]): MessageSummary[] {
    const entry = this.selectedEntry();
    const single = entry && entry.messageCount <= 1 ? entry.latest : null;
    return messages.length === 1 &&
      messages[0].id === single?.id &&
      messages[0].accountId === single.accountId
      ? [single]
      : messages;
  }

  /**
   * Die Mail, der „Antworten“ und „Weiterleiten“ gelten: die neueste der offenen Konversation.
   * Ein Entwurf darunter zählt nicht. `null`, wenn es keine gibt oder das Konto nicht sendet.
   */
  readonly answerable = computed(() => {
    const newest = this.threadMessages()
      ?.filter((m) => this.roleOf(m) !== "drafts")
      .at(-1);
    return newest && this.compose.canAnswer(newest) ? newest : null;
  });

  /** Warum der Verlauf fehlt, als `CommandError` des Rust-Kommandos. */
  readonly threadError = computed(() => resourceError(this.thread.error()));

  /** Dasselbe als Satz für den Lesebereich. */
  readonly threadProblem = computed(() => {
    const error = this.threadError();
    if (!error) {
      return null;
    }
    return error.kind === "notFound" ? texts.mail.noLongerThere : describeError(error);
  });

  private readonly revisionState = signal(0);
  /** Zählt, wie oft Liste und Verlauf neu gelesen wurden; wer mehr zu Mails anzeigt, liest dann mit. */
  readonly revision = this.revisionState.asReadonly();

  private readonly pending = new PerAccount(0);
  /** Ein Abgleich eines gezeigten Kontos läuft. */
  readonly syncing = computed(() => this.session.shownIds().some((id) => this.pending.of(id) > 0));

  private readonly errors = new AccountErrors();
  readonly error = this.errors.shown;
  /** Dasselbe mit dem Konto, bei dem es scheiterte. */
  readonly problem = this.errors.shownFrom;

  /**
   * Adressen der Konten, von denen unter „Alle Konten“ noch nichts da ist, etwa bis zum Ende
   * ihres ersten Abrufs. Fehlen alle, sagt das die leere Liste; scheiterte es, der Fehler.
   */
  readonly notFetched = computed<string[]>(() => {
    if (!this.folders.hasValue() || this.withoutFolders()) {
      return [];
    }
    return this.session
      .shownIds()
      .filter((id) => this.foldersOf(id).length === 0 && !this.errors.of(id))
      .flatMap((id) => this.session.shownName(id) ?? []);
  });

  /** Ergebnis des letzten vollständigen Abrufs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, SyncSummary | null>({
    source: () => this.session.view(),
    computation: () => null,
  });

  /**
   * Wie weit man dem lokalen Stand trauen kann. Der erste Abruf gilt als laufend,
   * bis er für alle gezeigten Konten fertig und die Liste danach neu gelesen ist;
   * während eines weiteren bleibt es beim bisherigen Stand.
   */
  readonly syncState = linkedSignal<SyncProgress, MailListState>({
    source: () => ({
      view: this.session.view(),
      syncing: this.syncing(),
      reading: this.entries.isLoading(),
      synced: this.lastSync() !== null,
      failed: this.error() !== null,
    }),
    computation: ({ view, syncing, reading, synced, failed }, previous) => {
      const before = previous && previous.source.view === view ? previous.value : null;
      if ((syncing && !synced) || (before === "loading" && (syncing || reading))) {
        return "loading";
      }
      return syncing && before ? before : synced && !failed ? "known" : "unsure";
    },
  }).asReadonly();

  /** Was es bedeutet, wenn der gewählte Ordner leer aussieht. */
  readonly listState = computed<MailListState>(() => {
    // Ein Ordner, den noch niemand geöffnet hat, holt seine Mails erst dann.
    const expected = (this.selectedFolder()?.totalCount ?? 0) > 0;
    const reading = this.syncing() || this.entries.isLoading();
    const following = this.olderMissing() && this.error() === null;
    return (reading && expected) || following ? "loading" : this.syncState();
  });

  constructor() {
    onAccountEvent<SyncSummary>(MAIL_SYNCED_EVENT, (summary) => this.onBackgroundSync(summary));
    onAnyAccountEvent(MAIL_SYNCED_EVENT, (_, accountId) => {
      this.errors.noteSynced(accountId);
      this.labels.noteSynced(accountId);
    });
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
   * Ordner, wenn er keiner von beiden ist. Scheitert unter „Alle Konten“
   * eines, geht es bei den anderen weiter.
   */
  async syncAll(): Promise<void> {
    const ids = this.session.shownIds();
    await Promise.all(ids.length > 0 ? ids.map((id) => this.sync(id)) : [this.sync(undefined)]);
  }

  private async sync(accountId: string | undefined): Promise<void> {
    await this.run(accountId, async (accountId) => {
      const summary = await this.api.syncMail(accountId);
      this.problems.noteSynced(accountId);
      this.labels.noteSynced(accountId);
      if (!this.session.shows(accountId)) {
        return;
      }
      this.lastSync.set(summary);
      this.folders.reload();
      const folder = this.session.joint() ? null : this.selectedFolder();
      if (folder && folder.role !== "inbox" && folder.role !== "sentitems") {
        await this.api.syncFolder(accountId, folder.id);
      }
      this.reloadMail();
    });
  }

  /** Zeigt sofort den lokalen Stand des Ordners und gleicht ihn dann ab; beendet eine Suche. */
  async selectFolder(folderId: string): Promise<void> {
    this.clearSearch();
    // Nach einem Kontowechsel erst dessen Folgen eintreten lassen; sonst höben sie die Wahl auf.
    this.selectedFolderId();
    this.selectedFolderId.set(folderId);
    if (this.session.joint()) {
      return;
    }
    await this.run(this.session.account()?.id, async (accountId) => {
      try {
        if ((await this.api.syncFolder(accountId, folderId)) > 0) {
          this.refresh();
        }
      } finally {
        // Auch ohne neue Mails ist ein Label jetzt vielleicht vollständig, oder es ist gelöscht.
        this.labels.noteSynced(accountId);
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
  openMessage(message: MessageReference): void {
    this.compose.close();
    this.openFolder(message.folderId, message.accountId);
    const key = this.session.keyOf(
      message.accountId,
      this.threaded() ? conversationKey(message) : message.id,
    );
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

  /**
   * Zeigt einen Ordner aus einer Sammelmeldung, ohne Suche und neu gelesen.
   * Unter „Alle Konten“ bleibt es bei einem Posteingang dabei; jeden anderen
   * Ordner zeigt nur sein Konto.
   */
  openFolder(folderId: string, accountId = this.session.requireAccountId()): void {
    this.clearSearch();
    if (this.session.joint() && this.session.shows(accountId)) {
      const inbox = this.foldersOf(accountId).find((f) => f.role === "inbox");
      if (inbox?.id === folderId) {
        this.selectedFolderId.set(JOINT_INBOX);
        this.refresh();
        return;
      }
    }
    if (this.session.joint() || !this.session.shows(accountId)) {
      this.session.show(accountId);
      // Erst den Wechsel auswerten lassen; sonst höbe er die Wahl gleich wieder auf.
      this.selectedFolderId();
    }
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
    const view = this.session.view();
    this.searchTimer = setTimeout(() => {
      if (view === this.session.view()) {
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

  /** Zeigt die Suche nach `text` mit einem ihrer Treffer offen. */
  showHit(text: string, { accountId, id }: OwnedId): void {
    this.compose.close();
    this.searchNow(text);
    // Wie in `openMessage`: erst die geänderte Quelle auswerten lassen.
    this.selectedKey();
    this.selectedKey.set(this.session.keyOf(accountId, id));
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
      this.refresh();
    } else if (this.selectedFolder()?.olderMissing) {
      // Vielleicht war das der letzte Abschnitt, und er brachte nichts Neues.
      this.folders.reload();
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
  patchSearchResults({ accountId, id }: OwnedId, action: MailAction): void {
    if (!this.serverResults.hasValue()) {
      return;
    }
    this.serverResults.value.update((results) => ({
      ...results!,
      messages: results!.messages.flatMap((m) => {
        if (m.id !== id || m.accountId !== accountId) {
          return [m];
        }
        switch (action.action) {
          case "markRead":
          case "markUnread":
            return [{ ...m, isRead: action.action === "markRead" }];
          case "flag":
          case "unflag":
            return [{ ...m, isFlagged: action.action === "flag" }];
          case "label": {
            const rest = m.labels.filter((id) => !action.remove.includes(id));
            const labels = [...new Set([...rest, ...action.add])];
            return action.folderId === null ? [{ ...m, labels }] : [];
          }
          default:
            return [];
        }
      }),
    }));
  }

  /** Unter „Alle Konten“ gehört zum Schlüssel einer Zeile auch ihr Konto. */
  private inJointList(entry: MailListEntry): MailListEntry {
    return { ...entry, key: this.session.keyOf(entry.latest.accountId, entry.key) };
  }

  /**
   * Sucht beim Anbieter jedes Kontos. Klappt es bei einem nicht, stehen dort
   * die lokalen Treffer; klappt es bei keinem, scheitert die Suche.
   */
  private async searchServer(ids: readonly string[], query: string): Promise<ServerResults> {
    const failures: { accountId: string; error: CommandError }[] = [];
    const lists = await Promise.all(
      ids.map(async (accountId) => {
        try {
          return await this.api.searchMessages(accountId, query, true);
        } catch (error) {
          failures.push({ accountId, error: toCommandError(error) });
          if (failures.length === ids.length) {
            throw error;
          }
          return this.api.searchMessages(accountId, query, false);
        }
      }),
    );
    return { messages: newestFirst(lists), failed: failures[0] ?? null };
  }

  /** Liste und Verlauf neu lesen; beide behalten bis dahin ihren Stand. */
  private reloadMail(): void {
    this.revisionState.update((n) => n + 1);
    this.labels.refresh();
    this.entries.reload();
    this.thread.reload();
    if (this.searching()) {
      this.localResults.reload();
    }
  }

  dismissError(): void {
    this.errors.setShown();
  }

  private async run(
    accountId: string | undefined,
    action: (accountId: string) => Promise<void>,
  ): Promise<void> {
    this.pending.update(accountId, (n) => n + 1);
    await this.errors.attempt(action, accountId);
    this.pending.update(accountId, (n) => n - 1);
  }
}

const NO_FOLDERS: OwnedFolder[] = [];

/** Ein gewähltes Label verhält sich wie ein Ordner ohne Rolle. */
function asFolder({ id, name, unreadCount, olderMissing }: MailLabel): FolderSummary {
  return { id, parentId: null, name, role: null, unreadCount, totalCount: 0, olderMissing };
}

/**
 * Wie weit man einer leeren Liste trauen kann: Der Abruf läuft noch, er ist
 * geglückt, oder er steht aus oder ist gescheitert.
 */
export type MailListState = "loading" | "known" | "unsure";

/** Woraus sich `syncState` ergibt. */
interface SyncProgress {
  view: string | undefined;
  syncing: boolean;
  reading: boolean;
  synced: boolean;
  failed: boolean;
}

/** Genug, um die Zeile einer Mail zu finden. */
export type MessageReference = Pick<
  MessageSummary,
  "accountId" | "folderId" | "id" | "conversationId"
>;

/** Was über fertigen Suchtreffern steht. */
export function describeSearch(
  { serverError, failedIn }: { serverError: CommandError | null; failedIn: string | null },
  count: number,
): string {
  const t = texts.mail.results;
  if (!serverError) {
    return t.found(count);
  }
  return failedIn
    ? t.partlyLocal(count, failedIn, describeError(serverError))
    : t.onlyLocal(describeError(serverError));
}

/** Führt Treffer mehrerer Konten zusammen, jedes schon nach Zeit sortiert und begrenzt. */
function newestFirst(lists: readonly MessageSummary[][]): MessageSummary[] {
  if (lists.length === 1) {
    return lists[0];
  }
  return lists
    .flat()
    .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""))
    .slice(0, SEARCH_LIMIT);
}

/** Fehler einer `resource` als `CommandError`; `resource` verpackt Ablehnungen in `cause`. */
export function resourceError(error: Error | undefined): CommandError | null {
  if (!error) {
    return null;
  }
  return toCommandError("cause" in error && error.cause ? error.cause : error);
}

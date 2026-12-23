import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { ComposeStore } from "../mail/compose-store";
import { MailAction } from "../mail/mail-api";
import { FolderChanges } from "../mail/folder-changes";
import { MailActionsStore, removes } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { deleteQuestion } from "../mail/mail-toolbar";
import { MailUndo, UndoStep } from "./mail-undo";
import { PlanStore } from "./plan-store";
import { RowSelection } from "./row-selection";

/** So viele Zeilen zeigt ein Ordner zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const FOLDER_STEP = 100;

/**
 * Ordner und Suchtreffer in der Zeitspur. Ordner, Suche und die offene
 * Mail hält `MailStore`; hier liegen Auswahl, Aktionen und „Rückgängig“ dazu.
 */
@Service()
export class FolderStore {
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly compose = inject(ComposeStore);
  private readonly undoing = inject(MailUndo);
  private readonly folderChanges = inject(FolderChanges);
  private readonly plans = inject(PlanStore);
  private readonly session = inject(SessionStore);

  /** Jemand hat die Ordner geöffnet; dann steht auch der Posteingang als Ordner da. */
  private readonly requested = linkedSignal<unknown, boolean>({
    source: () => this.session.account()?.id,
    computation: () => false,
  });
  /** Ordner oder Treffer sind zu sehen statt „Angekommen“. */
  readonly shown = computed(() => {
    const folder = this.mail.selectedFolder();
    return this.requested() || this.mail.searching() || (folder !== null && folder.role !== "inbox");
  });

  private readonly folderList = computed(() =>
    this.mail.folders.hasValue() ? this.mail.folders.value() : [],
  );
  private readonly place = () => [this.mail.selectedFolderId(), this.mail.query()].join("\n");

  /** Gerade weggeräumte Zeilen, bis die Liste neu gelesen ist. */
  private readonly leaving = linkedSignal<unknown, ReadonlySet<string>>({
    source: this.mail.listEntries,
    computation: () => new Set(),
  });

  /** Alle Zeilen des Ordners bzw. alle Treffer; `null`, bis sie geladen sind. */
  readonly entries = computed(
    () => this.mail.listEntries()?.filter((e) => !this.leaving().has(e.key)) ?? null,
  );

  private readonly limit = linkedSignal({ source: this.place, computation: () => FOLDER_STEP });
  /** Zeilen, die gerade zu sehen sind. */
  readonly rows = computed(() => (this.entries() ?? []).slice(0, this.limit()));

  /** Es gibt weitere Zeilen, gelesene oder noch ungelesene. */
  readonly hasMore = computed(
    () => (this.entries()?.length ?? 0) > this.rows().length || this.mail.hasMore(),
  );

  readonly selection = new RowSelection(this.rows);

  private readonly movesState = signal(0);
  /** Zählt, wie oft Zeilen verschwanden; der Fokus kann dann weg sein. */
  readonly moves = this.movesState.asReadonly();

  private readonly undoState = linkedSignal<unknown, UndoStep | null>({
    source: this.place,
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt; auch eine verworfene Mail oder ein gelöschter Ordner. */
  readonly undoStep = computed<UndoStep | null>(
    () => this.compose.discarded() ?? this.folderChanges.undoStep() ?? this.undoState(),
  );

  private readonly deletingState = linkedSignal<unknown, MailListEntry[] | null>({
    source: () => [this.place(), this.mail.selectedKey(), this.selection.checked()],
    computation: () => null,
  });
  /** Frage vor dem endgültigen Löschen; `null`, solange keins ansteht. */
  readonly deleteQuestion = computed(() => {
    const entries = this.deletingState();
    return entries && deleteQuestion(entries, entries.some((e) => this.roleOf(e) !== "deleteditems"));
  });

  /** Zeigt die Ordner, auf Wunsch gleich einen bestimmten. */
  show(folderId?: string): void {
    this.requested.set(true);
    this.leaveMail();
    if (folderId) {
      void this.mail.selectFolder(folderId);
    }
  }

  /** Zeigt alle Treffer zu `text`. */
  showHits(text: string): void {
    this.leaveMail();
    this.mail.searchNow(text);
  }

  /** Zurück zu „Angekommen“. */
  hide(): void {
    this.requested.set(false);
    this.leaveMail();
    this.mail.clearSearch();
    const inbox = this.folderList().find((f) => f.role === "inbox");
    if (inbox && inbox.id !== this.mail.selectedFolderId()) {
      void this.mail.selectFolder(inbox.id);
    }
  }

  /** Eine Mail aus dem Posteingang soll sich wieder in „Angekommen“ öffnen. */
  release(): void {
    this.requested.set(false);
  }

  showMore(): void {
    this.limit.update((n) => n + FOLDER_STEP);
    if (this.limit() >= (this.entries()?.length ?? 0)) {
      this.mail.loadMore();
    }
  }

  open(key: string): void {
    this.selection.setActive(key);
    this.selection.clear();
    this.undoState.set(null);
    this.folderChanges.dismissUndo();
    this.actions.open(key);
  }

  /** Zurück zur Liste; eine angefangene Antwort bleibt als Entwurf. */
  close(): void {
    this.leaveMail();
  }

  openAdjacent(offset: 1 | -1): boolean {
    const next = this.selection.adjacent(this.mail.selectedKey(), offset);
    if (!next || next.draft) {
      return false;
    }
    this.open(next.key);
    return true;
  }

  /** Mindestens eine Zeile liegt in „Gelöschte Elemente“; Löschen ist dann endgültig. */
  anyInTrash(entries: readonly MailListEntry[]): boolean {
    return entries.some((e) => this.roleOf(e) === "deleteditems");
  }

  /** Es gibt ein Archiv, und nicht alle Zeilen stehen schon darin. */
  canArchive(entries: readonly MailListEntry[]): boolean {
    return (
      this.folderList().some((f) => f.role === "archive") &&
      entries.some((e) => this.roleOf(e) !== "archive")
    );
  }

  /** Wendet eine Aktion an; endgültiges Löschen fragt erst nach (`deleteQuestion`). */
  async apply(entries: readonly MailListEntry[], action: MailAction): Promise<void> {
    const mails = entries.filter((e) => !e.draft);
    if (action.action === "archive" && !this.canArchive(mails)) {
      return;
    }
    if (action.action === "delete" && this.anyInTrash(mails)) {
      this.deletingState.set(mails);
      return;
    }
    await this.act(mails, action);
  }

  async confirmDelete(): Promise<void> {
    const entries = this.deletingState();
    this.deletingState.set(null);
    if (entries) {
      await this.act(entries, { action: "delete" });
    }
  }

  cancelDelete(): void {
    this.deletingState.set(null);
  }

  async undo(): Promise<void> {
    if (this.compose.restoreDiscarded()) {
      return;
    }
    if (this.folderChanges.undoStep()) {
      await this.folderChanges.undo();
      return;
    }
    const step = this.undoState();
    if (!step) {
      return;
    }
    this.undoState.set(null);
    this.selection.setActive(step.key);
    await this.actions.change(async () => {
      await step.run();
    });
    this.mail.repeatSearch();
  }

  dismissUndo(): void {
    this.compose.finishDiscard();
    this.folderChanges.dismissUndo();
    this.undoState.set(null);
  }

  private async act(entries: MailListEntry[], action: MailAction): Promise<void> {
    if (entries.length === 0) {
      return;
    }
    this.undoState.set(null);
    this.folderChanges.dismissUndo();
    // Treffer können in verschiedenen Ordnern liegen.
    const byFolder = new Map<string, MailListEntry[]>();
    for (const entry of entries) {
      const id = entry.latest.folderId;
      byFolder.set(id, [...(byFolder.get(id) ?? []), entry]);
    }
    const prepared = Promise.all(
      [...byFolder].map(async ([folderId, group]) => ({
        group,
        run: await this.undoing.prepare(group, action, folderId),
      })),
    );
    if (removes(action)) {
      this.takeAway(entries);
      this.plans.remove(entries.map((e) => e.latest.id));
    }
    const steps = (await prepared).filter((s) => s.run !== null);
    if (!(await this.actions.applyTo(entries, action))) {
      this.leaving.set(new Set());
    } else if (steps.length > 0) {
      this.undoState.set({
        text: this.undoing.describe(
          steps.flatMap((s) => s.group),
          action,
        ),
        key: entries[0].key,
        run: async () => {
          for (const step of steps) {
            await step.run?.();
          }
        },
      });
    }
  }

  private takeAway(entries: MailListEntry[]): void {
    const keys = new Set(entries.map((e) => e.key));
    this.selection.passOn(keys);
    if (keys.has(this.mail.selectedKey() ?? "")) {
      this.leaveMail();
    }
    this.leaving.update((before) => new Set([...before, ...keys]));
    this.movesState.update((n) => n + 1);
  }

  private leaveMail(): void {
    this.compose.close();
    this.mail.clearSelection();
  }

  private roleOf(entry: MailListEntry) {
    return this.folderList().find((f) => f.id === entry.latest.folderId)?.role ?? null;
  }
}

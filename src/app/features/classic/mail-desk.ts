import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailUndo, UndoStep } from "../lane/mail-undo";
import { ComposeStore } from "../mail/compose-store";
import { moveTargets } from "../mail/folder-tree";
import { MailAction } from "../mail/mail-api";
import { FolderChanges } from "../mail/folder-changes";
import { MailActionsStore, removes } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";

interface DeskUndo extends UndoStep {
  /** Ordner und Suche, in denen die Zeile offen war; `null`, wenn sie es nicht war. */
  openedIn: string | null;
}

/**
 * Aktionen der klassischen Mailansicht, jede mit „Rückgängig“ außer dem
 * endgültigen Löschen, und die Mails, die gerade auf einen Ordner gezogen werden.
 */
@Service()
export class MailDesk {
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly compose = inject(ComposeStore);
  private readonly session = inject(SessionStore);
  private readonly undoing = inject(MailUndo);
  private readonly folderChanges = inject(FolderChanges);

  private readonly undoState = linkedSignal<unknown, DeskUndo | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt; auch eine verworfene Mail oder ein gelöschter Ordner. */
  readonly undoStep = computed<UndoStep | null>(
    () => this.compose.discarded() ?? this.folderChanges.undoStep() ?? this.undoState(),
  );

  private readonly nextKeyState = signal<string | null>(null);
  /** Nachbar der zuletzt weggeräumten Zeilen; dorthin kann der Fokus. */
  readonly nextKey = this.nextKeyState.asReadonly();

  /** Zeilen, die gerade weggeräumt werden; ein zweiter Tastendruck trifft sie nicht noch einmal. */
  private readonly leaving = new Set<string>();

  private readonly folders = computed(() =>
    this.mail.folders.hasValue() ? this.mail.folders.value() : [],
  );
  readonly archiveId = computed(() => this.folderId("archive"));
  readonly trashId = computed(() => this.folderId("deleteditems"));

  private readonly draggedState = signal<readonly MailListEntry[]>([]);
  /** Ordner, auf denen die gezogenen Mails liegen dürfen; `null`, solange nichts gezogen wird. */
  readonly dropTargets = computed<ReadonlySet<string> | null>(() => {
    const dragged = this.draggedState();
    if (dragged.length === 0) {
      return null;
    }
    const from = new Set(dragged.map((e) => e.latest.folderId));
    const own = from.size === 1 ? [...from][0] : null;
    return new Set(moveTargets(this.folders(), own).map((t) => t.id));
  });

  /**
   * Wendet eine Aktion an (Entwürfe ausgenommen). Verschwindet dabei die
   * offene Zeile, öffnet sich mit `advance` die nächste, sonst keine.
   */
  async act(
    entries: readonly MailListEntry[],
    action: MailAction,
    { advance }: { advance: boolean },
  ): Promise<void> {
    const mails = entries.filter((e) => !e.draft && !this.leaving.has(e.key));
    if (mails.length === 0) {
      return;
    }
    const keys = new Set(mails.map((e) => e.key));
    const open = this.mail.selectedKey();
    const checked = this.mail.checkedKeys();
    const affected = removes(action) && [...checked, open].some((k) => k !== null && keys.has(k));
    const next = this.mail.neighbourOutside(keys);
    const place = this.place();

    this.undoState.set(null);
    this.folderChanges.dismissUndo();
    if (removes(action)) {
      this.nextKeyState.set(next?.key ?? null);
      keys.forEach((key) => this.leaving.add(key));
    }
    try {
      const revert = await this.prepare(mails, action);
      if (!(await this.actions.applyTo(mails, action))) {
        return;
      }
      if (revert) {
        this.undoState.set({
          text: this.undoing.describe(revert.entries, action),
          key: mails[0].key,
          run: revert.run,
          openedIn: affected && advance && open !== null ? place : null,
        });
      }
      // Wer inzwischen etwas anderes gewählt hat, behält das.
      if (affected && open === this.mail.selectedKey() && checked === this.mail.checkedKeys()) {
        if (advance && next && !next.draft) {
          this.actions.open(next.key);
        } else {
          this.mail.clearSelection();
        }
      }
    } finally {
      keys.forEach((key) => this.leaving.delete(key));
    }
  }

  /** Nimmt die letzte Aktion zurück; eine dabei offene Mail öffnet sich wieder. */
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
    this.nextKeyState.set(step.key);
    const done = await this.actions.change(async () => {
      await step.run();
    });
    this.mail.repeatSearch();
    if (done && step.openedIn === this.place() && !this.compose.draft()) {
      this.mail.selectEntry(step.key);
    }
  }

  dismissUndo(): void {
    this.compose.finishDiscard();
    this.folderChanges.dismissUndo();
    this.undoState.set(null);
  }

  startDrag(entries: readonly MailListEntry[]): void {
    this.draggedState.set(entries.filter((e) => !e.draft));
  }

  endDrag(): void {
    this.draggedState.set([]);
  }

  /** Beendet das Ziehen auf `folderId`: welche Mails das betrifft und was mit ihnen geschieht. */
  drop(folderId: string): { entries: MailListEntry[]; action: MailAction } {
    // Was schon dort liegt, bleibt unberührt; in „Gelöschte Elemente“ wäre Löschen endgültig.
    const entries = this.draggedState().filter((e) => e.latest.folderId !== folderId);
    this.endDrag();
    const action: MailAction =
      folderId === this.archiveId()
        ? { action: "archive" }
        : folderId === this.trashId()
          ? { action: "delete" }
          : { action: "move", folderId };
    return { entries, action };
  }

  /** Suchtreffer können in verschiedenen Ordnern liegen; `MailUndo` braucht sie je Ordner. */
  private async prepare(mails: readonly MailListEntry[], action: MailAction) {
    const byFolder = new Map<string, MailListEntry[]>();
    for (const entry of mails) {
      const id = entry.latest.folderId;
      byFolder.set(id, [...(byFolder.get(id) ?? []), entry]);
    }
    const steps = await Promise.all(
      [...byFolder].map(async ([folderId, entries]) => ({
        entries,
        run: await this.undoing.prepare(entries, action, folderId),
      })),
    );
    const possible = steps.filter((s) => s.run !== null);
    if (possible.length === 0) {
      return null;
    }
    return {
      entries: possible.flatMap((s) => s.entries),
      run: async () => {
        for (const step of possible) {
          await step.run?.();
        }
      },
    };
  }

  private place(): string {
    return [this.mail.selectedFolderId(), this.mail.query()].join("\n");
  }

  private folderId(role: "archive" | "deleteditems"): string | null {
    return this.folders().find((f) => f.role === role)?.id ?? null;
  }
}

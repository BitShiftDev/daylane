import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailUndo, UndoStep } from "../lane/mail-undo";
import { ComposeStore } from "../mail/compose-store";
import { MailAction } from "../mail/mail-api";
import { FolderChanges } from "../mail/folder-changes";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { questionFor } from "../mail/mail-toolbar";

interface DeskUndo extends UndoStep {
  /** Ordner und Suche, in denen die Zeile offen war; `null`, wenn sie es nicht war. */
  openedIn: string | null;
}

/**
 * Aktionen der klassischen Mailansicht, jede mit „Rückgängig“ außer dem
 * endgültigen Löschen, und die Mails, die gerade auf einen Ordner oder ein Label gezogen werden.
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
    source: () => this.session.view(),
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt; auch eine verworfene Mail oder ein gelöschter Ordner. */
  readonly undoStep = computed<UndoStep | null>(
    () => this.compose.discarded() ?? this.folderChanges.undoStep() ?? this.undoState(),
  );

  private readonly nextKeyState = signal<string | null>(null);
  /** Nachbar der zuletzt weggeräumten Zeilen oder die Zeile einer Rückfrage; dorthin kann der Fokus. */
  readonly nextKey = this.nextKeyState.asReadonly();

  /** Zeilen, die gerade weggeräumt werden; ein zweiter Tastendruck trifft sie nicht noch einmal. */
  private readonly leaving = new Set<string>();

  private readonly deletingState = linkedSignal<unknown, MailListEntry | null>({
    source: () => [this.place(), this.session.view(), this.mail.selectedKey(), this.mail.checkedKeys()],
    computation: () => null,
  });
  /** Frage, bevor ein Entwurf aus der Liste endgültig verschwindet; `null`, solange keine ansteht. */
  readonly deletionQuestion = computed(() => {
    const entry = this.deletingState();
    return entry && questionFor(this.mail, [entry]);
  });

  private readonly draggedState = signal<readonly MailListEntry[]>([]);
  /** Ordner und Labels, auf denen die gezogenen Mails liegen dürfen; `null`, solange nichts gezogen wird. */
  readonly dropTargets = computed<ReadonlySet<string> | null>(() => {
    const dragged = this.draggedState();
    if (dragged.length === 0) {
      return null;
    }
    // Unter „Alle Konten“ gibt es keine Ordner, auf die man ziehen könnte.
    if (this.session.joint()) {
      return new Set();
    }
    const folders = this.actions.moveTargets(dragged) ?? [];
    return new Set([...folders, ...this.actions.labelTargets(dragged)].map((t) => t.id));
  });

  /**
   * Wendet eine Aktion an, wo sie möglich ist (`MailActionsStore.applicable`). Verschwindet dabei die
   * offene Zeile, öffnet sich mit `advance` die nächste, sonst keine.
   */
  async act(
    entries: readonly MailListEntry[],
    action: MailAction,
    { advance }: { advance: boolean },
  ): Promise<void> {
    const mails = this.actions.applicable(entries, action).filter((e) => !this.leaving.has(e.key));
    if (mails.length === 0) {
      return;
    }
    const keys = new Set(mails.map((e) => e.key));
    const open = this.mail.selectedKey();
    const checked = this.mail.checkedKeys();
    const clears = this.actions.clearsRows(action);
    const affected = clears && [...checked, open].some((k) => k !== null && keys.has(k));
    const next = this.mail.neighbourOutside(keys);
    const place = this.place();

    this.undoState.set(null);
    this.folderChanges.dismissUndo();
    if (clears) {
      this.nextKeyState.set(next?.key ?? null);
      keys.forEach((key) => this.leaving.add(key));
    }
    try {
      const revert = await this.undoing.prepare(mails, action);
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

  askToDelete(entry: MailListEntry): void {
    this.deletingState.set(entry);
    // Nach „Abbrechen“ kehrt der Fokus auf diese Zeile zurück.
    this.nextKeyState.set(entry.key);
  }

  /** Beendet die Rückfrage und gibt zurück, was jetzt zu löschen ist. */
  confirmDeletion(): MailListEntry | null {
    const entry = this.deletingState();
    this.deletingState.set(null);
    return entry;
  }

  cancelDeletion(): void {
    this.deletingState.set(null);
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
    this.draggedState.set(this.actions.changeable(entries).filter((e) => !e.draft));
  }

  endDrag(): void {
    this.draggedState.set([]);
  }

  /** Beendet das Ziehen auf `folderId`, einen Ordner oder ein Label: welche Mails das betrifft und was mit ihnen geschieht. */
  drop(folderId: string): { entries: MailListEntry[]; action: MailAction } {
    // Was schon dort liegt, bleibt unberührt; in „Gelöschte Elemente“ wäre Löschen endgültig.
    const entries = this.draggedState().filter((e) =>
      e.folderIds.some((id) => id !== folderId),
    );
    this.endDrag();
    const action: MailAction =
      this.roleOf(folderId) === "archive"
        ? { action: "archive" }
        : this.roleOf(folderId) === "deleteditems"
          ? { action: "delete" }
          : this.actions.moveTo(entries, folderId);
    return { entries, action };
  }

  private place(): string {
    return [this.mail.selectedFolderId(), this.mail.query()].join("\n");
  }

  private roleOf(folderId: string) {
    return this.mail.folderList().find((f) => f.id === folderId)?.role ?? null;
  }
}

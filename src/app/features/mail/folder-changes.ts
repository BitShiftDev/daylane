import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import type { UndoStep } from "../lane/mail-undo";
import { RulesStore } from "../rules/rules-store";
import { ComposeStore } from "./compose-store";
import { trashName } from "./folder-names";
import { foldersBelow } from "./folder-tree";
import { FolderOrigin, FolderSummary, MailApi } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { MailStore } from "./mail-store";
import { SendUndo } from "./send-undo";

/** Was das Fenster zu Ordnern gerade fragt. */
export type FolderTask =
  /** `parent` ist `null` für einen Ordner auf oberster Ebene. */
  | { kind: "create"; parent: FolderSummary | null }
  | { kind: "rename"; folder: FolderSummary }
  /** `forever` löscht einen Ordner, der schon in „Gelöschte Elemente“ liegt. */
  | { kind: "delete"; folder: FolderSummary; forever: boolean };

/** Was mit einem Ordner verschwindet. */
export interface FolderLoss {
  mails: number;
  subfolders: number;
  /** Eingeschaltete Regeln, die in den Ordner oder einen darunter verschieben. */
  rules: string[];
}

/**
 * Ordner anlegen, umbenennen, löschen und zurückholen. Das geht direkt an den
 * Anbieter und nur mit Verbindung; die Frage dazu stellt `FolderDialog`.
 */
@Service()
export class FolderChanges {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly compose = inject(ComposeStore);
  private readonly sending = inject(SendUndo);
  private readonly rules = inject(RulesStore);
  private readonly session = inject(SessionStore);

  /** Die Ordner des gezeigten Kontos lassen sich ändern; sonst bietet nichts es an. */
  readonly possible = computed(() => this.session.allows("changesFolders"));

  private readonly taskState = linkedSignal<unknown, FolderTask | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  readonly task = this.taskState.asReadonly();

  private readonly undoState = linkedSignal<unknown, UndoStep | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  /** Letzte Änderung an Ordnern, solange sie sich zurücknehmen lässt. */
  readonly undoStep = this.undoState.asReadonly();

  private readonly filledState = signal<{ id: string } | null>(null);
  /** Ordner, in dem zuletzt ein Unterordner entstand; jedes Mal ein neues Objekt. */
  readonly filledFolder = this.filledState.asReadonly();

  private readonly rulesRead = signal(false);
  /** Was ein Löschen träfe; `null`, bis die Regeln dafür frisch gelesen sind. */
  readonly loss = computed<FolderLoss | null>(() => {
    const task = this.taskState();
    if (task?.kind !== "delete" || !this.rulesRead()) {
      return null;
    }
    const folders = this.mail.folderList();
    const below = foldersBelow(folders, task.folder.id);
    const gone = new Set([...below, task.folder.id]);
    return {
      mails: folders.reduce((sum, f) => sum + (gone.has(f.id) ? f.totalCount : 0), 0),
      subfolders: below.size,
      rules: (this.rules.rules() ?? [])
        .filter(
          (rule) =>
            rule.enabled &&
            rule.definition?.actions.some((a) => a.action === "move" && gone.has(a.folderId)),
        )
        .map((rule) => rule.name),
    };
  });

  /** Wohin ein gelöschter Ordner kommt, für einen Satz. */
  readonly trash = computed(() => trashName(this.mail.folderList()));

  /** Öffnet das Fenster für `task`. */
  start(task: FolderTask): void {
    if (!this.possible()) {
      return;
    }
    this.taskState.set(task);
    if (task.kind === "delete") {
      this.rulesRead.set(false);
      void this.rules.refresh().then(() => this.rulesRead.set(true));
    }
  }

  close(): void {
    this.taskState.set(null);
  }

  /** Führt die offene Aufgabe aus; ein Fehler geht an das Fenster. */
  async finish(name: string): Promise<void> {
    const accountId = this.session.requireAccountId();
    const task = this.taskState();
    switch (task?.kind) {
      case "create":
        await this.api.createFolder(accountId, task.parent?.id ?? null, name);
        this.filledState.set(task.parent && { id: task.parent.id });
        break;
      case "rename":
        await this.api.renameFolder(accountId, task.folder.id, name);
        break;
      case "delete":
        if (task.forever) {
          await this.api.deleteFolder(accountId, task.folder.id);
        } else {
          const origin = await this.api.trashFolder(accountId, task.folder.id);
          this.offerRestore(accountId, task.folder.id, origin);
        }
        break;
    }
    this.mail.refresh();
    // Regeln melden selbst, ob ihr Zielordner noch taugt.
    void this.rules.refresh();
  }

  /** Holt einen Ordner aus „Gelöschte Elemente“ auf die oberste Ebene zurück. */
  async restore(folder: FolderSummary): Promise<void> {
    this.undoState.set(null);
    await this.moveBack(this.session.requireAccountId(), folder.id, {
      name: folder.name,
      parentId: null,
    });
  }

  async undo(): Promise<void> {
    const step = this.undoState();
    this.undoState.set(null);
    await step?.run();
  }

  dismissUndo(): void {
    this.undoState.set(null);
  }

  private offerRestore(accountId: string, folderId: string, origin: FolderOrigin): void {
    // „Rückgängig“ gilt ab jetzt dem Ordner, nicht einer verworfenen oder gesendeten Mail.
    this.compose.finishDiscard();
    this.sending.yieldShortcut();
    this.undoState.set({
      text: texts.mail.folders.deleted(origin.name),
      key: folderId,
      run: () => this.moveBack(accountId, folderId, origin),
    });
  }

  /** Ein Fehler steht danach bei denen der Mail-Aktionen. */
  private async moveBack(accountId: string, folderId: string, origin: FolderOrigin): Promise<void> {
    await this.actions.change(() => this.api.restoreFolder(accountId, folderId, origin));
    void this.rules.refresh();
  }
}

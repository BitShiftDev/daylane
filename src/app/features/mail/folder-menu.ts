import { Component, computed, inject, input, viewChild } from "@angular/core";

import { IconName } from "../../shared/icons/icons";
import { texts } from "../../texts/texts";
import { FolderChanges } from "./folder-changes";
import { FolderRole, FolderSummary } from "./mail-api";
import { RowMenu, RowMenuEntry } from "./row-menu";

type FolderChoice = "create" | "rename" | "delete" | "restore" | "deleteForever";

const ICONS: Record<FolderChoice, IconName> = {
  create: "plus",
  rename: "draft",
  delete: "trash",
  restore: "undo",
  deleteForever: "trash",
};
const OWN: readonly FolderChoice[] = ["create", "rename", "delete"];
const TRASHED: readonly FolderChoice[] = ["restore", "deleteForever"];

/** Standardordner, unter denen niemand eigene Ordner anlegt. */
const WITHOUT_SUBFOLDERS = new Set<FolderRole>(["drafts", "outbox", "junkemail", "deleteditems"]);

/** Menü „…“ einer Zeile der Ordnerliste; leer, wo sich nichts ändern lässt. */
@Component({
  selector: "app-folder-menu",
  imports: [RowMenu],
  template: `
    <app-row-menu
      [label]="t.actionsFor(folder().name)"
      [entries]="entries()"
      (chosen)="choose($event)"
    />
  `,
})
export class FolderMenu {
  protected readonly t = texts.mail.folders;
  private readonly labels: Record<FolderChoice, string> = {
    create: this.t.newSubfolder,
    rename: this.t.renameEntry,
    delete: this.t.deleteEntry,
    restore: this.t.restore,
    deleteForever: this.t.deleteForeverEntry,
  };

  private readonly changes = inject(FolderChanges);

  readonly folder = input.required<FolderSummary>();
  /** Der Ordner liegt in „Gelöschte Elemente“. */
  readonly trashed = input(false);

  private readonly menu = viewChild.required<RowMenu<FolderChoice>>(RowMenu);

  protected readonly entries = computed<readonly RowMenuEntry<FolderChoice>[]>(() =>
    this.choices().map((id) => ({ id, label: this.labels[id], icon: ICONS[id] })),
  );

  open(): void {
    this.menu().open();
  }

  private choices(): readonly FolderChoice[] {
    if (!this.changes.possible()) {
      return [];
    }
    const { role } = this.folder();
    if (role !== null) {
      return WITHOUT_SUBFOLDERS.has(role) ? [] : ["create"];
    }
    return this.trashed() ? TRASHED : OWN;
  }

  protected choose(choice: FolderChoice): void {
    const folder = this.folder();
    switch (choice) {
      case "create":
        this.changes.start({ kind: "create", parent: folder });
        break;
      case "rename":
        this.changes.start({ kind: "rename", folder });
        break;
      case "delete":
        this.changes.start({ kind: "delete", folder, forever: false });
        break;
      case "deleteForever":
        this.changes.start({ kind: "delete", folder, forever: true });
        break;
      case "restore":
        void this.changes.restore(folder);
        break;
    }
  }
}

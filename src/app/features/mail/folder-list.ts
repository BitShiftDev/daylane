import { Component, computed, input, output, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { folderRows } from "./folder-tree";
import { FolderSummary } from "./mail-api";

/** Ordnerbaum mit Standardordnern oben, ungelesenen Mails und Auf- und Zuklappen. */
@Component({
  selector: "app-folder-list",
  imports: [Icon],
  templateUrl: "./folder-list.html",
  styleUrl: "./folder-list.css",
})
export class FolderList {
  readonly folders = input.required<FolderSummary[]>();
  readonly selectedId = input<string | null>(null);
  readonly selected = output<string>();

  private readonly collapsed = signal<ReadonlySet<string>>(new Set());

  protected readonly rows = computed(() =>
    folderRows(this.folders(), this.collapsed()),
  );

  protected toggle(folderId: string): void {
    this.collapsed.update((current) => {
      const next = new Set(current);
      if (!next.delete(folderId)) {
        next.add(folderId);
      }
      return next;
    });
  }
}

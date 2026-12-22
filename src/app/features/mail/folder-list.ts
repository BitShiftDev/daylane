import { Component, computed, input, linkedSignal, output, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { folderRows } from "./folder-tree";
import { FolderSummary } from "./mail-api";

/** Ordnerbaum mit Standardordnern oben, ungelesenen Mails und Auf- und Zuklappen; nimmt gezogene Mails an. */
@Component({
  selector: "app-folder-list",
  imports: [Icon],
  templateUrl: "./folder-list.html",
  styleUrl: "./folder-list.css",
})
export class FolderList {
  readonly folders = input.required<FolderSummary[]>();
  readonly selectedId = input<string | null>(null);
  /** Ordner, auf denen sich die gerade gezogenen Mails ablegen lassen; `null`, solange nichts gezogen wird. */
  readonly dropTargets = input<ReadonlySet<string> | null>(null);
  readonly selected = output<string>();
  /** Gezogene Mails liegen jetzt auf diesem Ordner. */
  readonly dropped = output<string>();

  private readonly collapsed = signal<ReadonlySet<string>>(new Set());

  /** Ordner unter den gezogenen Mails. */
  protected readonly over = linkedSignal<unknown, string | null>({
    source: this.dropTargets,
    computation: () => null,
  });

  protected readonly rows = computed(() =>
    folderRows(this.folders(), this.collapsed()),
  );

  protected accepts(folderId: string): boolean {
    return this.dropTargets()?.has(folderId) ?? false;
  }

  protected dragOver(event: DragEvent, folderId: string): void {
    if (this.accepts(folderId)) {
      event.preventDefault();
      this.over.set(folderId);
    }
  }

  protected leave(folderId: string): void {
    if (this.over() === folderId) {
      this.over.set(null);
    }
  }

  protected drop(event: DragEvent, folderId: string): void {
    if (this.accepts(folderId)) {
      event.preventDefault();
      this.dropped.emit(folderId);
    }
  }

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

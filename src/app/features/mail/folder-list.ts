import {
  Component,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  viewChildren,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { FolderChanges } from "./folder-changes";
import { FolderMenu } from "./folder-menu";
import { folderRows, trashedFolders } from "./folder-tree";
import { FolderSummary } from "./mail-api";

/**
 * Ordnerbaum mit Standardordnern oben, ungelesenen Mails und Auf- und
 * Zuklappen; nimmt gezogene Mails an. Jede Zeile hat ein Menü zum Anlegen,
 * Umbenennen und Löschen, auch per Rechtsklick; das Fenster dazu ist `FolderDialog`.
 */
@Component({
  selector: "app-folder-list",
  imports: [FolderMenu, Icon],
  templateUrl: "./folder-list.html",
  styleUrl: "./folder-list.css",
})
export class FolderList {
  protected readonly t = texts.mail.folders;

  readonly folders = input.required<FolderSummary[]>();
  readonly selectedId = input<string | null>(null);
  /** Ordner, auf denen sich die gerade gezogenen Mails ablegen lassen; `null`, solange nichts gezogen wird. */
  readonly dropTargets = input<ReadonlySet<string> | null>(null);
  readonly selected = output<string>();
  /** Gezogene Mails liegen jetzt auf diesem Ordner. */
  readonly dropped = output<string>();

  protected readonly changes = inject(FolderChanges);
  private readonly menus = viewChildren(FolderMenu);

  /** Zugeklappte Ordner; einen neuen Unterordner soll man gleich sehen. */
  private readonly collapsed = linkedSignal<{ id: string } | null, ReadonlySet<string>>({
    source: this.changes.filledFolder,
    computation: (filled, previous) =>
      new Set([...(previous?.value ?? [])].filter((id) => id !== filled?.id)),
  });

  protected readonly trashed = computed(() => trashedFolders(this.folders()));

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

  /** Rechtsklick oder Menütaste auf einer Zeile. */
  protected openMenu(event: Event, folderId: string): void {
    const menu = this.menus().find((m) => m.folder().id === folderId);
    if (menu) {
      event.preventDefault();
      menu.open();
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

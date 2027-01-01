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
import { DropRows } from "./drop-rows";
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

  protected readonly drops = new DropRows(this.dropTargets, (id) => this.dropped.emit(id));

  protected readonly rows = computed(() =>
    folderRows(this.folders(), this.collapsed()),
  );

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

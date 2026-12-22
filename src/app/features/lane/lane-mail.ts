import { Component, Injector, afterNextRender, computed, inject, signal, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { MailShell } from "../mail/mail-shell";
import { MailStore } from "../mail/mail-store";
import { Arrived } from "./arrived";

/**
 * Mail in der neuen Oberfläche: „Angekommen“. Andere Ordner und die Suche
 * zeigt bis auf Weiteres die bisherige Mailansicht, auch wenn eine Meldung in
 * einen anderen Ordner führt.
 */
@Component({
  selector: "app-lane-mail",
  imports: [Arrived, Icon, MailShell],
  template: `
    @if (folders()) {
      <p class="back">
        <button type="button" class="quiet" (click)="showArrived()">
          <dl-icon name="chevron-left" [size]="20" />
          Zurück zu „Angekommen“
        </button>
      </p>
      <app-mail-shell />
    } @else {
      <app-arrived (foldersOpened)="showFolders($event)" />
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-rows: minmax(0, 1fr);
      height: 100%;
    }
    :host:has(.back) {
      grid-template-rows: auto minmax(0, 1fr);
    }
    .back {
      margin: 0;
      padding: 0.3rem 0.6rem;
      border-bottom: 1px solid var(--line);
    }
    .back button {
      display: flex;
      align-items: center;
      gap: 0.3rem;
      min-height: 2.5rem;
      font-weight: 600;
    }
  `,
})
export class LaneMail {
  private readonly store = inject(MailStore);
  private readonly injector = inject(Injector);
  private readonly shell = viewChild(MailShell);

  private readonly requested = signal(false);
  protected readonly folders = computed(() => {
    const folder = this.store.selectedFolder();
    return (
      this.requested() || this.store.searching() || (folder !== null && folder.role !== "inbox")
    );
  });

  protected showFolders(search: boolean): void {
    this.requested.set(true);
    if (search) {
      afterNextRender(() => this.shell()?.focusSearch(), { injector: this.injector });
    }
  }

  protected showArrived(): void {
    this.requested.set(false);
    this.store.clearSearch();
    this.store.clearSelection();
    const inbox = this.store.folders.hasValue()
      ? this.store.folders.value().find((f) => f.role === "inbox")
      : undefined;
    if (inbox && inbox.id !== this.store.selectedFolderId()) {
      void this.store.selectFolder(inbox.id);
    }
  }
}

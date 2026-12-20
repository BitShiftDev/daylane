import { Component, ElementRef, OnInit, computed, inject, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { SessionStore } from "../account/session-store";
import { ComposeStore } from "../mail/compose-store";
import { MailApi, Recipient } from "../mail/mail-api";
import { WorkspaceStore } from "../workspace/workspace-store";
import { ContactDetailPanel } from "./contact-detail";
import { ContactForm } from "./contact-form";
import { folderName } from "./contact-format";
import { ContactList } from "./contact-list";
import { NO_CONTACT_SELECTED, emptyContactsView } from "./contacts-empty";
import { ContactsStore } from "./contacts-store";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  new: hint("Neuer Kontakt", "contactsNew"),
  sync: hint("Abgleichen", "contactsSync"),
  search: hint("Kontakte durchsuchen", "contactsSearch"),
};

/**
 * Kontaktbereich: Seitenleiste mit den Kontaktordnern, daneben die Liste mit
 * Suche und rechts die Details des gewählten Kontakts oder das Formular.
 * „Mail schreiben“ wechselt in die Mail und öffnet dort eine neue Mail an
 * den Kontakt. Abgelehnte Änderungen stehen über der Liste.
 */
@Component({
  selector: "app-contacts-shell",
  imports: [Icon, ContactList, ContactDetailPanel, ContactForm, EmptyState],
  templateUrl: "./contacts-shell.html",
  styleUrl: "./contacts-shell.css",
})
export class ContactsShell implements OnInit {
  protected readonly store = inject(ContactsStore);
  protected readonly session = inject(SessionStore);
  private readonly compose = inject(ComposeStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly mailApi = inject(MailApi);

  private readonly searchField = viewChild.required<ElementRef<HTMLInputElement>>("searchField");
  private readonly heading = viewChild<ElementRef<HTMLElement>>("heading");
  private readonly list = viewChild(ContactList);

  protected readonly describeError = describeError;
  protected readonly hints = HINTS;
  protected readonly folderName = folderName;
  protected readonly changeLabels = {
    create: "Anlegen",
    update: "Änderung",
    delete: "Löschen",
  } as const;

  protected readonly title = computed(() => {
    const folder = this.store.selectedFolder();
    return folder ? folderName(folder) : "Alle Kontakte";
  });

  /** Zeile unter der Überschrift: Zahl der Kontakte bzw. Treffer. */
  protected readonly countText = computed(() => {
    const list = this.store.list();
    if (!list) {
      return null;
    }
    if (this.store.searching()) {
      return list.length === 1 ? "1 Treffer" : `${list.length} Treffer`;
    }
    return list.length === 1 ? "1 Kontakt" : `${list.length} Kontakte`;
  });

  protected readonly noSelection = NO_CONTACT_SELECTED;

  protected readonly emptyList = computed(() =>
    emptyContactsView({
      searching: this.store.searching(),
      firstSync: this.store.syncing() && !this.store.lastSync(),
      inFolder: this.store.selectedFolder() !== null,
    }),
  );

  /** Ordnername für die Details, nur wenn es mehr als einen Ordner gibt. */
  protected readonly detailFolderName = computed(() => {
    const detail = this.store.detail.hasValue() ? this.store.detail.value() : null;
    const folders = this.store.folders.hasValue() ? this.store.folders.value() : [];
    const folder = folders.find((f) => f.id === detail?.folderId);
    return folder && folders.length > 1 ? folderName(folder) : null;
  });

  constructor() {
    registerShortcuts({
      contactsNew: () => {
        // Ein offenes Formular bliebe sonst ungespeichert zurück.
        if (this.store.editor()) {
          return false;
        }
        this.store.startCreate();
        return true;
      },
      contactsSearch: () => {
        const field = this.searchField().nativeElement;
        field.focus();
        field.select();
      },
      contactsSync: () => void this.store.syncAll(),
    });
    // Nach Speichern, Abbrechen oder Löschen verschwindet das Formular bzw.
    // die Detailansicht mit dem Fokus; er kehrt dann in die Liste zurück.
    rescueFocus(
      () => [this.store.selectedId(), this.store.editor()],
      () => this.focusList(),
    );
  }

  /** Fokus auf den gewählten Kontakt, ohne ihn auf die Überschrift der Liste. */
  private focusList(): void {
    const id = this.store.selectedId();
    const list = this.list();
    if (id && list) {
      list.focusEntry(id);
    } else {
      this.heading()?.nativeElement.focus();
    }
  }

  ngOnInit(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }

  /** Wechselt in die Mail und öffnet eine neue Mail an `recipient`. */
  protected writeMail(recipient: Recipient): void {
    this.compose.openNewTo([recipient]);
    this.workspace.select("mail");
  }

  protected async openLink(url: string): Promise<void> {
    try {
      await this.mailApi.openLink(url);
    } catch {
      // Ungültige Links lehnt der Kern ab; nichts weiter zu tun.
    }
  }
}

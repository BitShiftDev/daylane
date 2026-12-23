import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { EmptyState } from "../../shared/empty-state";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { AccountTag } from "../account/account-tag";
import { OwnAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { syncOnOpen } from "../account/sync-on-open";
import { AreaNotices } from "../areas/area-notices";
import { onArrival } from "../classic/classic-navigator";
import { ContactHistory } from "../classic/contact-history";
import { PaneDivider } from "../classic/pane-divider";
import { PaneFrame, paneSwitch } from "../classic/pane-frame";
import { PaneStore } from "../classic/pane-store";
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
 * Suche und rechts die Details des gewählten Kontakts samt letzten Mails und
 * nächsten Terminen oder das Formular.
 * „Mail schreiben“ wechselt in die Mail und öffnet dort eine neue Mail an
 * den Kontakt. Abgelehnte Änderungen stehen über der Liste.
 */
@Component({
  selector: "app-contacts-shell",
  imports: [
    AccountTag,
    Icon,
    ContactList,
    ContactDetailPanel,
    ContactForm,
    ContactHistory,
    AreaNotices,
    EmptyState,
    PaneDivider,
  ],
  hostDirectives: [PaneFrame],
  host: { "[class.detail-shown]": "view.detailShown()" },
  templateUrl: "./contacts-shell.html",
  styleUrls: ["../classic/panes.css", "./contacts-shell.css"],
})
export class ContactsShell {
  protected readonly store = inject(ContactsStore);
  private readonly compose = inject(ComposeStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly mailApi = inject(MailApi);

  protected readonly panes = inject(PaneStore);
  protected readonly frame = inject(PaneFrame, { self: true });
  private readonly injector = inject(Injector);

  private readonly searchField = viewChild.required<ElementRef<HTMLInputElement>>("searchField");
  private readonly heading = viewChild<ElementRef<HTMLElement>>("heading");
  private readonly list = viewChild(ContactList);
  private readonly back = viewChild<ElementRef<HTMLElement>>("back");

  /** Was im engen Fenster zu sehen ist: Liste oder Kontakt. */
  protected readonly view = paneSwitch({
    content: () => {
      const editor = this.store.editor();
      return editor ? `editor:${editor.mode}` : this.store.selectedId();
    },
    focusList: () => this.focusList(),
    focusDetail: () => this.back()?.nativeElement.focus(),
  });

  protected readonly describeError = describeError;
  private readonly session = inject(SessionStore);
  protected readonly hints = HINTS;
  protected readonly folderName = folderName;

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
      firstSync: this.store.sync.syncing() && !this.store.sync.lastSync(),
      inFolder: this.store.selectedFolder() !== null,
    }),
  );

  /** Ordnername für die Details, nur wenn es mehr als einen Ordner gibt. */
  protected readonly detailFolderName = computed(() => {
    const detail = this.store.detail.hasValue() ? this.store.detail.value() : null;
    const folders = this.store.folders.hasValue() ? this.store.folders.value() : [];
    const folder = folders.find((f) => f.id === detail?.folderId);
    if (!folder || folders.length < 2) {
      return null;
    }
    const account = this.session.shownName(folder.accountId);
    return account ? `${folderName(folder)} in ${account}` : folderName(folder);
  });

  constructor() {
    syncOnOpen(this.store.sync, inject(OwnAccount));
    registerShortcuts({
      contactsNew: () => {
        // Ein offenes Formular bliebe sonst ungespeichert zurück.
        if (this.store.editor()) {
          return false;
        }
        this.store.startCreate();
        return true;
      },
      contactsSearch: () => this.focusSearch(),
      contactsSync: () => void this.store.sync.syncAll(),
    });
    // Nach Speichern, Abbrechen oder Löschen verschwindet das Formular bzw.
    // die Detailansicht mit dem Fokus; er kehrt dann in die Liste zurück.
    rescueFocus(
      () => [this.store.selectedId(), this.store.editor()],
      () => this.focusList(),
    );
    onArrival({
      view: this.view,
      ready: () => this.store.list() !== null,
      // Ein Formular holt sich den Fokus selbst.
      focus: (at) => {
        if (at === "list" || !this.store.editor()) {
          this.focusList();
        }
      },
    });
  }

  protected openFolder(folderId: string | null): void {
    this.store.selectFolder(folderId);
    // Ein offenes Formular bliebe sonst ungesehen zurück.
    if (!this.store.editor()) {
      this.view.showList();
    }
  }

  protected openContact(id: string): void {
    this.store.select(id);
    this.view.showDetail();
  }

  /** Fokus ins Suchfeld; im engen Fenster kommt dafür erst die Liste zurück. */
  private focusSearch(): boolean {
    if (this.view.detailShown() && this.store.editor()) {
      return false;
    }
    this.view.showList();
    afterNextRender(
      () => {
        const field = this.searchField().nativeElement;
        field.focus();
        field.select();
      },
      { injector: this.injector },
    );
    return true;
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

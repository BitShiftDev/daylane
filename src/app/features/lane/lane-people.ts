import { Component, ElementRef, computed, inject, linkedSignal, viewChild } from "@angular/core";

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
import {
  UNNAMED_CONTACT,
  avatarHue,
  folderName,
  initials,
  secondaryLine,
} from "../contacts/contact-format";
import { ContactForm } from "../contacts/contact-form";
import { emptyContactsView } from "../contacts/contacts-empty";
import { ContactsStore } from "../contacts/contacts-store";
import { PersonPage } from "./person-page";
import { PersonStore } from "./person-store";

/** So viele Personen zeigt das Verzeichnis zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const PEOPLE_STEP = 120;

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

const HINTS = {
  new: hint("Neuer Kontakt", "contactsNew"),
  sync: hint("Abgleichen", "contactsSync"),
  search: hint("Personen filtern", "contactsSearch"),
};

/**
 * Personen: alle Kontakte als Verzeichnis, nach Ordner und Text gefiltert, und
 * die Seite der gewählten Person oder das Kontaktformular an derselben Stelle.
 */
@Component({
  selector: "app-lane-people",
  imports: [AccountTag, AreaNotices, ContactForm, EmptyState, Icon, PersonPage],
  template: `
    @if (store.editor(); as editor) {
      <app-area-notices class="notices" [area]="store" />
      <div class="form"><app-contact-form [editor]="editor" /></div>
    } @else if (people.shown()) {
      <app-person-page />
    } @else {
      <header class="bar">
        <h2 id="people-title" #title tabindex="-1">Personen</h2>
        <input
          #filter
          type="search"
          placeholder="Filtern"
          aria-label="Personen filtern"
          [title]="hints.search.title"
          [attr.aria-keyshortcuts]="hints.search.keys"
          [value]="store.searchText()"
          (input)="store.search(filter.value)"
          (keydown.escape)="store.clearSearch()"
        />
        @if (folders().length > 1) {
          <select aria-label="Kontaktordner" #folder (change)="store.selectFolder(folder.value || null)">
            <option value="" [selected]="!store.selectedFolder()">Alle Kontakte</option>
            @for (f of folders(); track f.id) {
              <option [value]="f.id" [selected]="f.id === store.selectedFolderId()">
                {{ folderName(f) }} ({{ f.contactCount }}){{ inAccount(f.accountId) }}
              </option>
            }
          </select>
        }
        <button
          type="button"
          class="quiet symbol"
          [title]="hints.sync.title"
          [attr.aria-keyshortcuts]="hints.sync.keys"
          [disabled]="store.sync.syncing()"
          (click)="store.sync.syncAll()"
        >
          <dl-icon
            name="refresh"
            [size]="20"
            [label]="store.sync.syncing() ? 'Wird abgeglichen …' : 'Abgleichen'"
          />
        </button>
        <button
          type="button"
          class="primary"
          [title]="hints.new.title"
          [attr.aria-keyshortcuts]="hints.new.keys"
          (click)="store.startCreate()"
        >
          Neuer Kontakt
        </button>
      </header>
      <app-area-notices class="notices" [area]="store" />
      <div class="wide">
        @if (store.list(); as list) {
          @if (list.length > 0) {
            <ul class="people" aria-labelledby="people-title">
              @for (row of rows(); track row.id) {
                <li>
                  <button type="button" [attr.data-id]="row.id" (click)="open(row.id)">
                    <span class="avatar dl-hue" [style.--hue]="row.hue" aria-hidden="true">{{ row.initials }}</span>
                    <b><span>{{ row.name }}</span><app-account-tag [accountId]="row.accountId" /></b>
                    <small>{{ row.secondary }}</small>
                  </button>
                </li>
              }
            </ul>
            @if (list.length > rows().length) {
              <button type="button" class="more" (click)="showMore()">Weitere anzeigen</button>
            }
          } @else {
            <dl-empty-state [view]="empty()" />
          }
        } @else if (store.listError(); as error) {
          <p class="none" role="alert">{{ describeError(error) }}</p>
        }
      </div>
    }
  `,
  styleUrls: ["./lane-page.css", "./lane-people.css"],
})
export class LanePeople {
  protected readonly store = inject(ContactsStore);
  protected readonly people = inject(PersonStore);
  private readonly session = inject(SessionStore);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  private readonly title = viewChild<ElementRef<HTMLElement>>("title");
  private readonly filter = viewChild<ElementRef<HTMLInputElement>>("filter");
  private readonly page = viewChild(PersonPage);

  protected readonly hints = HINTS;
  protected readonly folderName = folderName;
  protected readonly describeError = describeError;

  /** Zuletzt geöffnete Person; dorthin kehrt der Fokus zurück. */
  private lastId: string | null = null;

  protected readonly folders = computed(() =>
    this.store.folders.hasValue() ? this.store.folders.value() : [],
  );
  /** Unter „Alle Konten“ steht hinter einem Ordner, wem er gehört. */
  protected inAccount(accountId: string): string {
    const name = this.session.shownName(accountId);
    return name ? ` in ${name}` : "";
  }
  private readonly limit = linkedSignal({
    source: () => `${this.store.selectedFolderId()}\n${this.store.query()}`,
    computation: () => PEOPLE_STEP,
  });
  protected readonly rows = computed(() =>
    (this.store.list() ?? []).slice(0, this.limit()).map((c) => ({
      id: c.id,
      accountId: c.accountId,
      name: c.name ?? UNNAMED_CONTACT,
      initials: initials(c.name),
      hue: avatarHue(c.email?.toLowerCase() ?? c.id),
      secondary: secondaryLine(c),
    })),
  );
  protected readonly empty = computed(() =>
    emptyContactsView({
      searching: this.store.searching(),
      firstSync: this.store.sync.syncing() && !this.store.sync.lastSync(),
      inFolder: this.store.selectedFolder() !== null,
    }),
  );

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
      contactsSearch: () => {
        const field = this.filter()?.nativeElement;
        field?.focus();
        field?.select();
        // Auf der Seite einer Person gibt es keinen Filter; dann übernimmt das Suchfeld oben.
        return field !== undefined;
      },
      contactsSync: () => void this.store.sync.syncAll(),
      contactsListNext: () => this.step(1),
      contactsListPrevious: () => this.step(-1),
    });
    rescueFocus(
      () => [this.people.shown(), this.people.addresses(), this.store.editor(), this.people.contact()?.id],
      () => this.restoreFocus(),
      () => this.people.shown(),
    );
  }

  protected open(id: string): void {
    this.lastId = id;
    this.people.openContact(id);
  }

  protected showMore(): void {
    this.limit.update((n) => n + PEOPLE_STEP);
  }

  /** Pfeiltasten bewegen den Fokus; geöffnet wird erst mit Enter. */
  private step(offset: 1 | -1): boolean {
    const buttons = [...this.host.querySelectorAll<HTMLElement>("[data-id]")];
    const index = buttons.indexOf(this.host.ownerDocument.activeElement as HTMLElement);
    if (index === -1) {
      return false;
    }
    buttons[index + offset]?.focus();
    return true;
  }

  private restoreFocus(): void {
    if (this.store.editor()) {
      return;
    }
    const page = this.page();
    if (page) {
      page.focus();
      return;
    }
    const row = [...this.host.querySelectorAll<HTMLElement>("[data-id]")].find(
      (el) => el.dataset["id"] === this.lastId,
    );
    (row ?? this.title()?.nativeElement)?.focus();
  }
}

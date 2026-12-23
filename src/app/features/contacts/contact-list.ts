import {
  CdkFixedSizeVirtualScroll,
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
} from "@angular/cdk/scrolling";
import { Component, ElementRef, computed, inject, input, output, viewChild } from "@angular/core";

import { EmptyState, EmptyView } from "../../shared/empty-state";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { focusRow, focusedRowKey, revealRow } from "../../shared/virtual-rows";

import { AccountTag } from "../account/account-tag";
import { UNNAMED_CONTACT, avatarHue, initials, secondaryLine } from "./contact-format";
import type { OwnedContact } from "./contacts-store";

/** Zeilenhöhe in Pixeln; Virtual Scroll braucht sie fest. */
export const CONTACT_ROW_HEIGHT = 56;

/**
 * Kontaktliste mit Namensbild, Name und Mailadresse bzw. Firma; rendert nur
 * die sichtbaren Zeilen. Steht der Fokus in der Liste, wählen die
 * Pfeiltasten den nächsten bzw. vorigen Kontakt.
 */
@Component({
  selector: "app-contact-list",
  imports: [CdkVirtualScrollViewport, CdkFixedSizeVirtualScroll, CdkVirtualForOf, AccountTag, EmptyState],
  template: `
    @if (rows().length === 0) {
      <dl-empty-state [view]="empty()" />
    } @else {
      <cdk-virtual-scroll-viewport [itemSize]="rowHeight" minBufferPx="600" maxBufferPx="1200">
        <ul>
          <li *cdkVirtualFor="let row of rows(); trackBy: trackById" [style.height.px]="rowHeight">
            <button
              type="button"
              [attr.data-key]="row.id"
              [class.selected]="row.id === selectedId()"
              [attr.aria-current]="row.id === selectedId() ? 'true' : null"
              (click)="selected.emit(row.id)"
            >
              <span class="avatar" [style.--hue]="row.hue" aria-hidden="true">{{ row.initials }}</span>
              <span class="name">{{ row.name }}</span>
              <app-account-tag [accountId]="row.accountId" />
              @if (row.secondary) {
                <span class="secondary">{{ row.secondary }}</span>
              }
            </button>
          </li>
        </ul>
      </cdk-virtual-scroll-viewport>
    }
  `,
  styles: `
    :host {
      display: block;
      height: 100%;
    }
    cdk-virtual-scroll-viewport {
      height: 100%;
    }
    ul {
      list-style: none;
      margin: 0;
      padding: 0;
    }
    li {
      box-sizing: border-box;
      padding: 1px 0.5rem;
    }
    button {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      grid-template-rows: auto auto;
      align-content: center;
      column-gap: 0.7rem;
      width: 100%;
      height: 100%;
      padding: 0.4rem 0.6rem;
      border: none;
      border-radius: 10px;
      background: none;
      text-align: left;
    }
    button:hover {
      background: var(--surface);
    }
    button.selected {
      background: var(--selected-bg);
    }
    button:focus-visible {
      outline-offset: -2px;
    }
    .avatar {
      grid-row: 1 / 3;
      display: grid;
      place-items: center;
      width: 2.2rem;
      height: 2.2rem;
      border-radius: 50%;
      background: light-dark(hsl(var(--hue) 55% 88%), hsl(var(--hue) 30% 30%));
      color: light-dark(hsl(var(--hue) 50% 25%), hsl(var(--hue) 60% 88%));
      font-size: 0.8rem;
      font-weight: 600;
    }
    .name,
    .secondary {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .name {
      font-weight: 600;
    }
    app-account-tag {
      grid-row: 1 / 3;
      grid-column: 3;
      align-self: center;
      margin-left: 0.5rem;
    }
    .secondary {
      color: var(--muted);
      font-size: 0.9em;
    }
  `,
})
export class ContactList {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  readonly contacts = input.required<OwnedContact[]>();
  readonly selectedId = input<string | null>(null);
  /** Was die leere Liste zeigt. */
  readonly empty = input<EmptyView>({ icon: "contacts", title: "Keine Kontakte in diesem Ordner" });
  /** Pfeiltasten wählen den Kontakt gleich; sonst wandert nur der Fokus, und Enter wählt. */
  readonly openOnArrow = input(true);
  /** ID des angeklickten Kontakts. */
  readonly selected = output<string>();

  private readonly viewport = viewChild(CdkVirtualScrollViewport);

  protected readonly rowHeight = CONTACT_ROW_HEIGHT;
  protected readonly trackById = (_: number, row: { id: string }) => row.id;

  protected readonly rows = computed(() =>
    this.contacts().map((c) => ({
      id: c.id,
      accountId: c.accountId,
      name: c.name ?? UNNAMED_CONTACT,
      initials: initials(c.name),
      hue: avatarHue(c.id),
      secondary: secondaryLine(c),
    })),
  );

  constructor() {
    registerShortcuts({
      contactsListNext: (event) => this.step(event, 1),
      contactsListPrevious: (event) => this.step(event, -1),
    });
  }

  /** Holt den Fokus auf den Kontakt `id` und scrollt ihn dafür ins Bild. */
  focusEntry(id: string): void {
    const viewport = this.viewport();
    if (viewport) {
      revealRow(viewport, this.contacts().findIndex((c) => c.id === id), this.rowHeight);
    }
    focusRow(this.host, id);
  }

  private step(event: KeyboardEvent, offset: number): boolean {
    const from = focusedRowKey(this.host, event.target);
    if (from === null) {
      return false;
    }
    const ids = this.contacts().map((c) => c.id);
    const index = Math.min(Math.max(ids.indexOf(from) + offset, 0), ids.length - 1);
    const id = ids[index];
    if (this.openOnArrow()) {
      this.selected.emit(id);
    }
    const viewport = this.viewport();
    if (viewport) {
      revealRow(viewport, index, this.rowHeight);
    }
    focusRow(this.host, id);
    return true;
  }
}

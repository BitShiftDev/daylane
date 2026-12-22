import { ListRange } from "@angular/cdk/collections";
import {
  CdkFixedSizeVirtualScroll,
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
} from "@angular/cdk/scrolling";
import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  output,
  untracked,
  viewChild,
} from "@angular/core";
import { toObservable, toSignal } from "@angular/core/rxjs-interop";
import { of, switchMap } from "rxjs";

import { EmptyState, EmptyView } from "../../shared/empty-state";
import { Icon } from "../../shared/icons/icon";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { focusRow, focusedRowKey, revealRow } from "../../shared/virtual-rows";
import { EMPTY_FOLDER } from "./mail-empty";
import { MailListEntry } from "./mail-store";
import { receivedLabel } from "./received-label";
import { conversationSubject } from "./subject";

/** Zeilenhöhe in Pixeln; Virtual Scroll braucht sie fest. */
export const MESSAGE_ROW_HEIGHT = 76;

/**
 * Mailliste eines Ordners, eine Zeile je Konversation oder je Mail; rendert
 * nur die sichtbaren Zeilen. Ein Klick öffnet eine Zeile, Strg+Klick nimmt
 * sie zur Auswahl dazu, Umschalt+Klick wählt bis zu ihr. Steht der Fokus in
 * der Liste, gehen die Pfeiltasten (mit Umschalt: die Auswahl), Pos1, Ende
 * und Strg+A durch die Zeilen; Enter öffnet, die Leertaste nimmt dazu.
 *
 * Für Screenreader eine Listbox mit Mehrfachauswahl. Die Rollen stehen von
 * Hand statt über `ngListbox` aus `@angular/aria`: Das kennt nur gerenderte
 * Optionen und entfernt Werte aus der Auswahl, deren Zeile Virtual Scroll
 * gerade nicht rendert. Weil nur ein Ausschnitt im DOM steht, trägt jede
 * Zeile `aria-setsize` und `aria-posinset`. Den Fokus führt ein
 * „roving tabindex“: Tab erreicht genau eine Zeile, die zuletzt fokussierte
 * bzw. offene, sonst die erste gerenderte.
 */
@Component({
  selector: "app-message-list",
  imports: [
    CdkVirtualScrollViewport,
    CdkFixedSizeVirtualScroll,
    CdkVirtualForOf,
    EmptyState,
    Icon,
  ],
  templateUrl: "./message-list.html",
  styleUrl: "./message-list.css",
})
export class MessageList {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  readonly entries = input.required<MailListEntry[]>();
  readonly selectedKey = input<string | null>(null);
  /** Zeilen einer Mehrfachauswahl. */
  readonly checkedKeys = input<ReadonlySet<string>>(new Set());
  /** Bezugszeitpunkt für „heute“; im Test fest vorgegeben. */
  readonly now = input<Date>(new Date());
  /** Namen der Ordner je ID; gesetzt, zeigt jede Zeile ihren Ordner (Suchtreffer). */
  readonly folderNames = input<ReadonlyMap<string, string> | null>(null);
  /** Was die leere Liste zeigt. */
  readonly empty = input<EmptyView>(EMPTY_FOLDER);
  /** ID der Überschrift, die die Liste benennt. */
  readonly labelledBy = input<string | null>(null);
  /** Pfeiltasten öffnen die Zeile gleich; sonst wandert nur der Fokus, und Enter öffnet. */
  readonly openOnArrow = input(true);
  /** `key` der angeklickten Zeile. */
  readonly selected = output<string>();
  /** Strg+Klick: `key` kommt zur Auswahl dazu oder fällt heraus. */
  readonly toggled = output<string>();
  /** Umschalt+Klick oder Umschalt+Pfeil: Auswahl bis `key`. */
  readonly extended = output<string>();
  /** Strg+A: alle Zeilen. */
  readonly allSelected = output<void>();

  private readonly viewport = viewChild(CdkVirtualScrollViewport);

  /** Zeilen, die Virtual Scroll gerade rendert; `null`, solange es nichts gemeldet hat. */
  private readonly renderedRange = toSignal(
    toObservable(this.viewport).pipe(
      switchMap((viewport) => (viewport ? viewport.renderedRangeStream : of(null))),
    ),
    { initialValue: null as ListRange | null },
  );

  /** Zeile, in der der Fokus zuletzt stand; folgt der offenen Zeile. */
  private readonly activeKey = linkedSignal<string | null, string | null>({
    source: this.selectedKey,
    computation: (key, previous) => key ?? previous?.value ?? null,
  });

  /** Die eine Zeile mit `tabindex="0"`; liegt die aktive außerhalb des gerenderten Ausschnitts, dessen erste. */
  protected readonly tabbableKey = computed(() => {
    const keys = this.entries().map((e) => e.key);
    const active = this.activeKey();
    const index = active === null ? -1 : keys.indexOf(active);
    const range = this.renderedRange();
    if (index !== -1 && (range === null || (index >= range.start && index < range.end))) {
      return active;
    }
    return keys[range?.start ?? 0] ?? null;
  });

  protected readonly rowHeight = MESSAGE_ROW_HEIGHT;
  protected readonly trackByKey = (_: number, row: { key: string }) => row.key;

  protected readonly rows = computed(() => {
    const now = this.now();
    const folders = this.folderNames();
    return this.entries().map((e) => {
      const m = e.latest;
      const subject = e.messageCount > 1 ? conversationSubject(m.subject) : m.subject;
      return {
        key: e.key,
        isRead: e.unreadCount === 0,
        hasAttachments: e.hasAttachments,
        isFlagged: e.isFlagged,
        count: e.messageCount > 1 ? e.messageCount : null,
        from: m.fromName || m.fromAddress || "Unbekannter Absender",
        subject: subject || "(kein Betreff)",
        preview: m.preview ?? "",
        folder: folders ? (folders.get(m.folderId) ?? null) : null,
        isDraft: !!e.draft,
        receivedAt: m.receivedAt,
        received: receivedLabel(m.receivedAt, now),
      };
    });
  });

  constructor() {
    registerShortcuts({
      mailListNext: (event) => this.step(event, 1, false),
      mailListPrevious: (event) => this.step(event, -1, false),
      mailExtendNext: (event) => this.step(event, 1, true),
      mailExtendPrevious: (event) => this.step(event, -1, true),
      mailListFirst: (event) => this.jump(event, 0),
      mailListLast: (event) => this.jump(event, this.entries().length - 1),
      mailSelectAll: (event) => this.selectAll(event),
      mailListOpen: (event) => this.emitFocused(event, this.selected),
      mailListToggle: (event) => this.emitFocused(event, this.toggled),
    });
    // Öffnet sich eine Zeile von außen (Strg+., Meldung), rückt sie ins Bild.
    effect(() => {
      const key = this.selectedKey();
      const viewport = this.viewport();
      if (key && viewport) {
        untracked(() => revealRow(viewport, this.indexOf(key), this.rowHeight));
      }
    });
  }

  /** Ausgewählt im Sinne der Listbox: die Mehrfachauswahl, sonst die offene Zeile. */
  protected isSelected(key: string): boolean {
    const checked = this.checkedKeys();
    return checked.size > 0 ? checked.has(key) : key === this.selectedKey();
  }

  protected noteFocus(event: FocusEvent): void {
    const key = focusedRowKey(this.host, event.target);
    if (key !== null) {
      this.activeKey.set(key);
    }
  }

  protected choose(key: string, event: MouseEvent): void {
    if (event.ctrlKey || event.metaKey) {
      this.toggled.emit(key);
    } else if (event.shiftKey) {
      this.extended.emit(key);
    } else {
      this.selected.emit(key);
    }
  }

  /** Eine Zeile weiter bzw. zurück, von der mit dem Fokus aus. */
  private step(event: KeyboardEvent, offset: number, extend: boolean): boolean {
    const from = focusedRowKey(this.host, event.target);
    if (from === null) {
      return false;
    }
    return this.jump(event, this.indexOf(from) + offset, extend);
  }

  private jump(event: KeyboardEvent, index: number, extend = false): boolean {
    const keys = this.entries().map((e) => e.key);
    if (focusedRowKey(this.host, event.target) === null || keys.length === 0) {
      return false;
    }
    const key = keys[Math.min(Math.max(index, 0), keys.length - 1)];
    if (extend) {
      this.extended.emit(key);
    } else if (this.openOnArrow()) {
      this.selected.emit(key);
    }
    const viewport = this.viewport();
    if (viewport) {
      revealRow(viewport, this.indexOf(key), this.rowHeight);
    }
    focusRow(this.host, key);
    return true;
  }

  /** Enter bzw. Leertaste: meldet die Zeile mit dem Fokus. */
  private emitFocused(event: KeyboardEvent, target: { emit(key: string): void }): boolean {
    const key = focusedRowKey(this.host, event.target);
    if (key === null) {
      return false;
    }
    target.emit(key);
    return true;
  }

  private selectAll(event: KeyboardEvent): boolean {
    if (focusedRowKey(this.host, event.target) === null) {
      return false;
    }
    this.allSelected.emit();
    return true;
  }

  /** Holt den Fokus auf Zeile `key` und scrollt sie dafür ins Bild. */
  focusEntry(key: string): void {
    const viewport = this.viewport();
    if (viewport) {
      revealRow(viewport, this.indexOf(key), this.rowHeight);
    }
    focusRow(this.host, key);
  }

  private indexOf(key: string): number {
    return this.entries().findIndex((e) => e.key === key);
  }
}

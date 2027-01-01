import { ListRange } from "@angular/cdk/collections";
import {
  CdkVirtualForOf,
  CdkVirtualScrollViewport,
  VIRTUAL_SCROLL_STRATEGY,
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

import { Clock } from "../../shared/clock";
import { EmptyState, EmptyView } from "../../shared/empty-state";
import { Icon } from "../../shared/icons/icon";
import { RowScrollStrategy } from "../../shared/row-scroll-strategy";
import { withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { focusRow, focusedRowKey, revealSpan } from "../../shared/virtual-rows";
import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { avatarHue, initials } from "../contacts/contact-format";
import { startMailDrag } from "../lane/mail-drag";
import { MailAction, MessageSummary } from "./mail-api";
import { EMPTY_FOLDER } from "./mail-empty";
import { MailCategories } from "./mail-categories";
import { MailLabels } from "./mail-labels";
import { MailListEntry } from "./mail-store";
import { dayGroup, receivedFull, receivedLabel, timeLabel } from "./received-label";
import { conversationSubject } from "./subject";

/** Höhen in Pixeln; Virtual Scroll braucht sie vorab. */
const ROW_HEIGHT = 76;
const SECTION_HEIGHT = 34;
const OLDER_HEIGHT = 52;

/** So viele Zeilen vor dem Ende meldet die Liste, dass sie mehr braucht. */
const END_MARGIN = 30;

/** Schnellaktion einer Zeile. */
export interface QuickAction {
  key: string;
  action: MailAction;
}

/**
 * Mailliste eines Ordners, eine Zeile je Konversation oder je Mail; rendert
 * nur die sichtbaren Zeilen. Ein Klick öffnet eine Zeile, Strg+Klick nimmt
 * sie zur Auswahl dazu, Umschalt+Klick wählt bis zu ihr. Steht der Fokus in
 * der Liste, gehen die Pfeiltasten (mit Umschalt: die Auswahl), Pos1, Ende
 * und Strg+A durch die Zeilen; Enter öffnet, die Leertaste nimmt dazu. Unter
 * dem Mauszeiger zeigt eine Zeile Schnellaktionen; sie lässt sich ziehen.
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
    AccountTag,
    MailCategories,
    MailLabels,
    CdkVirtualScrollViewport,
    CdkVirtualForOf,
    EmptyState,
    Icon,
  ],
  templateUrl: "./message-list.html",
  styleUrl: "./message-list.css",
  providers: [
    RowScrollStrategy,
    { provide: VIRTUAL_SCROLL_STRATEGY, useExisting: RowScrollStrategy },
  ],
})
export class MessageList {
  protected readonly t = texts.mail.list;

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly clock = inject(Clock);
  private readonly scrolling = inject(RowScrollStrategy);

  readonly entries = input.required<MailListEntry[]>();
  readonly selectedKey = input<string | null>(null);
  /** Zeilen einer Mehrfachauswahl. */
  readonly checkedKeys = input<ReadonlySet<string>>(new Set());
  /** Bezugszeitpunkt für „heute“ statt der Uhr, für Tests. */
  readonly now = input<Date>();
  /** Nach Heute, Gestern und Älter gliedern; nur sinnvoll, wenn die neuesten Zeilen oben stehen. */
  readonly sectioned = input(false);
  /** Ältere Mails kommen noch nach; das steht dann am Ende. */
  readonly olderMissing = input(false);
  /** Ob sich eine Mail kennzeichnen und ziehen lässt. */
  readonly canChange = input<(message: MessageSummary) => boolean>(() => true);
  /** Ob eine Zeile „Archivieren“ bzw. „Löschen“ anbietet. */
  readonly canArchive = input<(entry: MailListEntry) => boolean>(() => false);
  readonly canDelete = input<(entry: MailListEntry) => boolean>((entry) => !entry.draft);
  /** Name des Ordners einer Mail; gesetzt, zeigt ihn jede Zeile (Suchtreffer). */
  readonly folderName = input<((message: MessageSummary) => string | null) | null>(null);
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
  readonly quickAction = output<QuickAction>();
  /** `key` der Zeile, die jemand zu ziehen beginnt. */
  readonly dragStarted = output<string>();
  readonly dragEnded = output<void>();
  /** Das Ende der Liste ist nah; gibt es ältere Mails, ist jetzt Zeit, sie zu laden. */
  readonly endReached = output<void>();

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
    const active = this.activeKey();
    const range = this.renderedRange();
    const rendered = this.items()
      .slice(range?.start ?? 0, range?.end)
      .flatMap((item) => item.row?.key ?? []);
    return active !== null && rendered.includes(active) ? active : (rendered[0] ?? null);
  });

  protected readonly hints = {
    archive: withShortcut(texts.mail.actions.archive, "mailArchive"),
    delete: withShortcut(texts.mail.actions.delete, "mailDelete"),
    flag: withShortcut(texts.mail.actions.flag, "mailFlag"),
    unflag: withShortcut(texts.mail.actions.unflag, "mailFlag"),
  };
  protected readonly trackByKey = (_: number, row: { key: string }) => row.key;

  /** Beginn des heutigen Tages; die Zeilen ändern sich nur mit ihm, nicht jede Minute. */
  private readonly today = computed(() => {
    const now = this.now() ?? this.clock.now();
    return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  });

  protected readonly rows = computed(() => {
    const now = new Date(this.today());
    const folderName = this.folderName();
    const canChange = this.canChange();
    const canArchive = this.canArchive();
    const canDelete = this.canDelete();
    const groups = this.sectioned() ? this.entries().map((e) => dayGroup(e.latest.receivedAt, now)) : [];
    // Steht alles unter „Älter“, sagt die Überschrift nichts.
    const sectioned = groups.some((g) => g !== "older");
    return this.entries().map((e, index) => {
      const m = e.latest;
      const subject = e.messageCount > 1 ? conversationSubject(m.subject) : m.subject;
      const from = m.fromName || m.fromAddress || texts.mail.unknownSender;
      const group = sectioned ? groups[index] : null;
      return {
        key: e.key,
        position: index + 1,
        startsSection: group && group !== groups[index - 1] ? this.t[group] : null,
        accountId: m.accountId,
        canChange: !e.draft && canChange(m),
        canArchive: canArchive(e),
        canDelete: canDelete(e),
        isRead: e.unreadCount === 0,
        hasAttachments: e.hasAttachments,
        isFlagged: e.isFlagged,
        count: e.messageCount > 1 ? e.messageCount : null,
        from,
        initials: initials(from),
        hue: avatarHue(m.fromAddress?.toLowerCase() ?? from),
        subject: subject || texts.common.noSubject,
        preview: m.preview ?? "",
        categories: m.categories,
        labels: e.labels,
        folder: folderName?.(m) ?? null,
        isDraft: !!e.draft,
        receivedAt: m.receivedAt,
        received: group === "yesterday" ? timeLabel(m.receivedAt) : receivedLabel(m.receivedAt, now),
        receivedFull: receivedFull(m.receivedAt),
      };
    });
  });

  /** Was Virtual Scroll rendert: Zeilen, die Überschriften der Abschnitte und der Hinweis am Ende. */
  protected readonly items = computed(() => [
    ...this.rows().flatMap((row) => {
      const item = { key: row.key, height: ROW_HEIGHT, section: null, row };
      return row.startsSection
        ? [
            {
              key: `section:${row.startsSection}`,
              height: SECTION_HEIGHT,
              section: row.startsSection,
              row: null,
            },
            item,
          ]
        : [item];
    }),
    ...(this.olderMissing()
      ? [{ key: "older-missing", height: OLDER_HEIGHT, section: null, row: null }]
      : []),
  ]);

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
    effect(() => this.scrolling.setHeights(this.items().map((item) => item.height)));
    effect(() => {
      const end = this.renderedRange()?.end ?? 0;
      if (end > 0 && end >= this.items().length - END_MARGIN) {
        this.endReached.emit();
      }
    });
    // Öffnet sich eine Zeile von außen (Strg+., Meldung), rückt sie ins Bild.
    effect(() => {
      const key = this.selectedKey();
      if (key && this.viewport()) {
        untracked(() => this.reveal(key));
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

  protected quick(event: MouseEvent, key: string, action: "archive" | "delete" | "flag" | "unflag"): void {
    event.stopPropagation();
    this.quickAction.emit({ key, action: { action } });
  }

  /** Zieht die Zeile oder, wenn sie dazugehört, die ganze Mehrfachauswahl. */
  protected drag(event: DragEvent, key: string, subject: string): void {
    const checked = this.checkedKeys();
    const label = this.host.ownerDocument.createElement("div");
    label.className = "mail-drag-label";
    label.textContent = checked.has(key) ? this.t.dragged(checked.size) : subject;
    this.host.ownerDocument.body.append(label);
    startMailDrag(event, key, label);
    // Der Browser zeichnet das Bild erst nach dem Ereignis ab.
    setTimeout(() => label.remove());
    this.dragStarted.emit(key);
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
    this.focusEntry(key);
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
    this.reveal(key);
    focusRow(this.host, key);
  }

  /** `key` der Zeile, in der der Fokus gerade steht. */
  focusedKey(): string | null {
    return focusedRowKey(this.host, this.host.ownerDocument.activeElement);
  }

  /** Scrollt die Zeile ins Bild, die erste eines Abschnitts samt Überschrift. */
  private reveal(key: string): void {
    const viewport = this.viewport();
    const index = this.items().findIndex((item) => item.row?.key === key);
    if (!viewport || index === -1) {
      return;
    }
    const first = this.items()[index].row?.startsSection ? index - 1 : index;
    revealSpan(viewport, this.scrolling.topOf(first), this.scrolling.topOf(index + 1));
  }

  private indexOf(key: string): number {
    return this.entries().findIndex((e) => e.key === key);
  }
}

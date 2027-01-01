import {
  Component,
  DOCUMENT,
  DestroyRef,
  ElementRef,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { showMenu } from "../../shared/menu-popover";
import { texts } from "../../texts/texts";
import { LabelChanges } from "./label-changes";
import { LabelChoice, LabelState, changeOf, matchingRows, nextState, statesOf } from "./label-choice";
import { MailActionsStore } from "./mail-actions-store";
import { LabelAction } from "./mail-api";
import { MailListEntry, resourceError } from "./mail-store";

/** Wert von `aria-checked` je Zustand. */
const CHECKED = { all: "true", some: "mixed", none: "false" } as const satisfies Record<
  LabelState,
  string
>;

/**
 * Auswahl, welche Labels die gewählten Mails tragen: Suchfeld und darunter alle Labels des
 * Kontos mit Kästchen. Eines, das nur manche Mails tragen, hat einen Strich und ändert nichts,
 * bis es jemand anfasst. Erst „Übernehmen“ wendet alles zusammen an; ein neues Label bekommen die
 * Mails, sobald es angelegt ist, mit allem, was bis dahin gewählt war.
 *
 * Mit der Tastatur: tippen sucht, Pfeiltasten wählen, die Leertaste hakt an, Enter übernimmt.
 * Im Suchfeld hakt Enter erst den obersten Treffer an. Esc schließt.
 */
@Component({
  selector: "app-label-picker",
  imports: [Icon],
  template: `
    <div class="search">
      <dl-icon name="search" [size]="16" />
      <input
        #field
        type="search"
        autocomplete="off"
        [placeholder]="t.search"
        [attr.aria-label]="t.search"
        [value]="query()"
        (input)="query.set(field.value)"
      />
    </div>
    @if (problem(); as problem) {
      <p role="alert">{{ problem }}</p>
    }
    <div class="labels" role="group" [attr.aria-label]="t.title" [attr.aria-busy]="!states()">
      @for (row of rows(); track row.label.id) {
        @let state = stateOf(row.label.id);
        <button
          type="button"
          role="checkbox"
          class="row"
          [attr.aria-checked]="checked[state]"
          [attr.aria-label]="row.label.name"
          [title]="row.label.name"
          [tabindex]="$first ? 0 : -1"
          [disabled]="!states()"
          [style.--depth]="row.depth"
          (click)="toggle(row.label.id)"
        >
          <span class="box" [class.on]="state !== 'none'">
            @if (state === "all") {
              <dl-icon name="check" [size]="14" />
            } @else if (state === "some") {
              <span class="dash"></span>
            }
          </span>
          <span class="swatch" [style.background]="row.label.background"></span>
          <span class="name">{{ row.name }}</span>
        </button>
      } @empty {
        <p class="none">{{ query().trim() ? t.noMatch : t.none }}</p>
      }
    </div>
    <button type="button" class="new" [disabled]="!states()" (click)="create()">
      <dl-icon name="plus" [size]="18" />
      {{ t.newLabel }}
    </button>
    <footer>
      <button type="button" class="primary" [disabled]="!states()" (click)="confirm()">
        {{ t.apply }}
      </button>
      <button type="button" class="quiet" (click)="close()">{{ cancel }}</button>
    </footer>
  `,
  styleUrl: "./label-picker.css",
  host: {
    popover: "manual",
    role: "dialog",
    "[attr.aria-label]": "t.choose",
    "(keydown)": "onKey($event)",
    "(focusout)": "onLeave($event)",
  },
})
export class LabelPicker {
  protected readonly t = texts.mail.labels;
  protected readonly cancel = texts.common.cancel;
  protected readonly checked = CHECKED;

  private readonly actions = inject(MailActionsStore);
  private readonly changes = inject(LabelChanges);
  private readonly destroyRef = inject(DestroyRef);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** Zeilen eines Kontos, denen die Auswahl gilt. */
  readonly entries = input.required<readonly MailListEntry[]>();
  /** Der Knopf, unter dem die Auswahl steht und der danach wieder den Fokus hat. */
  readonly anchor = input.required<HTMLElement>();
  readonly acted = output<LabelAction>();
  readonly closed = output<void>();

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>("field");

  private readonly carried = resource({
    params: () => this.entries(),
    loader: ({ params }) => this.actions.labelsOf(params),
  });
  /** Welche Labels die Mails tragen; `null`, bis es gelesen ist. Ein Abruf dazwischen ändert es mit. */
  protected readonly states = linkedSignal<
    (readonly string[])[] | null,
    ReadonlyMap<string, LabelState> | null
  >({
    source: () => (this.carried.hasValue() ? this.carried.value() : null),
    computation: (labels, previous) => (labels ? statesOf(labels) : (previous?.value ?? null)),
  });
  protected readonly problem = computed(() => {
    const error = resourceError(this.carried.error());
    return error && describeError(error);
  });

  /** Nur, was jemand angefasst hat. */
  private readonly touched = signal<LabelChoice>(new Map());

  protected readonly query = signal("");
  private readonly labels = computed(() => this.actions.labelsFor(this.entries()));
  protected readonly rows = computed(() => matchingRows(this.labels(), this.query()));

  constructor() {
    const document = inject(DOCUMENT);
    const view = document.defaultView!;
    const listening = new AbortController();
    const options = { capture: true, signal: listening.signal };
    // Der Klick daneben schließt; auf dem Knopf selbst soll er nicht gleich wieder öffnen.
    document.addEventListener(
      "pointerdown",
      ({ target }) => {
        if (
          !this.creating() &&
          !this.host.contains(target as Node) &&
          !this.anchor().contains(target as Node)
        ) {
          this.closed.emit();
        }
      },
      options,
    );
    const follow = ({ target }: Event) => {
      if (!(target instanceof Node && this.host.contains(target))) {
        showMenu(this.host, this.anchor());
      }
    };
    view.addEventListener("resize", follow, options);
    view.addEventListener("scroll", follow, options);
    this.destroyRef.onDestroy(() => listening.abort());
    // Erst nach dem Zeichnen hat die Auswahl ihre Größe; die Suche ändert sie.
    afterRenderEffect(() => {
      this.rows();
      this.problem();
      showMenu(this.host, this.anchor());
      // Mit weniger Treffern soll das Suchfeld beim Tippen nicht wandern.
      this.host.style.minHeight ||= `${this.host.getBoundingClientRect().height}px`;
    });
    afterNextRender(() => this.field().nativeElement.focus());
  }

  protected stateOf(id: string): LabelState {
    return this.touched().get(id) ?? this.states()?.get(id) ?? "none";
  }

  protected toggle(id: string): void {
    const before = this.states()?.get(id) ?? "none";
    const next = nextState(this.stateOf(id), before);
    this.touched.update((touched) => {
      const choice = new Map(touched);
      if (next === before) {
        choice.delete(id);
      } else if (next !== "some") {
        choice.set(id, next);
      }
      return choice;
    });
  }

  /** Das Fenster für ein neues Label liegt darüber. */
  private creating(): boolean {
    return this.changes.task() !== null;
  }

  protected create(): void {
    const accountId = this.actions.labelAccount(this.entries());
    if (accountId !== null) {
      const name = this.query().trim();
      const created = (id: string) => this.confirm([id]);
      this.changes.start({ kind: "create", accountId, parentId: null, name, created });
    }
  }

  /** Schließt und gibt den Mails das Gewählte, dazu `created`. */
  protected confirm(created: readonly string[] = []): void {
    // Die Zeilen können inzwischen andere sein.
    if (this.destroyRef.destroyed) {
      return;
    }
    const states = this.states();
    if (!states) {
      return;
    }
    // Was es inzwischen nicht mehr gibt, lässt sich auch nicht mehr vergeben.
    const { add, remove } = changeOf(states, this.touched(), this.labels());
    this.close();
    const given = [...add, ...created];
    if (given.length + remove.length > 0) {
      this.acted.emit({ action: "label", add: given, remove, folderId: null });
    }
  }

  protected close(): void {
    this.anchor().focus({ preventScroll: true });
    this.closed.emit();
  }

  /** Solange die Auswahl offen ist, gelten die Kürzel dahinter nicht. */
  protected onKey(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.isComposing) {
      return;
    }
    const field = this.field().nativeElement;
    const inField = event.target === field;
    const rows = [...this.host.querySelectorAll<HTMLElement>(".row, .new")];
    const index = rows.indexOf(event.target as HTMLElement);
    const consumed = () => event.preventDefault();
    switch (event.key) {
      case "Escape":
        consumed();
        return this.close();
      case "ArrowDown":
        consumed();
        return (inField ? rows[0] : rows[Math.min(index + 1, rows.length - 1)])?.focus();
      case "ArrowUp":
        consumed();
        return (index > 0 ? rows[index - 1] : field).focus();
      case "Enter":
        if (inField && this.query().trim()) {
          consumed();
          if (this.rows().length > 0 && this.states()) {
            this.toggle(this.rows()[0].label.id);
            this.query.set("");
          }
        } else if (inField || (event.target as Element).matches(".row")) {
          consumed();
          this.confirm();
        }
        return;
      case "Home":
      case "End":
        if (index >= 0) {
          consumed();
          rows.filter((row) => row.matches(".row")).at(event.key === "Home" ? 0 : -1)?.focus();
        }
        return;
      default:
        // Weitertippen sucht, auch aus der Liste heraus.
        if (index >= 0 && event.key.length === 1 && event.key !== " " && !event.ctrlKey && !event.metaKey) {
          field.focus();
        }
    }
  }

  /** Mit Tab hinaus schließt die Auswahl; wechselt nur das Fenster, bleibt sie. */
  protected onLeave({ relatedTarget }: FocusEvent): void {
    if (relatedTarget instanceof Node && !this.host.contains(relatedTarget) && !this.creating()) {
      this.closed.emit();
    }
  }
}

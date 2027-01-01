import {
  ApplicationRef,
  Component,
  ComponentRef,
  DOCUMENT,
  DestroyRef,
  ElementRef,
  EnvironmentInjector,
  Service,
  computed,
  createComponent,
  inject,
  input,
  output,
  signal,
} from "@angular/core";

import { Icon } from "./icons/icon";

/** Abstand der Liste zum Fensterrand und zum Feld, in Pixeln. */
const MARGIN = 8;
const GAP = 4;
/** Höher wird die Liste auch mit viel Platz nicht. */
const MAX_HEIGHT = 384;
const PAGE = 10;
/** So lange gehören getippte Buchstaben zu einem Wort. */
const TYPING_MS = 700;

const OPEN_KEYS = new Set([" ", "Enter", "ArrowDown", "ArrowUp", "F4"]);
const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "AltGraph", "Meta"]);

/** Ein Eintrag der Liste. */
interface Row {
  option: HTMLOptionElement;
  label: string;
  disabled: boolean;
  /** Name der `<optgroup>`, in der er steht. */
  group: string | null;
  /** Der erste seiner Gruppe; darüber steht ihr Name. */
  opensGroup: boolean;
}

let nextId = 0;

/** Aufgeklappte Liste eines `<select>`; auf und zu macht sie `SelectMenus`. */
@Component({
  selector: "app-select-menu",
  imports: [Icon],
  template: `
    @for (row of rows(); track row.option; let i = $index) {
      @if (row.opensGroup) {
        <div class="group" aria-hidden="true" (mousedown)="$event.preventDefault()">{{ row.group }}</div>
      }
      <div
        class="option"
        role="option"
        [attr.lang]="row.option.lang || null"
        [id]="optionId(i)"
        [class.active]="i === active()"
        [title]="row.option.title"
        [attr.aria-label]="row.group === null ? null : (row.option.title || row.label) + ', ' + row.group"
        [attr.aria-selected]="row.option === selected()"
        [attr.aria-disabled]="row.disabled || null"
        (mousedown)="$event.preventDefault()"
        (pointermove)="point(i, $event)"
        (click)="choose(i)"
      >
        <span class="label">{{ row.label }}</span>
        @if (row.option === selected()) {
          <dl-icon name="check" [size]="16" />
        }
      </div>
    }
  `,
  styleUrl: "./select-menu.css",
  host: {
    popover: "manual",
    role: "listbox",
    "[id]": "id",
    "[attr.aria-label]": "label()",
  },
})
export class SelectMenu {
  readonly element = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  readonly select = input.required<HTMLSelectElement>();

  readonly chosen = output<HTMLOptionElement>();

  readonly id = `select-menu-${nextId++}`;

  private readonly state = signal<{ rows: Row[]; selected: HTMLOptionElement | null }>({
    rows: [],
    selected: null,
  });
  protected readonly rows = computed(() => this.state().rows);
  protected readonly selected = computed(() => this.state().selected);
  protected readonly active = signal(-1);
  protected readonly label = computed(
    () => this.select().getAttribute("aria-label") ?? this.select().labels[0]?.textContent.trim() ?? null,
  );

  private typed = "";
  private typedAt = 0;

  /** Liest die Einträge neu, etwa weil gerade ein Ordner dazukam; der markierte bleibt es. */
  read(): void {
    const select = this.select();
    const before = this.rows()[this.active()]?.option;
    const selected = select.selectedOptions[0] ?? null;
    const rows = readRows(select);
    this.state.set({ rows, selected });
    const index = (option: HTMLOptionElement | null | undefined) =>
      rows.findIndex((row) => row.option === option && !row.disabled);
    const kept = index(before);
    this.activate(kept >= 0 ? kept : Math.max(index(selected), rows.length > 0 && !selected ? 0 : -1));
  }

  /** Der Fokus bleibt am Feld; welcher Eintrag markiert ist, erfahren Screenreader von dort. */
  private activate(index: number): void {
    this.active.set(index);
    if (index < 0) {
      this.select().removeAttribute("aria-activedescendant");
    } else {
      this.select().setAttribute("aria-activedescendant", this.optionId(index));
    }
  }

  protected optionId(index: number): string {
    return `${this.id}-${index}`;
  }

  /** Nur echte Bewegung zählt: Geht die Liste unter dem ruhenden Zeiger auf, bleibt die Auswahl markiert. */
  protected point(index: number, event: PointerEvent): void {
    if ((event.movementX || event.movementY) && !this.rows()[index].disabled) {
      this.activate(index);
    }
  }

  protected choose(index: number): void {
    const row = this.rows()[index];
    if (row && !row.disabled) {
      this.chosen.emit(row.option);
    }
  }

  chooseActive(): void {
    this.choose(this.active());
  }

  /** Bewegt die Markierung oder springt zum getippten Wort. */
  handleKey(event: KeyboardEvent): void {
    const last = this.rows().length - 1;
    switch (event.key) {
      case "ArrowDown":
        return this.step(this.active() + 1, 1);
      case "ArrowUp":
        return this.step(this.active() - 1, -1);
      case "PageDown":
        return this.step(Math.min(this.active() + PAGE, last), -1);
      case "PageUp":
        return this.step(Math.max(this.active() - PAGE, 0), 1);
      case "Home":
        return this.step(0, 1);
      case "End":
        return this.step(last, -1);
    }
    if (event.key.length === 1) {
      this.jumpTo(event.key, event.timeStamp);
    }
  }

  /** Ob die Leertaste gerade zu einem getippten Wort gehört, statt auszuwählen. */
  isTyping(event: KeyboardEvent): boolean {
    return this.typed !== "" && event.timeStamp - this.typedAt < TYPING_MS;
  }

  /** Markiert den Eintrag oder, ist er gesperrt, den nächsten in Richtung `step`. */
  private step(index: number, step: 1 | -1): void {
    const rows = this.rows();
    while (rows[index]?.disabled) {
      index += step;
    }
    if (rows[index]) {
      this.activate(index);
    }
  }

  private jumpTo(key: string, at: number): void {
    this.typed = at - this.typedAt < TYPING_MS ? this.typed + key : key;
    this.typedAt = at;
    // Derselbe Buchstabe mehrmals geht die Einträge damit der Reihe nach durch.
    const letters = [...this.typed.toLowerCase()];
    const word = letters.every((letter) => letter === letters[0]) ? letters[0] : letters.join("");
    const rows = this.rows();
    const start = this.active() + (word.length === 1 ? 1 : 0);
    for (let i = 0; i < rows.length; i++) {
      const index = (start + i + rows.length) % rows.length;
      if (!rows[index].disabled && rows[index].label.trim().toLowerCase().startsWith(word)) {
        this.activate(index);
        return;
      }
    }
  }

  /** Stellt die Liste unter das Feld, bei zu wenig Platz darüber. */
  place(): void {
    const { style } = this.element;
    const anchor = this.select().getBoundingClientRect();
    style.minWidth = `${anchor.width}px`;
    style.maxHeight = `${MAX_HEIGHT}px`;
    const { width, height } = this.element.getBoundingClientRect();
    const below = window.innerHeight - anchor.bottom - GAP - MARGIN;
    const above = anchor.top - GAP - MARGIN;
    const under = height <= below || below >= above;
    style.maxHeight = `${Math.min(MAX_HEIGHT, under ? below : above)}px`;
    style.top = under ? `${anchor.bottom + GAP}px` : "auto";
    style.bottom = under ? "auto" : `${window.innerHeight - anchor.top + GAP}px`;
    style.left = `${Math.max(MARGIN, Math.min(anchor.left, window.innerWidth - width - MARGIN))}px`;
  }

  /** Rollt nur die Liste, nicht die Seite dahinter wie `scrollIntoView`. */
  revealActive(): void {
    const option = this.element.querySelector<HTMLElement>(".active");
    if (!option) {
      return;
    }
    const list = this.element.getBoundingClientRect();
    const box = option.getBoundingClientRect();
    if (box.top < list.top + GAP) {
      this.element.scrollTop -= list.top + GAP - box.top;
    } else if (box.bottom > list.bottom - GAP) {
      this.element.scrollTop += box.bottom - list.bottom + GAP;
    }
  }
}

function readRows(select: HTMLSelectElement): Row[] {
  let previous: HTMLOptGroupElement | null = null;
  return [...select.options]
    .filter((option) => !option.hidden)
    .map((option) => {
      const parent = option.closest("optgroup");
      const opensGroup = parent !== null && parent !== previous;
      previous = parent;
      return {
        option,
        label: option.label,
        disabled: option.disabled || !!parent?.disabled,
        group: parent?.label ?? null,
        opensGroup,
      };
    });
}

/**
 * Klappt jedes `<select>` der App mit einer eigenen Liste auf. Die von
 * WebKitGTK zeichnet das GTK-Design des Systems: Sie kennt weder die
 * Farbrollen noch die Einstellung „Design“ und war im dunklen Daylane weiß.
 *
 * Das Feld selbst bleibt das des Browsers, samt Wert, Formularbindung und
 * Fokus. Es genügt deshalb ein Listener am Dokument; einzelne Felder müssen
 * nichts einbinden.
 */
@Service()
export class SelectMenus {
  private readonly document = inject(DOCUMENT);
  private readonly app = inject(ApplicationRef);
  private readonly injector = inject(EnvironmentInjector);

  private menu: ComponentRef<SelectMenu> | null = null;
  /** Meldet ab, was nur bei offener Liste nötig ist. */
  private release: AbortController | null = null;

  constructor() {
    const listening = new AbortController();
    const options = { capture: true, signal: listening.signal };
    this.document.addEventListener("mousedown", (event) => this.onMouseDown(event), options);
    this.document.addEventListener("keydown", (event) => this.onKeyDown(event), options);
    inject(DestroyRef).onDestroy(() => {
      listening.abort();
      this.close();
    });
  }

  open(select: HTMLSelectElement): void {
    this.close();
    const menu = createComponent(SelectMenu, { environmentInjector: this.injector });
    this.menu = menu;
    this.app.attachView(menu.hostView);
    menu.setInput("select", select);
    menu.instance.chosen.subscribe((option) => this.choose(option));
    menu.instance.read();

    // Hinter einem modalen Dialog wäre die Liste gesperrt, deshalb in ihn hinein.
    (select.closest("dialog") ?? this.document.body).append(menu.location.nativeElement);
    select.focus({ preventScroll: true });
    select.setAttribute("aria-expanded", "true");
    select.setAttribute("aria-controls", menu.instance.id);
    this.show();
    this.watch(select);
  }

  close(): void {
    const menu = this.menu;
    if (!menu) {
      return;
    }
    this.menu = null;
    this.release?.abort();
    this.release = null;
    const select = menu.instance.select();
    for (const name of ["aria-expanded", "aria-controls", "aria-activedescendant"]) {
      select.removeAttribute(name);
    }
    menu.destroy();
    menu.instance.element.remove();
  }

  /** Zeichnet die Liste und stellt sie ans Feld. */
  private show(): void {
    const menu = this.menu;
    if (!menu) {
      return;
    }
    menu.changeDetectorRef.detectChanges();
    const { element } = menu.instance;
    // jsdom kennt keine Popover.
    if (typeof element.showPopover === "function" && !element.matches(":popover-open")) {
      element.showPopover();
    }
    menu.instance.place();
    menu.instance.revealActive();
  }

  /** Hält die offene Liste am Feld und schließt sie, wenn das Feld verschwindet. */
  private watch(select: HTMLSelectElement): void {
    this.release = new AbortController();
    const { signal } = this.release;
    const view = this.document.defaultView!;
    const follow = (event: Event) => {
      const menu = this.menu?.instance;
      if (menu && event.target !== menu.element) {
        const { top, bottom } = select.getBoundingClientRect();
        if (bottom < 0 || top > view.innerHeight) {
          this.close();
        } else {
          menu.place();
        }
      }
    };
    view.addEventListener("scroll", follow, { capture: true, signal });
    view.addEventListener("resize", follow, { signal });
    view.addEventListener("blur", (event) => event.target === view && this.close(), { signal });

    const changes = new MutationObserver((records) => {
      if (!select.isConnected || select.disabled) {
        this.close();
      } else if (records.some((record) => select.contains(record.target))) {
        this.menu?.instance.read();
        this.show();
      }
    });
    changes.observe(this.document.body, { childList: true, characterData: true, subtree: true });
    signal.addEventListener("abort", () => changes.disconnect());
  }

  private choose(option: HTMLOptionElement): void {
    const select = this.menu!.instance.select();
    this.close();
    select.focus({ preventScroll: true });
    if (!option.selected) {
      option.selected = true;
      select.dispatchEvent(new Event("input", { bubbles: true }));
      select.dispatchEvent(new Event("change", { bubbles: true }));
    }
  }

  private onMouseDown(event: MouseEvent): void {
    const target = event.target as Element;
    const opened = this.menu?.instance;
    if (opened?.element.contains(target)) {
      return;
    }
    this.close();
    const select = event.button === 0 ? selectAt(target) : null;
    if (select) {
      // Sonst klappt WebKitGTK zusätzlich seine eigene Liste auf.
      event.preventDefault();
      if (select !== opened?.select()) {
        this.open(select);
      }
    }
  }

  private onKeyDown(event: KeyboardEvent): void {
    if (event.isComposing || MODIFIER_KEYS.has(event.key)) {
      return;
    }
    const menu = this.menu?.instance;
    if (!menu) {
      const select = OPEN_KEYS.has(event.key) && !event.ctrlKey && !event.metaKey && selectAt(event.target);
      if (select) {
        consume(event);
        this.open(select);
      }
      return;
    }
    if (event.key === "Tab") {
      // Übernimmt wie die Liste des Browsers; der Fokus wandert danach von selbst weiter.
      menu.chooseActive();
      this.close();
      return;
    }
    if (event.ctrlKey || event.metaKey) {
      this.close();
      return;
    }
    consume(event);
    if (event.key === "Escape" || event.key === "F4") {
      this.close();
    } else if (event.key === "Enter" || (event.key === " " && !menu.isTyping(event))) {
      menu.chooseActive();
    } else {
      menu.handleKey(event);
      this.menu!.changeDetectorRef.detectChanges();
      menu.revealActive();
    }
  }
}

/** Das Feld unter dem Ereignis, wenn es sich aufklappen lässt. */
function selectAt(target: EventTarget | null): HTMLSelectElement | null {
  const select = target instanceof Element ? target.closest("select") : null;
  return select && !select.disabled && !select.multiple && select.size <= 1 ? select : null;
}

/** Die Taste gilt nur der Liste: kein Kürzel, kein Absenden, kein Schließen des Dialogs. */
function consume(event: KeyboardEvent): void {
  event.preventDefault();
  event.stopPropagation();
}

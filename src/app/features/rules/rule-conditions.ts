import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  model,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import {
  MAX_GROUP_LEVEL,
  RuleGroup,
  RuleNode,
  RuleTest,
  isComplete,
  isGroup,
  isTextField,
  newGroup,
  newTest,
} from "./rule-draft";
import {
  ADDRESSINGS,
  ATTACHMENTS,
  CONTACTS,
  Choice,
  FIELDS,
  IMPORTANCES,
  SENDERS,
  matchingsFor,
} from "./rule-text";
import type { GroupMode } from "./rules-api";
import { TextValues } from "./text-values";

const MAIN_MODES: readonly Choice<GroupMode>[] = [
  { value: "all", label: "alle Bedingungen zutreffen" },
  { value: "any", label: "mindestens eine Bedingung zutrifft" },
];
const SUB_MODES: readonly Choice<GroupMode>[] = [
  { value: "all", label: "alles davon trifft zu" },
  { value: "any", label: "mindestens eins davon trifft zu" },
  { value: "none", label: "nichts davon trifft zu" },
];

/**
 * Eine Gruppe von Bedingungen oder Ausnahmen: Zeilen mit Feld, Vergleich und
 * Text, dazwischen Untergruppen, die wieder so aussehen.
 */
@Component({
  selector: "app-rule-conditions",
  imports: [Icon, TextValues],
  template: `
    @if (modes(); as modes) {
      <select
        #mode
        class="mode"
        [attr.aria-label]="level() ? 'Wie viel davon zutreffen muss' : 'Wie viele Bedingungen zutreffen müssen'"
        (change)="setMode(mode.value)"
      >
        @for (option of modes; track option.value) {
          <option [value]="option.value" [selected]="option.value === group().mode">
            {{ option.label }}
          </option>
        }
      </select>
    }
    @if (group().items.length > 0) {
      <div class="items">
        @for (item of group().items; track item.key; let i = $index, first = $first) {
          @let number = path() + (i + 1);
          @if (isGroup(item)) {
            <div class="item" role="group" [attr.aria-label]="'Gruppe ' + number">
              <span class="link" aria-hidden="true">{{ first ? "" : link() }}</span>
              <app-rule-conditions
                class="sub"
                [level]="level() + 1"
                [path]="number + '.'"
                [showMissing]="showMissing()"
                [group]="item"
                (groupChange)="replace($event)"
              />
              <button type="button" class="quiet remove" (click)="remove(item)">
                <dl-icon name="close" [size]="16" [label]="'Gruppe ' + number + ' entfernen'" />
              </button>
            </div>
          } @else {
            <div class="item" role="group" [attr.aria-label]="noun() + ' ' + number">
              <span class="link" aria-hidden="true">{{ first ? "" : link() }}</span>
              <select
                #field
                aria-label="Was geprüft wird"
                (change)="setField(item, field.value)"
              >
                @for (option of fields; track option.value) {
                  <option [value]="option.value" [selected]="option.value === item.field">
                    {{ option.label }}
                  </option>
                }
              </select>
              @let choices = choicesFor(item);
              <select
                #choice
                aria-label="Vergleich"
                (change)="setChoice(item, choice.selectedIndex)"
              >
                @for (option of choices; track option.value) {
                  <option [selected]="option.value === current(item)">{{ option.label }}</option>
                }
              </select>
              <button type="button" class="quiet remove" (click)="remove(item)">
                <dl-icon name="close" [size]="16" [label]="noun() + ' ' + number + ' entfernen'" />
              </button>
              @if (isTextField(item.field)) {
                <app-text-values
                  label="Text"
                  [placeholder]="placeholder(item)"
                  [invalid]="showMissing() && !isComplete(item)"
                  [values]="item.values"
                  (valuesChange)="patch(item, { values: $event })"
                  [pending]="item.pending"
                  (pendingChange)="patch(item, { pending: $event })"
                />
              } @else if (item.field === "sender") {
                <p class="hint">
                  Daylane erkennt das an der Adresse, etwa „noreply“ oder „newsletter“.
                </p>
              }
            </div>
          }
        }
      </div>
    }
    <div class="adds">
      <button type="button" class="quiet add" [attr.aria-label]="noun() + ' hinzufügen'" (click)="add()">
        <dl-icon name="plus" [size]="16" />
        {{ noun() }}
      </button>
      @if (level() < MAX_GROUP_LEVEL) {
        <button
          type="button"
          class="quiet"
          aria-label="Gruppe hinzufügen"
          title="Mehrere Bedingungen, die zusammen beurteilt werden"
          (click)="addGroup()"
        >
          <dl-icon name="plus" [size]="16" />
          Gruppe
        </button>
      }
    </div>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      gap: 0.6rem;
      min-width: 0;
    }
    :host(.sub) {
      container-type: inline-size;
      padding: 0.6rem 0.6rem 0.35rem;
      border: 1px solid var(--line);
      border-radius: 10px;
      background: color-mix(in srgb, var(--text) 3%, transparent);
    }
    .items {
      display: flex;
      flex-direction: column;
      gap: 0.75rem;
    }
    .item {
      display: grid;
      grid-template-columns: 2.4rem minmax(0, 1fr) minmax(0, 1fr) auto;
      gap: 0.4rem 0.5rem;
      align-items: center;
    }
    .link {
      color: var(--muted);
    }
    .item > .sub {
      grid-area: 1 / 2 / auto / -1;
    }
    .item:has(> .sub) {
      align-items: start;
    }
    .item:has(> .sub) > .link {
      padding-top: 0.9rem;
    }
    /* In der Ecke der Gruppe, damit tiefere Ebenen nicht schmaler werden als nötig. */
    .item:has(> .sub) > .remove {
      grid-area: 1 / 4;
      margin: 0.6rem 0.6rem 0 0;
    }
    :host(.sub) > .mode {
      max-width: calc(100% - 2.5rem);
    }
    @container (width < 21rem) {
      .item:not(:has(> .sub)) {
        grid-template-columns: 2.4rem minmax(0, 1fr) auto;
      }
      .item:not(:has(> .sub)) > :is(select + select, app-text-values, .hint) {
        grid-column: 2;
      }
      .item > select + select {
        grid-row: 2;
      }
      .item > select ~ .remove {
        grid-area: 1 / 3;
      }
    }
    select {
      min-width: 0;
      padding: 0.35rem 0.55rem;
      border: 1px solid var(--line);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
      font: inherit;
    }
    select:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    .mode {
      align-self: flex-start;
      max-width: 100%;
    }
    app-text-values,
    .hint {
      grid-column: 2 / 4;
    }
    .hint {
      margin: 0;
      color: var(--muted);
      font-size: 0.92em;
    }
    .remove {
      display: inline-flex;
      padding: 0.45rem;
    }
    .adds {
      display: flex;
      flex-wrap: wrap;
      gap: 0.25rem;
      margin: -0.25rem 0 0 2rem;
    }
    .adds:first-child {
      margin-top: 0;
    }
    .adds button {
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      padding-inline: 0.7rem;
      color: var(--accent);
    }
    :host-context([data-layout="lane"]) select {
      min-height: 2.75rem;
      border-radius: 10px;
    }
  `,
})
export class RuleConditions {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly injector = inject(Injector);

  readonly group = model.required<RuleGroup>();
  /** „Bedingung“ oder „Ausnahme“. */
  readonly noun = input("Bedingung");
  /** 0 für die äußerste Gruppe. */
  readonly level = input(0);
  /** Nummer der Gruppe vor den Nummern ihrer Teile, etwa „2.“. */
  readonly path = input("");
  /** Fehlende Texte hervorheben, etwa nach einem Versuch zu speichern. */
  readonly showMissing = input(false);

  protected readonly fields = FIELDS;
  protected readonly MAX_GROUP_LEVEL = MAX_GROUP_LEVEL;
  protected readonly isGroup = isGroup;
  protected readonly isTextField = isTextField;
  protected readonly isComplete = isComplete;

  /** Auswahl, wie die Teile zusammenwirken; `null`, wo es nichts zu wählen gibt. */
  protected readonly modes = computed(() => {
    const { mode, items } = this.group();
    if (this.level() > 0) {
      return SUB_MODES;
    }
    // Ausnahmen gelten jede für sich.
    return mode !== "none" && items.length > 1 ? MAIN_MODES : null;
  });

  protected readonly link = computed(() => (this.group().mode === "all" ? "und" : "oder"));

  protected choicesFor(test: RuleTest): readonly Choice<string | boolean>[] {
    switch (test.field) {
      case "addressed":
        return ADDRESSINGS;
      case "attachments":
        return ATTACHMENTS;
      case "importance":
        return IMPORTANCES;
      case "contact":
        return CONTACTS;
      case "sender":
        return SENDERS;
      default:
        return matchingsFor(test.field);
    }
  }

  protected current(test: RuleTest): string | boolean {
    return isTextField(test.field) ? test.matching : test[test.field];
  }

  protected placeholder(test: RuleTest): string {
    switch (test.field) {
      case "subject":
        return "Text im Betreff";
      case "body":
        return "Text in der Mail";
      default:
        return test.matching === "domain" ? "firma.de" : "Name oder Adresse";
    }
  }

  protected setMode(value: string): void {
    const mode = SUB_MODES.find((m) => m.value === value)?.value;
    if (mode) {
      this.group.update((group) => ({ ...group, mode }));
    }
  }

  protected setField(test: RuleTest, value: string): void {
    const field = FIELDS.find((f) => f.value === value)?.value;
    if (field) {
      const fits = !isTextField(field) || matchingsFor(field).some((m) => m.value === test.matching);
      this.patch(test, { field, matching: fits ? test.matching : "contains" });
    }
  }

  protected setChoice(test: RuleTest, index: number): void {
    const value = this.choicesFor(test)[index]?.value;
    if (value !== undefined) {
      this.patch(test, { [isTextField(test.field) ? "matching" : test.field]: value });
    }
  }

  protected patch(test: RuleTest, change: Partial<RuleTest>): void {
    this.setItems((items) =>
      items.map((item) => (item.key === test.key ? { ...item, ...change } : item)),
    );
  }

  /** Eine Untergruppe, deren letzte Zeile entfernt wurde, verschwindet mit. */
  protected replace(sub: RuleGroup): void {
    if (sub.items.length === 0) {
      this.remove(sub);
    } else {
      this.setItems((items) => items.map((item) => (item.key === sub.key ? sub : item)));
    }
  }

  protected add(): void {
    this.setItems((items) => [...items, newTest()]);
    this.focusAfterRender(":scope > .items > :last-child select");
  }

  /** Eine Gruppe lohnt sich nur, wenn sie anders zählt als die äußere. */
  protected addGroup(): void {
    const mode = this.group().mode === "all" ? "any" : "all";
    this.setItems((items) => [...items, newGroup(mode, [newTest()])]);
    this.focusAfterRender(":scope > .items > :last-child select");
  }

  protected remove(node: RuleNode): void {
    this.setItems((items) => items.filter((item) => item.key !== node.key));
    this.focusAfterRender(":scope > .adds > .add");
  }

  private setItems(change: (items: RuleNode[]) => RuleNode[]): void {
    this.group.update((group) => ({ ...group, items: change(group.items) }));
  }

  private focusAfterRender(selector: string): void {
    afterNextRender(() => this.host.querySelector<HTMLElement>(selector)?.focus(), {
      injector: this.injector,
    });
  }
}

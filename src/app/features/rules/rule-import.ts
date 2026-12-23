import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  input,
  output,
  signal,
  viewChild,
} from "@angular/core";

import { type CommandError, describeError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { moveTargets } from "../mail/folder-tree";
import type { FolderSummary } from "../mail/mail-api";
import { describeThen, describeWhen } from "./rule-text";
import { type ReadRule, type RuleDefinition, type RuleToLoad, RulesApi } from "./rules-api";
import { RulesStore } from "./rules-store";

/** So groß darf eine Datei sein; Spiegel von `MAX_SIZE` in `rule_file.rs`. */
const MAX_SIZE = 5 * 1024 * 1024;

/** Eine Regel aus der Datei und was mit ihr geschehen soll. */
interface Row {
  rule: ReadRule;
  chosen: boolean;
  /** Ersatz für den Ordner, den es hier nicht gibt. */
  folderId: string | null;
}

/** Regeln aus einer Datei laden: Datei wählen, ansehen, was drin ist, dann laden. */
@Component({
  selector: "app-rule-import",
  template: `
    <h3 #title tabindex="-1">Regeln aus einer Datei laden</h3>
    <div class="file">
      <input
        #file
        type="file"
        class="visually-hidden"
        tabindex="-1"
        aria-label="Gesicherte Datei"
        accept=".json,application/json"
        (change)="read(file)"
      />
      <button type="button" (click)="file.click()">Datei wählen …</button>
      <span>{{ fileName() ?? "Eine Datei, die Daylane gesichert hat" }}</span>
    </div>
    @if (error(); as error) {
      <p class="error" role="alert">{{ describeError(error) }}</p>
    }
    <!-- Steht immer da, sonst sagen Screenreader den ersten Text nicht an. -->
    <p role="status" [class.visually-hidden]="!rows()">{{ summary() }}</p>
    @if (rows(); as rows) {
      @if (rows.length > 0) {
        <ul aria-label="Regeln in der Datei">
          @for (row of rows; track $index; let i = $index) {
            <li>
              <label class="rule">
                <input
                  #chosen
                  type="checkbox"
                  [checked]="row.chosen"
                  [disabled]="row.rule.problem !== null"
                  (change)="patch(i, { chosen: chosen.checked })"
                />
                <span class="text">
                  <span class="name">{{ row.rule.name }}{{ row.rule.enabled ? "" : " (pausiert)" }}</span>
                  @if (row.rule.definition; as definition) {
                    <span class="hint">{{ describeWhen(definition) }}</span>
                    <span class="hint">Dann {{ describeThen(withFolder(definition, row.folderId), folders()) }}</span>
                  }
                  @if (row.rule.problem; as problem) {
                    <span class="problem">Lässt sich nicht laden: {{ problem }}</span>
                  } @else if (row.rule.known) {
                    <span class="hint">Gibt es hier schon.</span>
                  }
                </span>
              </label>
              @if (row.rule.missingFolder !== null && !row.rule.problem) {
                <label class="folder">
                  <span>{{ missing(row.rule.missingFolder) }}</span>
                  <select
                    #folder
                    [attr.aria-invalid]="row.chosen && !row.folderId ? 'true' : null"
                    (change)="patch(i, { folderId: folder.value || null })"
                  >
                    <option value="" [selected]="!row.folderId">Anderen Ordner wählen …</option>
                    @for (target of targets(); track target.id) {
                      <option [value]="target.id" [selected]="target.id === row.folderId">
                        {{ target.label }}
                      </option>
                    }
                  </select>
                </label>
              }
            </li>
          }
        </ul>
        @if (unassigned() > 0) {
          <p class="hint">
            Wähle für jede angehakte Regel einen Ordner oder nimm den Haken weg.
          </p>
        }
      }
    }
    <div class="buttons">
      <button type="button" class="primary" [disabled]="!ready()" [attr.aria-disabled]="loading()" (click)="load()">
        {{ chosen().length > 0 ? count(chosen().length) + " laden" : "Laden" }}
      </button>
      <button type="button" class="quiet" (click)="closed.emit(null)">Abbrechen</button>
    </div>
  `,
  styleUrl: "./rule-import.css",
})
export class RuleImport {
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly store = inject(RulesStore);

  readonly folders = input.required<readonly FolderSummary[]>();
  /** So viele Regeln sind dazugekommen, `null` nach „Abbrechen“. */
  readonly closed = output<number | null>();

  private readonly title = viewChild.required<ElementRef<HTMLElement>>("title");

  protected readonly fileName = signal<string | null>(null);
  protected readonly rows = signal<Row[] | null>(null);
  protected readonly error = signal<CommandError | null>(null);
  protected readonly loading = signal(false);

  protected readonly targets = computed(() => {
    const inbox = this.folders().find((f) => f.role === "inbox");
    return moveTargets(this.folders(), inbox?.id ?? null);
  });
  protected readonly chosen = computed(() => (this.rows() ?? []).filter((r) => r.chosen));
  /** Angehakte Regeln, denen noch ein Ordner fehlt. */
  protected readonly unassigned = computed(
    () => this.chosen().filter((r) => r.rule.missingFolder !== null && !r.folderId).length,
  );
  protected readonly ready = computed(
    () => this.chosen().length > 0 && this.unassigned() === 0,
  );
  protected readonly summary = computed(() => {
    const total = this.rows()?.length;
    if (total === undefined) {
      return "";
    }
    return total === 0
      ? "In der Datei sind keine Regeln."
      : `Die Datei enthält ${ruleCount(total)}. Geladene Regeln kommen ans Ende der Liste.`;
  });

  protected readonly describeError = describeError;
  protected readonly describeWhen = describeWhen;
  protected readonly describeThen = describeThen;
  protected readonly withFolder = withFolder;
  protected readonly count = ruleCount;

  constructor() {
    afterNextRender(() => {
      this.title().nativeElement.focus({ preventScroll: true });
      this.title().nativeElement.scrollIntoView?.({ block: "nearest" });
    });
  }

  protected missing(path: string): string {
    return path
      ? `Den Ordner „${path}“ gibt es hier nicht.`
      : "Der Zielordner fehlte schon beim Sichern.";
  }

  protected patch(index: number, change: Partial<Row>): void {
    this.rows.update((rows) => rows && rows.map((r, i) => (i === index ? { ...r, ...change } : r)));
  }

  protected async read(field: HTMLInputElement): Promise<void> {
    const file = field.files?.[0];
    this.fileName.set(file?.name ?? null);
    this.rows.set(null);
    this.error.set(null);
    if (!file) {
      return;
    }
    if (file.size > MAX_SIZE) {
      this.error.set({
        kind: "invalid",
        message: "Die Datei ist zu groß für eine Sicherung von Regeln.",
      });
      return;
    }
    try {
      const rules = await this.api.readRules(this.session.requireAccountId(), await file.text());
      // Inzwischen kann jemand eine andere Datei gewählt haben.
      if (field.files?.[0] === file) {
        this.rows.set(
          rules.map((rule) => ({
            rule,
            chosen: rule.problem === null && !rule.known,
            folderId: null,
          })),
        );
      }
    } catch (error) {
      if (field.files?.[0] === file) {
        this.error.set(toCommandError(error));
      }
    }
  }

  protected async load(): Promise<void> {
    if (!this.ready() || this.loading()) {
      return;
    }
    const rules = this.chosen().flatMap(({ rule, folderId }): RuleToLoad[] =>
      rule.definition
        ? [
            {
              name: rule.name,
              enabled: rule.enabled,
              definition: withFolder(rule.definition, folderId),
            },
          ]
        : [],
    );
    this.loading.set(true);
    this.error.set(null);
    try {
      this.closed.emit(await this.store.import(rules));
    } catch (error) {
      this.error.set(toCommandError(error));
    } finally {
      this.loading.set(false);
    }
  }
}

/** Setzt den gewählten Ordner ein, wo der aus der Datei fehlt. */
function withFolder(definition: RuleDefinition, folderId: string | null): RuleDefinition {
  return {
    ...definition,
    actions: definition.actions.map((a) =>
      a.action === "move" && !a.folderId ? { ...a, folderId: folderId ?? "" } : a,
    ),
  };
}

/** „1 Regel“, „12 Regeln“. */
export function ruleCount(count: number): string {
  return `${count.toLocaleString("de-DE")} ${count === 1 ? "Regel" : "Regeln"}`;
}

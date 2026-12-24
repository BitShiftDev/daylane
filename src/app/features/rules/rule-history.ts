import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  viewChild,
} from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { ClassicNavigator } from "../classic/classic-navigator";
import { LaneNavigator } from "../lane/lane-navigator";
import { MailActionsStore } from "../mail/mail-actions-store";
import type { MessageSummary } from "../mail/mail-api";
import { MailStore, resourceError } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { SettingsStore } from "../settings/settings-store";
import { RuleHistoryEntry } from "./rule-history-entry";
import { RuleJobStore } from "./rule-job-store";
import { mailCount } from "./rule-text";
import { MailRule, RuleEntry, RuleHistory as History, RuleRun, RulesApi } from "./rules-api";

/** So viele Einträge zeigt der Verlauf zuerst und mit jedem „Ältere anzeigen“ mehr. */
const STEP = 50;
/** So viele Mails eines Laufs zeigt der Verlauf einzeln. */
const RUN_LIMIT = 200;

/** Was die Regeln getan haben, mit „Rückgängig“ für einzelne Mails und ganze Durchgänge. */
@Component({
  selector: "app-rule-history",
  imports: [Icon, RuleHistoryEntry],
  template: `
    <div class="head">
      <h3 #title tabindex="-1">Verlauf</h3>
      @if (rules().length > 1) {
        <select #rule aria-label="Welche Regel" (change)="ruleId.set(rule.value || null)">
          <option value="" [selected]="!ruleId()">Alle Regeln</option>
          @for (option of rules(); track option.id) {
            <option [value]="option.id" [selected]="option.id === ruleId()">{{ option.name }}</option>
          }
        </select>
      }
      <button type="button" class="quiet" (click)="closed.emit()">Schließen</button>
    </div>
    <p class="hint">
      Einträge bleiben 90 Tage oder bis es die Mail nicht mehr gibt. Rückgängig machen lässt sich
      alles, was seitdem niemand verändert hat.
    </p>
    @if (actions.error(); as error) {
      <div class="notice" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet symbol" (click)="dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (problem(); as text) {
      <p role="alert">{{ text }}</p>
    } @else if (shown(); as history) {
      <ol>
        @for (item of history.items; track item.kind === "run" ? item.run.id : item.entry.id) {
          <li>
            @if (item.kind === "mail") {
              <app-rule-history-entry
                [entry]="item.entry"
                [undoing]="undoing() === item.entry.id"
                (opened)="open($event)"
                (undone)="undo(item.entry)"
              />
            } @else {
              @let run = item.run;
              <div class="run">
                <button
                  type="button"
                  class="quiet symbol"
                  [id]="'rule-run-' + run.id"
                  [attr.aria-describedby]="'rule-run-text-' + run.id"
                  [attr.aria-expanded]="openRun() === run.id"
                  (click)="toggle(run)"
                >
                  <dl-icon
                    name="chevron-right"
                    [class.open]="openRun() === run.id"
                    [size]="16"
                    [label]="'Mails dieses Durchgangs zeigen'"
                  />
                </button>
                <div class="text" [id]="'rule-run-text-' + run.id">
                  <p>
                    <b>{{ count(run.total) }} aufgeräumt</b>
                    @if (run.folder) {
                      in „{{ run.folder }}“
                    }
                  </p>
                  <p class="hint">
                    {{ run.ruleName ? "Regel „" + run.ruleName + "“" : "Alle aktiven Regeln" }},
                    <time [attr.datetime]="run.at" [title]="full(run.at)">{{ when(run.at) }}</time>
                    @if (run.undone > 0) {
                      · {{ count(run.undone) }} zurückgesetzt
                    }
                  </p>
                </div>
                @if (run.undoable > 0) {
                  <button
                    type="button"
                    class="quiet undo"
                    [attr.aria-describedby]="'rule-run-text-' + run.id"
                    [disabled]="jobs.active()"
                    (click)="undoRun(run)"
                  >
                    <dl-icon name="undo" [size]="16" />
                    {{ run.undoable === run.total ? "Alle rückgängig" : count(run.undoable) + " rückgängig" }}
                  </button>
                }
              </div>
              @if (openRun() === run.id && runEntries.hasValue()) {
                <ol class="inner">
                  @for (entry of runEntries.value(); track entry.id) {
                    <li>
                      <app-rule-history-entry
                        [entry]="entry"
                        [undoing]="undoing() === entry.id"
                        [dated]="false"
                        (opened)="open($event)"
                        (undone)="undo(entry)"
                      />
                    </li>
                  }
                </ol>
                @if (run.total > runEntries.value().length) {
                  <p class="hint inner">Gezeigt sind die {{ runEntries.value().length }} neuesten Mails.</p>
                }
              }
            }
          </li>
        } @empty {
          <li class="empty">
            {{ ruleId() ? "Diese Regel hat noch keine Mail sortiert." : "Noch hat keine Regel eine Mail sortiert." }}
          </li>
        }
      </ol>
      @if (history.more) {
        <button type="button" class="more" (click)="more()">Ältere anzeigen</button>
      }
    } @else {
      <p class="hint">Der Verlauf wird geladen …</p>
    }
    <p class="visually-hidden" role="status">{{ announcement() }}</p>
  `,
  styleUrl: "./rule-history.css",
})
export class RuleHistory {
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly settings = inject(SettingsStore);
  private readonly injector = inject(Injector);
  private readonly document = inject(DOCUMENT);
  private readonly clock = inject(Clock);
  protected readonly actions = inject(MailActionsStore);
  protected readonly jobs = inject(RuleJobStore);

  readonly rules = input.required<readonly MailRule[]>();
  readonly closed = output<void>();

  private readonly title = viewChild.required<ElementRef<HTMLElement>>("title");

  protected readonly ruleId = signal<string | null>(null);
  private readonly limit = linkedSignal({ source: this.ruleId, computation: () => STEP });
  /** Durchgang, dessen Mails gerade zu sehen sind. */
  protected readonly openRun = signal<string | null>(null);
  /** Eintrag, der gerade zurückgenommen wird. */
  protected readonly undoing = signal<number | null>(null);

  /** Was „Rückgängig“ bewirkt hat, für Screenreader. */
  protected readonly announcement = signal("");

  private readonly history = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const [ruleId, limit] = [this.ruleId(), this.limit()];
      return accountId
        ? { accountId, ruleId, limit, revision: this.mail.revision(), job: this.jobs.active() }
        : undefined;
    },
    loader: ({ params }) => this.api.history(params.accountId, params.ruleId, params.limit),
  });

  /** Beim Neuladen bleibt der letzte Stand stehen, statt zu flackern. */
  protected readonly shown = linkedSignal<History | null, History | null>({
    source: () => (this.history.hasValue() ? this.history.value() : null),
    computation: (history, previous) => history ?? previous?.value ?? null,
  });

  protected readonly problem = computed(() => {
    const error = resourceError(this.history.error());
    return error ? describeError(error) : null;
  });

  protected readonly runEntries = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const id = this.openRun();
      // Mit dem Verlauf zusammen neu lesen.
      return accountId && id ? { accountId, id, history: this.shown() } : undefined;
    },
    loader: ({ params }) => this.api.runEntries(params.accountId, params.id, RUN_LIMIT),
  });

  protected readonly describeError = describeError;
  protected readonly count = mailCount;
  protected readonly full = receivedFull;

  constructor() {
    afterNextRender(() => {
      this.title().nativeElement.focus({ preventScroll: true });
      this.title().nativeElement.scrollIntoView?.({ block: "nearest" });
    });
  }

  protected when(iso: string): string {
    return receivedLabel(iso, this.clock.now());
  }

  protected toggle(run: RuleRun): void {
    this.openRun.update((open) => (open === run.id ? null : run.id));
  }

  protected more(): void {
    this.limit.update((n) => n + STEP);
  }

  /** Öffnet die Mail dort, wo sie jetzt liegt. */
  protected open(message: MessageSummary): void {
    const navigator =
      this.settings.settings().general.layout === "lane"
        ? this.injector.get(LaneNavigator)
        : this.injector.get(ClassicNavigator);
    navigator.openMail(message, message.subject ?? message.fromAddress ?? "");
  }

  protected async undo(entry: RuleEntry): Promise<void> {
    this.announcement.set("");
    this.undoing.set(entry.id);
    if (
      await this.actions.change(() => this.api.undoEntry(this.session.requireAccountId(), entry.id))
    ) {
      this.announcement.set(`„${entry.message.subject || texts.common.noSubject}“ zurückgesetzt.`);
    }
    this.undoing.set(null);
    // Der Knopf verschwindet mit dem neuen Stand; der Fokus bleibt in der Zeile.
    this.focusAfterRender(`rule-entry-${entry.id}`);
  }

  /** Den Fortschritt meldet die Karte darüber. */
  protected async undoRun(run: RuleRun): Promise<void> {
    await this.jobs.undo(run.id);
    // Während des Laufs ist der Knopf gesperrt, danach meist weg.
    this.focusAfterRender(`rule-run-${run.id}`);
  }

  protected dismissError(): void {
    this.actions.dismissError();
    this.title().nativeElement.focus();
  }

  private focusAfterRender(id: string): void {
    afterNextRender(() => this.document.getElementById(id)?.focus(), { injector: this.injector });
  }
}

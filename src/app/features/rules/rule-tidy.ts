import {
  Component,
  ElementRef,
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
import { formatNumber } from "../../texts/format";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { moveTargets } from "../mail/folder-tree";
import { FolderRole, FolderSummary, MailApi } from "../mail/mail-api";
import { MailStore, resourceError } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { RuleJobStore } from "./rule-job-store";
import { describePlanned } from "./rule-text";
import { MailRule, RulesApi, TidyPreview } from "./rules-api";

/** Diese Ordner räumt keine Regel auf; Spiegel von `UNSORTED_ROLES` in Rust. */
const UNSORTED = new Set<FolderRole>(["drafts", "outbox", "sentitems", "junkemail", "deleteditems"]);

/**
 * Regeln auf Mails anwenden, die schon da sind: Regel und Ordner wählen,
 * ansehen, was sich ändern würde, dann aufräumen.
 */
@Component({
  selector: "app-rule-tidy",
  template: `
    <h3 #title tabindex="-1">{{ t.title }}</h3>
    <div class="fields">
      <label>
        <span>{{ t.rule }}</span>
        <select #rule (change)="ruleId.set(rule.value || null)">
          <option value="" [selected]="!ruleId()">{{ common.allActive }}</option>
          @for (option of usable(); track option.id) {
            <option [value]="option.id" [selected]="option.id === ruleId()">
              {{ option.name }}{{ option.enabled ? "" : common.pausedAfter }}
            </option>
          }
        </select>
      </label>
      <label>
        <span>{{ t.folder }}</span>
        <select #folder (change)="folderId.set(folder.value)">
          @for (option of sortable(); track option.id) {
            <option [value]="option.id" [selected]="option.id === folderId()">
              {{ option.label }}
            </option>
          }
        </select>
      </label>
    </div>

    <div class="preview">
      @if (problem(); as text) {
        <p role="alert">{{ text }}</p>
      } @else {
        <p role="status">{{ summary() }}</p>
      }
      @if (stale() && shown()) {
        <p class="hint">{{ t.stale }}</p>
      }
      @if (shown(); as preview) {
        @if (preview.withoutText > 0) {
          <div class="missing">
            <p class="hint">{{ common.missingText(preview.withoutText) }}</p>
            <button type="button" [disabled]="jobs.active()" (click)="loadTexts()">
              {{ t.loadTexts }}
            </button>
          </div>
        }
        @if (preview.planned > 0) {
          <p class="hint">{{ t.planned(preview.planned) }}</p>
        }
        @if (preview.byRule.length > 1) {
          <ul class="rules" [attr.aria-label]="t.byRule">
            @for (rule of preview.byRule; track $index) {
              <li>{{ t.ofRule(rule.name, rule.count) }}</li>
            }
          </ul>
        }
        @if (preview.hits.length > 0) {
          <ul class="hits" tabindex="0" [attr.aria-label]="t.hits">
            @for (hit of preview.hits; track hit.message.id) {
              <li>
                <span class="from">{{ hit.message.fromName || hit.message.fromAddress || common.unknownSender }}</span>
                <span class="subject">{{ hit.message.subject || noSubject }}</span>
                <time [attr.datetime]="hit.message.receivedAt" [title]="full(hit.message.receivedAt)">
                  {{ received(hit.message.receivedAt) }}
                </time>
                <span class="effect">{{ describePlanned(hit.steps, hit.toFolder) }}</span>
              </li>
            }
          </ul>
          @if (preview.matched > preview.hits.length) {
            <p class="hint">{{ newest(preview.hits.length) }}</p>
          }
        }
      }
    </div>

    <div class="buttons">
      <button type="button" class="primary" [disabled]="!ready()" [attr.aria-disabled]="starting()" (click)="start()">
        {{ ready() ? t.submitCount(shown()!.matched) : t.submit }}
      </button>
      <button type="button" class="quiet" (click)="closed.emit()">{{ cancel }}</button>
    </div>
    @if (jobs.active()) {
      <p class="hint">{{ t.busy }}</p>
    }
  `,
  styleUrl: "./rule-tidy.css",
})
export class RuleTidy {
  protected readonly t = texts.rules.tidy;
  protected readonly common = texts.rules;
  protected readonly newest = texts.rules.preview.newest;
  protected readonly noSubject = texts.common.noSubject;
  protected readonly cancel = texts.common.cancel;

  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly mailApi = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly clock = inject(Clock);
  protected readonly jobs = inject(RuleJobStore);

  readonly rules = input.required<readonly MailRule[]>();
  readonly folders = input.required<readonly FolderSummary[]>();
  /** Regel, die am Anfang gewählt ist; `null`: alle aktiven. */
  readonly initialRule = input<string | null>(null);
  readonly closed = output<void>();

  private readonly title = viewChild.required<ElementRef<HTMLElement>>("title");

  /** `null`: alle aktiven Regeln. */
  protected readonly ruleId = linkedSignal(() => this.initialRule());
  /** Regeln, die gerade etwas tun könnten; auch pausierte lassen sich einzeln anwenden. */
  protected readonly usable = computed(() => this.rules().filter((r) => r.definition && !r.problem));

  protected readonly sortable = computed(() => {
    const roles = new Map(this.folders().map((f) => [f.id, f.role]));
    return moveTargets(this.folders(), null).filter(({ id }) => {
      const role = roles.get(id);
      return !role || !UNSORTED.has(role);
    });
  });

  protected readonly folderId = linkedSignal<string | null>(
    () => this.folders().find((f) => f.role === "inbox")?.id ?? this.sortable()[0]?.id ?? null,
  );

  /** Den Posteingang hält der Abruf aktuell, andere Ordner erst ab dem ersten Öffnen. */
  private readonly synced = new Set<string>();
  /** Der gewählte Ordner ließ sich nicht abgleichen, etwa offline. */
  protected readonly stale = signal(false);

  /** Wechselt, sobald ein Laden von Texten endet; dann lässt sich mehr beurteilen. */
  private readonly loadedTexts = computed(() => {
    const job = this.jobs.job();
    return job?.kind === "load" && !this.jobs.active() ? job.runId : null;
  });

  private readonly preview = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const folderId = this.folderId();
      return accountId && folderId
        ? {
            accountId,
            folderId,
            ruleId: this.ruleId(),
            revision: this.mail.revision(),
            texts: this.loadedTexts(),
          }
        : undefined;
    },
    loader: async ({ params: { accountId, folderId, ruleId }, abortSignal }) => {
      const stale = !(await this.sync(accountId, folderId));
      abortSignal.throwIfAborted();
      const preview = await this.api.previewRun(accountId, ruleId, folderId);
      abortSignal.throwIfAborted();
      this.stale.set(stale);
      return preview;
    },
  });

  /** Beim Neuladen derselben Auswahl bleibt der letzte Stand stehen. */
  protected readonly shown = linkedSignal<
    { choice: string; value: TidyPreview | null },
    TidyPreview | null
  >({
    source: () => ({
      choice: `${this.ruleId()} ${this.folderId()}`,
      value: this.preview.hasValue() ? this.preview.value() : null,
    }),
    computation: ({ choice, value }, previous) =>
      value ??
      (!this.preview.error() && previous?.source.choice === choice ? previous.value : null),
  });

  protected readonly problem = computed(() => {
    const error = resourceError(this.preview.error());
    return error ? describeError(error) : null;
  });

  protected readonly summary = computed(() => {
    const preview = this.shown();
    if (!preview) {
      return this.t.searching;
    }
    if (preview.checked === 0) {
      return this.t.empty;
    }
    const { matched, checked } = preview;
    return matched === 0
      ? this.t.none(checked)
      : this.t.some(formatNumber(matched), matched, checked);
  });

  protected readonly ready = computed(
    () => (this.shown()?.matched ?? 0) > 0 && !this.jobs.active(),
  );
  protected readonly starting = signal(false);

  protected readonly describePlanned = describePlanned;
  protected readonly full = receivedFull;

  constructor() {
    afterNextRender(() => {
      this.title().nativeElement.focus({ preventScroll: true });
      this.title().nativeElement.scrollIntoView?.({ block: "nearest" });
    });
  }

  protected received(iso: string | null): string {
    return receivedLabel(iso, this.clock.now());
  }

  protected async start(): Promise<void> {
    const folderId = this.folderId();
    if (!folderId || !this.ready() || this.starting()) {
      return;
    }
    this.starting.set(true);
    const started = await this.jobs.start(this.ruleId(), folderId);
    this.starting.set(false);
    if (started) {
      this.closed.emit();
    }
  }

  /** Der Fortschritt steht darüber; danach rechnet die Vorschau neu. */
  protected async loadTexts(): Promise<void> {
    const folderId = this.folderId();
    if (folderId && (await this.jobs.loadTexts(this.ruleId(), folderId))) {
      // Während des Ladens ist der Knopf gesperrt, danach meist weg.
      this.title().nativeElement.focus();
    }
  }

  private async sync(accountId: string, folderId: string): Promise<boolean> {
    const inbox = this.folders().find((f) => f.id === folderId)?.role === "inbox";
    if (inbox || this.synced.has(folderId)) {
      return true;
    }
    try {
      await this.mailApi.syncFolder(accountId, folderId);
      this.synced.add(folderId);
      return true;
    } catch {
      return false;
    }
  }
}

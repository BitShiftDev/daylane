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
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { moveTargets } from "../mail/folder-tree";
import { FolderRole, FolderSummary, MailApi } from "../mail/mail-api";
import { MailStore, resourceError } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { RuleJobStore } from "./rule-job-store";
import { describeEffects, mailCount, missingText } from "./rule-text";
import { MailRule, RulesApi, TidyHit, TidyPreview } from "./rules-api";

/** Diese Ordner räumt keine Regel auf; Spiegel von `UNSORTED_ROLES` in Rust. */
const UNSORTED = new Set<FolderRole>(["drafts", "outbox", "sentitems", "junkemail", "deleteditems"]);

/**
 * Regeln auf Mails anwenden, die schon da sind: Regel und Ordner wählen,
 * ansehen, was sich ändern würde, dann aufräumen.
 */
@Component({
  selector: "app-rule-tidy",
  template: `
    <h3 #title tabindex="-1">Vorhandene Mails aufräumen</h3>
    <div class="fields">
      <label>
        <span>Regel</span>
        <select #rule (change)="ruleId.set(rule.value || null)">
          <option value="" [selected]="!ruleId()">Alle aktiven Regeln</option>
          @for (option of usable(); track option.id) {
            <option [value]="option.id" [selected]="option.id === ruleId()">
              {{ option.name }}{{ option.enabled ? "" : " (pausiert)" }}
            </option>
          }
        </select>
      </label>
      <label>
        <span>Ordner</span>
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
        <p class="hint">
          Der Ordner ließ sich gerade nicht abgleichen. Geprüft sind die Mails, die Daylane
          schon kennt.
        </p>
      }
      @if (shown(); as preview) {
        @if (preview.withoutText > 0) {
          <div class="missing">
            <p class="hint">{{ missingText(preview.withoutText) }}</p>
            <button type="button" [disabled]="jobs.active()" (click)="loadTexts()">
              Texte laden und prüfen
            </button>
          </div>
        }
        @if (preview.planned > 0) {
          <p class="hint">
            {{ count(preview.planned) }} {{ preview.planned === 1 ? "bleibt" : "bleiben" }} liegen,
            weil du sie eingeplant hast.
          </p>
        }
        @if (preview.byRule.length > 1) {
          <ul class="rules" aria-label="Treffer je Regel">
            @for (rule of preview.byRule; track $index) {
              <li>{{ rule.name }}: {{ count(rule.count) }}</li>
            }
          </ul>
        }
        @if (preview.hits.length > 0) {
          <ul class="hits" tabindex="0" aria-label="Mails, die sich ändern würden">
            @for (hit of preview.hits; track hit.message.id) {
              <li>
                <span class="from">{{ hit.message.fromName || hit.message.fromAddress || "Unbekannt" }}</span>
                <span class="subject">{{ hit.message.subject || noSubject }}</span>
                <time [attr.datetime]="hit.message.receivedAt" [title]="full(hit.message.receivedAt)">
                  {{ received(hit.message.receivedAt) }}
                </time>
                <span class="effect">Wird {{ effects(hit) }}</span>
              </li>
            }
          </ul>
          @if (preview.matched > preview.hits.length) {
            <p class="hint">Gezeigt sind die {{ preview.hits.length }} neuesten.</p>
          }
        }
      }
    </div>

    <div class="buttons">
      <button type="button" class="primary" [disabled]="!ready()" [attr.aria-disabled]="starting()" (click)="start()">
        {{ ready() ? count(shown()!.matched) + " aufräumen" : "Aufräumen" }}
      </button>
      <button type="button" class="quiet" (click)="closed.emit()">Abbrechen</button>
    </div>
    @if (jobs.active()) {
      <p class="hint">Es läuft schon ein Durchgang. Danach geht es hier weiter.</p>
    }
  `,
  styleUrl: "./rule-tidy.css",
})
export class RuleTidy {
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
      return "Der Ordner wird durchsucht …";
    }
    if (preview.checked === 0) {
      return "Der Ordner ist leer.";
    }
    return preview.matched === 0
      ? `Geprüft: ${mailCount(preview.checked)}. Hier gibt es nichts aufzuräumen.`
      : `${preview.matched.toLocaleString("de-DE")} von ${mailCount(preview.checked)} ${preview.matched === 1 ? "würde" : "würden"} sich ändern.`;
  });

  protected readonly ready = computed(
    () => (this.shown()?.matched ?? 0) > 0 && !this.jobs.active(),
  );
  protected readonly starting = signal(false);

  protected readonly count = mailCount;
  protected readonly missingText = missingText;
  protected readonly noSubject = texts.common.noSubject;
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

  protected effects(hit: TidyHit): string {
    return hit.steps.map((step) => describeEffects(step, hit.toFolder)).join(", ");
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

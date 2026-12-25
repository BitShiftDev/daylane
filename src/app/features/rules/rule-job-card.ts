import { Component, ElementRef, computed, inject, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { formatNumber } from "../../texts/format";
import { texts } from "../../texts/texts";
import { focusHeading } from "./rule-focus";
import { RuleJobStore } from "./rule-job-store";
import type { RuleJob } from "./rules-api";

/** Fortschritt und Ergebnis eines Laufs über vorhandene Mails. */
@Component({
  selector: "app-rule-job-card",
  imports: [Icon],
  template: `
    @if (jobs.error(); as error) {
      <div class="card error" role="alert" (focusin)="used = true">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet symbol" (click)="jobs.dismissError()">
          <dl-icon name="close" [size]="16" [label]="common.dismiss" />
        </button>
      </div>
    }
    @if (jobs.job(); as job) {
      <div #card class="card" tabindex="-1" (focusin)="used = true">
        <div class="text">
          <p>{{ text() }}</p>
          @if (jobs.active()) {
            <progress
              [max]="job.total"
              [value]="job.done"
              [attr.aria-label]="t.progress"
            ></progress>
          }
          @if (job.status === "waiting") {
            <p class="hint">{{ t.waiting }}</p>
          }
        </div>
        @if (jobs.active()) {
          <button type="button" (click)="jobs.cancel()">{{ common.cancel }}</button>
        } @else {
          @if (job.kind === "sort" && job.changed > 0) {
            <button type="button" class="undo" (click)="jobs.undo(job.runId)">
              <dl-icon name="undo" [size]="16" />
              {{ common.undo }}
            </button>
          }
          <button type="button" class="quiet symbol" (click)="jobs.dismiss()">
            <dl-icon name="close" [size]="16" [label]="common.dismiss" />
          </button>
        }
      </div>
    }
    <p class="visually-hidden" role="status">{{ announcement() }}</p>
  `,
  styles: `
    :host {
      display: block;
    }
    .card {
      display: flex;
      align-items: center;
      gap: 0.5rem;
      padding: 0.7rem 1rem;
      border-bottom: 1px solid var(--line);
      background: var(--surface);
    }
    .card:first-child {
      border-radius: 11px 11px 0 0;
    }
    .card:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: -2px;
    }
    .error {
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .error p {
      flex: 1;
    }
    .text {
      display: grid;
      flex: 1;
      gap: 0.4rem;
      min-width: 0;
    }
    p {
      margin: 0;
      line-height: 1.45;
    }
    .hint {
      color: var(--muted);
      font-size: 0.92em;
    }
    progress {
      width: 100%;
      height: 0.4rem;
      accent-color: var(--accent);
    }
    button {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 0.4rem;
    }
    .symbol {
      padding: 0.35rem;
    }
    :host-context([data-layout="lane"]) button {
      justify-content: center;
      min-width: 2.75rem;
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class RuleJobCard {
  protected readonly t = texts.rules.jobs;
  protected readonly common = texts.common;

  protected readonly jobs = inject(RuleJobStore);
  protected readonly describeError = describeError;

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly card = viewChild<ElementRef<HTMLElement>>("card");
  /** Jemand war mit dem Fokus in der Karte. */
  protected used = false;

  protected readonly text = computed(() => {
    const job = this.jobs.job();
    return job ? jobText(job) : "";
  });

  /** Screenreader hören Anfang und Ende, nicht jeden Schritt. */
  protected readonly announcement = computed(() => {
    const job = this.jobs.job();
    if (!job) {
      return "";
    }
    return this.jobs.active() ? this.t[job.kind].started(job.total) : jobText(job);
  });

  constructor() {
    // Die Knöpfe wechseln mit Anfang und Ende eines Laufs und verschwinden mit der Meldung.
    rescueFocus(
      () => [this.jobs.job()?.runId, this.jobs.active(), this.jobs.error()],
      () => {
        if (this.used) {
          const card = this.card()?.nativeElement;
          if (card) {
            card.focus();
          } else {
            this.used = false;
            focusHeading(this.host);
          }
        }
      },
    );
  }
}

export function jobText({ kind, status, total, done, changed }: RuleJob): string {
  const t = texts.rules.jobs[kind];
  switch (status) {
    case "running":
    case "waiting":
      return t.running(formatNumber(done), total);
    case "done":
      return t.done(changed);
    case "cancelled":
      return t.cancelled(changed);
    case "failed":
      return t.failed(changed);
  }
}

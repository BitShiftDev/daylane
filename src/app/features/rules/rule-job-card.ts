import { Component, computed, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { RuleJobStore } from "./rule-job-store";
import { mailCount } from "./rule-text";
import type { RuleJob } from "./rules-api";

/** Fortschritt und Ergebnis eines Laufs über vorhandene Mails. */
@Component({
  selector: "app-rule-job-card",
  imports: [Icon],
  template: `
    @if (jobs.error(); as error) {
      <div class="card error" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet symbol" (click)="jobs.dismissError()">
          <dl-icon name="close" [size]="16" label="Meldung schließen" />
        </button>
      </div>
    }
    @if (jobs.job(); as job) {
      <div class="card">
        <div class="text">
          <p>{{ text() }}</p>
          @if (jobs.active()) {
            <progress
              [max]="job.total"
              [value]="job.done"
              aria-label="Fortschritt beim Aufräumen"
            ></progress>
          }
          @if (job.status === "waiting") {
            <p class="hint">
              Microsoft ist gerade nicht erreichbar oder bremst. Es geht von selbst weiter,
              solange Daylane läuft.
            </p>
          }
        </div>
        @if (jobs.active()) {
          <button type="button" (click)="jobs.cancel()">Abbrechen</button>
        } @else {
          @if (job.kind === "sort" && job.changed > 0) {
            <button type="button" class="undo" (click)="jobs.undo(job.runId)">
              <dl-icon name="undo" [size]="16" />
              Rückgängig
            </button>
          }
          <button type="button" class="quiet symbol" (click)="jobs.dismiss()">
            <dl-icon name="close" [size]="16" label="Meldung schließen" />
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
  protected readonly jobs = inject(RuleJobStore);
  protected readonly describeError = describeError;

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
    return this.jobs.active()
      ? `${mailCount(job.total)} werden ${job.kind === "sort" ? "aufgeräumt" : "zurückgesetzt"}.`
      : jobText(job);
  });
}

export function jobText({ kind, status, total, done, changed }: RuleJob): string {
  const verb = kind === "sort" ? "aufgeräumt" : "zurückgesetzt";
  const count = changed === 0 ? "Keine Mail" : mailCount(changed);
  switch (status) {
    case "running":
    case "waiting":
      return `${done.toLocaleString("de-DE")} von ${mailCount(total)} ${verb} …`;
    case "done":
      return `${count} ${verb}.`;
    case "cancelled":
      return `Abgebrochen. ${count} ${verb}, der Rest blieb unverändert.`;
    case "failed":
      return `Das hat nicht ganz geklappt. ${count} ${verb}, der Rest blieb unverändert.`;
  }
}

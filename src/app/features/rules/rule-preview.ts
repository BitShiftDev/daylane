import { Component, computed, inject, input, linkedSignal, resource } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Clock } from "../../shared/clock";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { MailStore, resourceError } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { missingText } from "./rule-text";
import { RuleDefinition, RulePreview as Preview, RulesApi } from "./rules-api";

/** Wartezeit nach der letzten Änderung, bevor die Vorschau neu rechnet. */
export const PREVIEW_DELAY_MS = 250;

/** Welche Mails im Posteingang die Regel träfe; rechnet beim Bearbeiten mit. */
@Component({
  selector: "app-rule-preview",
  template: `
    <h4 id="rule-preview-title">Vorschau</h4>
    @if (problem(); as text) {
      <p class="summary" role="alert">{{ text }}</p>
    } @else {
      <p class="summary" role="status">{{ summary() }}</p>
    }
    @if (!problem() && shown(); as preview) {
      @if (preview.withoutText > 0) {
        <p class="hint">
          {{ missingText(preview.withoutText) }} Beim Aufräumen kannst du
          {{ preview.withoutText === 1 ? "ihn" : "die Texte" }} laden.
        </p>
      }
      @if (preview.hits.length > 0) {
        <ul tabindex="0" aria-labelledby="rule-preview-title">
          @for (hit of preview.hits; track hit.message.id) {
            <li>
              <span class="from">{{ hit.message.fromName || hit.message.fromAddress || "Unbekannt" }}</span>
              <span class="subject">{{ hit.message.subject || noSubject }}</span>
              <time [attr.datetime]="hit.message.receivedAt" [title]="full(hit.message.receivedAt)">
                {{ received(hit.message.receivedAt) }}
              </time>
              @if (hit.preemptedBy; as rule) {
                <span class="note">Hier käme „{{ rule }}“ zuvor.</span>
              }
            </li>
          }
        </ul>
        @if (preview.matched > preview.hits.length) {
          <p class="hint">Gezeigt sind die {{ preview.hits.length }} neuesten.</p>
        }
      }
    }
  `,
  styles: `
    :host {
      display: block;
      padding: 0.9rem 1rem;
      border-radius: 12px;
      background: var(--surface);
    }
    h4 {
      margin: 0 0 0.25rem;
      font-size: 1em;
    }
    p {
      margin: 0;
      line-height: 1.45;
    }
    ul {
      max-height: 15rem;
      margin: 0.6rem 0 0;
      padding: 0;
      overflow-y: auto;
      border-radius: 8px;
      background: var(--bg);
      list-style: none;
    }
    ul:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    li {
      display: grid;
      grid-template-columns: minmax(0, 10rem) minmax(0, 1fr) auto;
      gap: 0.1rem 0.75rem;
      padding: 0.5rem 0.75rem;
    }
    li + li {
      border-top: 1px solid var(--line);
    }
    .from,
    .subject {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .from {
      font-weight: 600;
    }
    time,
    .note,
    .hint {
      color: var(--muted);
      font-size: 0.92em;
    }
    .note {
      grid-column: 1 / -1;
    }
    .hint {
      margin-top: 0.5rem;
    }
  `,
})
export class RulePreview {
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly clock = inject(Clock);

  /** Die Regel, die gerade bearbeitet wird; `null` bei einer neuen. */
  readonly ruleId = input.required<string | null>();
  /** `null`, solange noch keine Bedingung vollständig ist. */
  readonly definition = input.required<RuleDefinition | null>();

  /** Als Text, damit gleiche Definitionen keine neue Abfrage auslösen. */
  private readonly query = computed(() => {
    const definition = this.definition();
    return definition ? JSON.stringify(definition) : null;
  });

  private readonly preview = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const query = this.query();
      return accountId && query
        ? { accountId, query, id: this.ruleId(), revision: this.mail.revision() }
        : undefined;
    },
    loader: async ({ params, abortSignal }) => {
      await new Promise((resolve) => setTimeout(resolve, PREVIEW_DELAY_MS));
      abortSignal.throwIfAborted();
      const definition = JSON.parse(params.query) as RuleDefinition;
      return this.api.preview(params.accountId, params.id, definition);
    },
  });

  /** Beim Weitertippen bleibt der letzte Stand stehen, statt zu flackern. */
  protected readonly shown = linkedSignal<
    { active: boolean; value: Preview | null },
    Preview | null
  >({
    source: () => ({
      active: this.query() !== null,
      value: this.preview.hasValue() ? this.preview.value() : null,
    }),
    computation: ({ active, value }, previous) =>
      active ? (value ?? previous?.value ?? null) : null,
  });

  protected readonly problem = computed(() => {
    const error = resourceError(this.preview.error());
    return error ? describeError(error) : null;
  });

  protected readonly summary = computed(() => {
    if (!this.definition()) {
      return "Sobald eine Bedingung vollständig ist, stehen hier die Mails, auf die sie zutrifft.";
    }
    const preview = this.shown();
    if (!preview) {
      return "Der Posteingang wird durchsucht …";
    }
    const { checked, matched } = preview;
    if (checked === 0) {
      return "Der Posteingang ist leer, es gibt nichts zu vergleichen.";
    }
    const mails = checked === 1 ? "Mail" : "Mails";
    return matched === 0
      ? `Trifft auf keine der ${checked} ${mails} im Posteingang zu.`
      : `Trifft auf ${matched} von ${checked} ${mails} im Posteingang zu. Sie bleiben liegen, bis du „Vorhandene Mails aufräumen“ wählst.`;
  });

  protected readonly missingText = missingText;
  protected readonly noSubject = texts.common.noSubject;
  protected readonly full = receivedFull;

  protected received(iso: string | null): string {
    return receivedLabel(iso, this.clock.now());
  }
}

import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  effect,
  inject,
  linkedSignal,
  viewChild,
} from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailStore } from "../mail/mail-store";
import { RuleEditor } from "./rule-editor";
import { RuleJobCard } from "./rule-job-card";
import { RuleStarter } from "./rule-starter";
import { RuleTidy } from "./rule-tidy";
import { RulesPaused } from "./rules-paused";
import { RulesStore } from "./rules-store";

/** Schritt im Fenster; nach dem Speichern gibt es die ID der Regel. */
type Step = { kind: "edit" } | { kind: "saved" | "tidy"; ruleId: string };

/**
 * „Neue Regel“ als Fenster über den Mails, damit man für eine Regel aus einer
 * Mail nicht in die Einstellungen muss. Nach dem Speichern lässt sie sich
 * gleich auf vorhandene Mails anwenden.
 */
@Component({
  selector: "app-rule-dialog",
  imports: [RuleEditor, RuleJobCard, RuleTidy, RulesPaused],
  template: `
    @if (starter.start(); as start) {
      <dialog
        #dialog
        aria-labelledby="rule-dialog-title"
        (cancel)="cancel($event)"
        (keydown)="$event.stopPropagation()"
      >
        <h2 id="rule-dialog-title" class="visually-hidden">Neue Regel</h2>
        @switch (step().kind) {
          @case ("edit") {
            <app-rule-editor
              [initial]="start.draft"
              [offers]="start.offers"
              [folders]="folders()"
              (closed)="edited($event)"
            />
          }
          @case ("saved") {
            <app-rule-job-card />
            <app-rules-paused />
            <div class="saved">
              <h3 #saved tabindex="-1">Regel gespeichert</h3>
              <p>
                Sie gilt {{ resting() ? "dann" : "ab jetzt" }} für neue Mails im Posteingang. Ändern oder
                pausieren kannst du sie in den Einstellungen unter „Regeln“.
              </p>
              <div class="buttons">
                <button type="button" class="primary" (click)="close()">Fertig</button>
                <button type="button" (click)="tidy()">Auf vorhandene Mails anwenden …</button>
              </div>
            </div>
          }
          @case ("tidy") {
            <app-rule-job-card />
            <app-rule-tidy
              [initialRule]="ruleId()"
              [rules]="rules.rules() ?? []"
              [folders]="folders()"
              (closed)="showSaved()"
            />
          }
        }
      </dialog>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    dialog {
      width: min(46rem, calc(100vw - 2rem));
      max-height: calc(100vh - 2rem);
      padding: 0.25rem;
      overflow-y: auto;
      border: 1px solid var(--line);
      border-radius: 14px;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 12px 40px color-mix(in srgb, var(--shadow) 25%, transparent);
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 20%, transparent);
    }
    .saved {
      display: grid;
      gap: 0.8rem;
      padding: 1rem;
    }
    h3,
    p {
      margin: 0;
    }
    h3 {
      justify-self: start;
      font-size: 1.05rem;
    }
    h3:focus-visible {
      border-radius: 4px;
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    p {
      line-height: 1.45;
      overflow-wrap: anywhere;
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
    }
    :host-context([data-layout="lane"]) .buttons button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class RuleDialog {
  protected readonly starter = inject(RuleStarter);
  protected readonly rules = inject(RulesStore);
  private readonly mail = inject(MailStore);
  private readonly session = inject(SessionStore);
  private readonly injector = inject(Injector);

  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");
  private readonly saved = viewChild<ElementRef<HTMLElement>>("saved");

  protected readonly step = linkedSignal<unknown, Step>({
    source: this.starter.start,
    computation: () => ({ kind: "edit" }),
  });
  protected readonly ruleId = computed(() => {
    const step = this.step();
    return step.kind === "edit" ? null : step.ruleId;
  });
  protected readonly folders = computed(() =>
    this.mail.folderList(),
  );

  /** Das geteilte Postfach wendet noch keine Regeln an. */
  protected readonly resting = computed(() => this.session.account()?.mailbox?.rules === false);

  constructor() {
    effect(() => {
      const dialog = this.dialog()?.nativeElement;
      if (!dialog || dialog.open) {
        return;
      }
      // jsdom kennt `showModal` nicht; dort genügt das Attribut.
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    });
  }

  protected edited(savedId: string | null): void {
    if (savedId === null) {
      this.close();
      return;
    }
    this.step.set({ kind: "saved", ruleId: savedId });
    this.focusSaved();
  }

  protected tidy(): void {
    const ruleId = this.ruleId();
    if (ruleId) {
      this.step.set({ kind: "tidy", ruleId });
    }
  }

  protected showSaved(): void {
    const ruleId = this.ruleId();
    if (ruleId) {
      this.step.set({ kind: "saved", ruleId });
      this.focusSaved();
    }
  }

  protected cancel(event: Event): void {
    event.preventDefault();
    this.close();
  }

  protected close(): void {
    // Vor dem Entfernen: So gibt der Browser den Fokus dorthin zurück, wo er war.
    this.dialog()?.nativeElement.close?.();
    this.starter.close();
  }

  /** Was den Fokus hatte, ist mit dem vorigen Schritt verschwunden. */
  private focusSaved(): void {
    afterNextRender(() => this.saved()?.nativeElement.focus(), { injector: this.injector });
  }
}

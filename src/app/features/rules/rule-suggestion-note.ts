import { Component, DOCUMENT, computed, inject } from "@angular/core";

import { rescueFocus } from "../../shared/focus-rescue";
import { Icon } from "../../shared/icons/icon";
import { MailStore } from "../mail/mail-store";
import { RuleStarter } from "./rule-starter";
import { RuleSuggestionStore } from "./rule-suggestion-store";
import type { RuleSuggestion } from "./rules-api";

/** Worauf der Fokus danach liegt: die offene Mail der Zeitspur oder die Überschrift der Liste. */
const PLACE = "main :is(app-lane-reader, h2[tabindex='-1'])";

/** Über den Mails: „Soll Daylane das übernehmen?“, wenn jemand immer wieder gleich aufräumt. */
@Component({
  selector: "app-rule-suggestion-note",
  imports: [Icon],
  template: `
    @if (store.suggestion(); as suggestion) {
      <div class="note" role="group" aria-label="Vorschlag für eine Regel" (focusin)="used = true">
        <dl-icon name="folder-move" [size]="18" />
        <p>{{ text() }}</p>
        <div class="buttons">
          <button type="button" class="primary" (click)="starter.fromSuggestion(suggestion)">
            Regel ansehen …
          </button>
          <button type="button" (click)="store.decline(suggestion)">Nein, danke</button>
          <button
            type="button"
            class="quiet"
            title="Wieder einschalten: Einstellungen, Regeln"
            (click)="store.turnOff()"
          >
            Nichts mehr vorschlagen
          </button>
        </div>
      </div>
    }
    <!-- Steht immer da, sonst sagen Screenreader den Vorschlag nicht an. -->
    <p class="visually-hidden" aria-live="polite">{{ text() }}</p>
  `,
  styles: `
    :host {
      display: block;
      container-type: inline-size;
    }
    .note {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr) auto;
      align-items: center;
      gap: 0.5rem 0.75rem;
      margin: 0.5rem;
      padding: 0.6rem 0.75rem;
      border: 1px solid var(--line);
      border-radius: 10px;
      background: var(--bg);
    }
    p {
      margin: 0;
      line-height: 1.45;
      overflow-wrap: anywhere;
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.4rem;
    }
    .quiet {
      color: var(--muted);
    }
    @container (max-width: 52rem) {
      .note {
        grid-template-columns: auto minmax(0, 1fr);
      }
      .buttons {
        grid-column: 1 / -1;
      }
    }
    :host-context([data-layout="lane"]) button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class RuleSuggestionNote {
  protected readonly store = inject(RuleSuggestionStore);
  protected readonly starter = inject(RuleStarter);
  private readonly mail = inject(MailStore);
  private readonly document = inject(DOCUMENT);

  /** Jemand war mit dem Fokus im Vorschlag. */
  protected used = false;

  protected readonly text = computed(() => {
    const suggestion = this.store.suggestion();
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    const folder = folders.find((f) => f.id === suggestion?.folderId)?.name ?? null;
    return suggestion ? suggestionText(suggestion, folder) : "";
  });

  constructor() {
    // Mit der Antwort verschwindet der Vorschlag samt Fokus, nach „Regel ansehen“ erst mit dem Fenster.
    rescueFocus(
      () => [this.store.suggestion(), this.starter.start()],
      () => {
        if (this.used && !this.store.suggestion() && !this.starter.start()) {
          this.used = false;
          this.document.querySelector<HTMLElement>(PLACE)?.focus();
        }
      },
    );
  }
}

/** Etwa „Mails von Shop hast du zuletzt 3-mal nach „Rechnungen“ verschoben.“ mit der Frage dazu. */
export function suggestionText(
  { name, address, place, count }: RuleSuggestion,
  folder: string | null,
): string {
  const what = {
    move: folder ? `nach „${folder}“ verschoben` : "verschoben",
    archive: "ungelesen archiviert",
    trash: "ungelesen gelöscht",
  }[place];
  return `Mails von ${name || address} hast du zuletzt ${count}-mal ${what}. Soll Daylane das übernehmen?`;
}

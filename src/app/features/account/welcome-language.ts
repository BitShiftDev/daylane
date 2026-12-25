import { Component, ElementRef, afterNextRender, inject, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { keepOverReload } from "../../shared/reload-memory";
import { texts } from "../../texts/texts";
import { LanguageSelect } from "../settings/language-select";
import { LanguageSwitch } from "../settings/language-switch";
import { SettingsStore } from "../settings/settings-store";

/** Sprachwahl der Anmeldeseite; die Einstellungen sind ohne Konto nicht zu erreichen. */
@Component({
  selector: "app-welcome-language",
  imports: [Icon, LanguageSelect],
  template: `
    <div class="choice">
      <dl-icon name="globe" [size]="16" />
      <label for="welcome-language">{{ label }}</label>
      <select
        appLanguageSelect
        id="welcome-language"
        [attr.aria-describedby]="language.blocked() ? 'welcome-language-note' : null"
      ></select>
    </div>
    @if (language.blocked()) {
      <p id="welcome-language-note" class="note">{{ blockedNote }}</p>
    }
    @if (settings.error(); as error) {
      <div class="error" role="alert">
        <p>{{ describeError(error) }}</p>
        <button type="button" class="quiet" (click)="settings.dismissError()">
          <dl-icon name="close" [size]="16" [label]="dismiss" />
        </button>
      </div>
    }
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      align-items: flex-end;
      gap: 0.4rem;
    }
    .choice {
      display: flex;
      align-items: center;
      gap: 0.4rem;
      color: var(--muted);
      font-size: 0.9rem;
    }
    select {
      padding: 0.3rem 0.55rem;
      border: 1px solid transparent;
      border-radius: 8px;
      background-color: transparent;
      color: var(--text);
      font: inherit;
    }
    select:hover:not(:disabled) {
      border-color: var(--line);
    }
    select:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    p {
      margin: 0;
      line-height: 1.45;
    }
    .note {
      max-width: 26rem;
      color: var(--muted);
      font-size: 0.85rem;
      text-align: end;
    }
    .error {
      display: flex;
      align-items: flex-start;
      align-self: stretch;
      justify-content: space-between;
      gap: 0.75rem;
      padding: 0.75rem 0.9rem;
      border-radius: 10px;
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .error p {
      min-width: 0;
      overflow-wrap: anywhere;
    }
    .error button {
      flex: none;
      padding: 0.2rem;
    }
  `,
})
export class WelcomeLanguage {
  protected readonly label = texts.settings.general.displayLanguage;
  protected readonly blockedNote = texts.signIn.languageBlocked;
  protected readonly dismiss = texts.common.dismiss;
  protected readonly describeError = describeError;
  protected readonly language = inject(LanguageSwitch);
  /** Lässt sich die Wahl nicht speichern, steht es hier; die Einstellungen sieht ohne Konto niemand. */
  protected readonly settings = inject(SettingsStore);

  private readonly field = viewChild.required<LanguageSelect, ElementRef<HTMLSelectElement>>(
    LanguageSelect,
    { read: ElementRef },
  );

  constructor() {
    // Mit der alten Seite ist nach dem Wechsel der Sprache auch der Fokus weg.
    if (keepOverReload("languageFocus", () => true)) {
      afterNextRender(() => this.field().nativeElement.focus());
    }
  }
}

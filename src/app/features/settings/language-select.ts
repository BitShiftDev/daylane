import { Component, ElementRef, inject } from "@angular/core";

import { LANGUAGE_NAMES } from "../../texts/language-names";
import { type Language, texts } from "../../texts/texts";
import { LanguageSwitch } from "./language-switch";
import type { LanguageChoice } from "./settings-api";

const LANGUAGES = Object.keys(LANGUAGE_NAMES) as Language[];

/**
 * Sprachwahl als `<select>`, für die Einstellungen und die Anmeldeseite.
 * Beschriftung, Aussehen und den Hinweis, solange sie gesperrt ist, bringt die
 * Seite mit.
 */
@Component({
  selector: "select[appLanguageSelect]",
  template: `
    @for (option of options; track option.value) {
      <option
        [value]="option.value"
        [attr.lang]="option.lang"
        [selected]="option.value === language.choice()"
      >
        {{ option.label }}
      </option>
    }
  `,
  host: {
    "[disabled]": "language.blocked()",
    "(change)": "choose()",
  },
})
export class LanguageSelect {
  protected readonly language = inject(LanguageSwitch);
  private readonly field = inject<ElementRef<HTMLSelectElement>>(ElementRef).nativeElement;

  /** `lang` lässt Screenreader die Namen in ihrer eigenen Sprache vorlesen. */
  protected readonly options: readonly {
    value: LanguageChoice;
    label: string;
    lang: Language | null;
  }[] = [
    { value: "system", label: texts.settings.general.systemLanguage, lang: null },
    ...LANGUAGES.map((lang) => ({ value: lang, label: LANGUAGE_NAMES[lang], lang })),
  ];

  protected choose(): void {
    const choice = this.options.find((option) => option.value === this.field.value)?.value;
    // Das Feld zeigt weiter, was gilt, bis die Wahl gespeichert ist.
    this.field.value = this.language.choice();
    if (choice) {
      void this.language.request(choice);
    }
  }
}

import { DOCUMENT, Service, inject } from "@angular/core";

import { LanguageChoice } from "./settings-api";
import { SettingsStore } from "./settings-store";

/**
 * Wechselt die Sprache: speichern, dann die Oberfläche neu laden, damit sie mit
 * den Texten der neuen Sprache von vorn beginnt. Der Kern läuft weiter, samt
 * Anmeldungen und Abgleich; für ihn gilt die Sprache ab dem Speichern.
 *
 * Noch ruft das niemand auf, die Sprachwahl kommt zuletzt. Angefangene
 * Eingaben gehen beim Neuladen verloren; wer es aufruft, fragt vorher nach
 * (`UnsavedQuestion`).
 */
@Service()
export class LanguageSwitch {
  private readonly settings = inject(SettingsStore);
  private readonly document = inject(DOCUMENT);

  /** Lässt sich die Wahl nicht speichern, lädt nichts neu, und `SettingsStore.error` sagt warum. */
  async switchTo(language: LanguageChoice): Promise<void> {
    this.settings.update("general", { language });
    await this.settings.saved();
    if (!this.settings.error()) {
      this.document.location.reload();
    }
  }
}

import { DOCUMENT, Service, computed, inject } from "@angular/core";

import { ReloadMemory } from "../../shared/reload-memory";
import { UnsavedInputs, UnsavedQuestion } from "../../shared/unsaved-question";
import { LANGUAGE_WITHOUT_CHOICE } from "../../texts/language-names";
import { SessionStore } from "../account/session-store";
import { AutoReplyStore } from "../auto-reply/auto-reply-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { LanguageChoice } from "./settings-api";
import { SettingsStore } from "./settings-store";

/** Abschnitt der Einstellungen mit der Sprachwahl; mit Konto geht es dort nach dem Neuladen weiter. */
const SECTION = "settings-general";

/**
 * Wechselt die Sprache: speichern, dann die Oberfläche neu laden, damit sie mit
 * den Texten der neuen Sprache von vorn beginnt. Der Kern läuft weiter, samt
 * Anmeldungen und Abgleich; für ihn gilt die Sprache ab dem Speichern.
 */
@Service()
export class LanguageSwitch {
  private readonly settings = inject(SettingsStore);
  private readonly session = inject(SessionStore);
  private readonly autoReply = inject(AutoReplyStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly inputs = inject(UnsavedInputs);
  private readonly question = inject(UnsavedQuestion);
  private readonly memory = inject(ReloadMemory);
  private readonly document = inject(DOCUMENT);

  /** Die geltende Wahl; Installationen aus der Zeit davor nennen keine und bleiben deutsch. */
  readonly choice = computed<LanguageChoice>(
    () => this.settings.settings().general.language ?? LANGUAGE_WITHOUT_CHOICE,
  );

  /** Im Browser wartet noch etwas, dessen Ausgang nach dem Neuladen niemand mehr zeigte. */
  readonly blocked = computed(() => this.session.inBrowser() || this.autoReply.allowing());

  /** Wechselt zu `language`; gingen dabei Eingaben verloren, erst nach Rückfrage. */
  async request(language: LanguageChoice): Promise<void> {
    if (this.blocked() || language === this.choice()) {
      return;
    }
    const unsaved = await this.inputs.list();
    this.question.askAbout(unsaved, () => void this.switchTo(language));
  }

  /**
   * Wechselt ohne Rückfrage. Lässt sich die Wahl nicht speichern, bleibt es bei
   * der bisherigen, und `SettingsStore.error` sagt warum.
   */
  async switchTo(language: LanguageChoice): Promise<void> {
    const { language: before } = this.settings.settings().general;
    this.settings.update("general", { language });
    await this.settings.saved();
    if (this.settings.error()) {
      this.settings.takeBack("general", { language: before });
      return;
    }
    // Ohne Konto steht die Wahl auf der Anmeldeseite, und dort geht es auch weiter.
    if (this.session.account()) {
      this.workspace.resumeInSettings(SECTION);
    }
    this.memory.save();
    this.document.location.reload();
  }
}

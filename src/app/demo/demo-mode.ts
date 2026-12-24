import type { LanguageInfo } from "../texts/texts";

/**
 * Demo-Modus für die Oberfläche ohne Tauri und ohne Client-ID. Im normalen
 * Build tut diese Datei nichts; `ng serve --configuration demo` ersetzt sie
 * durch `demo-mode.enabled.ts` (siehe `fileReplacements` in `angular.json`).
 */
export async function installDemoMode(): Promise<void> {
  // Absichtlich leer.
}

/** Sprache der Demo; `null` heißt: den Kern fragen. */
export function demoLanguage(): LanguageInfo | null {
  return null;
}

import type { LanguageInfo } from "../texts/texts";

const params = new URLSearchParams(location.search);

/**
 * Ersetzt die Rust-Kommandos durch Beispieldaten, bevor Angular startet. Erst
 * hier geladen, weil die Beispieldaten Module der App mitbringen, deren Texte
 * beim Laden feststehen.
 */
export async function installDemoMode(): Promise<void> {
  const { DemoBackend } = await import("./demo-backend");
  DemoBackend.install(params.get("demo"));
  console.info(
    "Daylane-Demo: Beispieldaten statt Rust-Kern. Varianten: ?demo=abgemeldet, ?demo=ohne-client-id, ?demo=alte-datenbank, ?demo=offline, ?demo=voller-tag, ?demo=ein-konto, ?demo=abgelaufen, ?demo=entzogen, ?demo=freigabe; Englisch: ?lang=en oder ?lang=en-US",
  );
}

/** `?lang=en` zeigt die Demo auf Englisch, `?lang=en-US` mit den Formaten dieser Region. */
export function demoLanguage(): LanguageInfo {
  const lang = params.get("lang") ?? "";
  if (/^en(-[A-Z]{2})?$/.test(lang)) {
    return { language: "en", locale: lang === "en" ? "en-GB" : lang };
  }
  return { language: "de", locale: "de-DE" };
}

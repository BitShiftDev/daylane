export { demoLanguage } from "./demo-language";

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
    "Daylane-Demo: Beispieldaten statt Rust-Kern. Varianten: ?demo=abgemeldet, ?demo=ohne-client-id, ?demo=alte-datenbank, ?demo=offline, ?demo=voller-tag, ?demo=ein-konto, ?demo=abgelaufen, ?demo=entzogen, ?demo=freigabe, ?demo=imap, ?demo=imap-passwort, ?demo=google, ?demo=nur-google, ?demo=google-gesperrt; Englisch: in den Einstellungen, ?lang=en oder ?lang=en-US",
  );
}

import { DemoBackend } from "./demo-backend";

/** Ersetzt die Rust-Kommandos durch Beispieldaten, bevor Angular startet. */
export function installDemoMode(): void {
  DemoBackend.install(new URLSearchParams(location.search).get("demo"));
  console.info(
    "Daylane-Demo: Beispieldaten statt Rust-Kern. Varianten: ?demo=abgemeldet, ?demo=ohne-client-id, ?demo=alte-datenbank, ?demo=offline, ?demo=voller-tag, ?demo=ein-konto, ?demo=abgelaufen, ?demo=entzogen, ?demo=freigabe",
  );
}

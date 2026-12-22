/**
 * Wörter im vorderen Teil einer Adresse, an denen man automatische Absender
 * erkennt. „info“, „kontakt“ oder „support“ fehlen mit Absicht: Dahinter
 * sitzen oft Menschen, und eine übersehene Nachricht wiegt schwerer als eine
 * automatische zu viel.
 */
const AUTOMATIC_WORDS = new Set([
  "alert", "alerts", "auto", "automated", "benachrichtigung", "benachrichtigungen", "billing",
  "bounce", "bounces", "buchhaltung", "daemon", "digest", "invoice", "invoices", "mailer",
  "marketing", "news", "newsletter", "notification", "notifications", "notify", "postmaster",
  "rechnung", "rechnungen", "system", "ticket", "tickets", "ticketsystem", "updates",
]);

/** „noreply“, „no-reply“, „do_not_reply“, „nicht-antworten“ usw. */
const NO_REPLY = /(?:no|not|dont|never)[._-]?reply|(?:keine|nicht)[._-]?antwort/;

/**
 * Schreibt hier vermutlich ein Mensch? Entscheidet allein anhand der Adresse;
 * wen die Regel falsch einordnet, den sortiert man von Hand um.
 */
export function looksLikePerson(address: string | null): boolean {
  const local = address?.trim().toLowerCase().split("@")[0];
  if (!local || NO_REPLY.test(local)) {
    return false;
  }
  return !local.split(/[^\p{L}]+/u).some((word) => AUTOMATIC_WORDS.has(word));
}

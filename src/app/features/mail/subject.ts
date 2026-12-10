/**
 * Vorsilben von Antworten und Weiterleitungen in verbreiteten Sprachen,
 * auch gezählt („AW[2]:“) oder mit vollbreitem Doppelpunkt.
 */
const REPLY_PREFIX = /^\s*(?:re|aw|antw|wg|fw|fwd|sv|vs|tr|rif|enc|res)\s*(?:\[\d+\]|\(\d+\))?\s*[:：]\s*/i;

/** Betreff ohne „AW:“, „Re:“, „WG:“ usw. am Anfang, für Konversationen. */
export function conversationSubject(subject: string | null): string {
  let rest = subject ?? "";
  for (let previous = ""; previous !== rest; ) {
    previous = rest;
    rest = rest.replace(REPLY_PREFIX, "");
  }
  return rest.trim();
}

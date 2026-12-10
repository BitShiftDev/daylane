import { Recipient } from "./mail-api";

/** Ergebnis von `parseRecipients`: erkannte Empfänger und unverständliche Teile. */
export interface ParsedRecipients {
  recipients: Recipient[];
  invalid: string[];
}

/**
 * Liest eine Empfängerzeile wie `Anna Berger <anna@example.org>, ben@example.org`.
 * Getrennt wird an Komma und Semikolon, außer in Anführungszeichen oder spitzen
 * Klammern; so bleibt `"Berger, Anna" <anna@example.org>` ein Empfänger.
 */
export function parseRecipients(line: string): ParsedRecipients {
  const recipients: Recipient[] = [];
  const invalid: string[] = [];
  for (const part of splitRecipients(line)) {
    const recipient = parseRecipient(part);
    if (recipient) {
      recipients.push(recipient);
    } else {
      invalid.push(part);
    }
  }
  return { recipients, invalid };
}

/** Schreibt Empfänger so, dass `parseRecipients` sie unverändert zurückliest. */
export function formatRecipients(recipients: readonly Recipient[]): string {
  return recipients
    .filter((r) => r.address)
    .map((r) => {
      const name = r.name?.trim();
      if (!name || name === r.address) {
        return r.address;
      }
      const quoted = /[,;"<>]/.test(name) ? `"${name.replaceAll('"', "'")}"` : name;
      return `${quoted} <${r.address}>`;
    })
    .join(", ");
}

/** Grobe Prüfung wie im Rust-Kern; ob es die Adresse gibt, weiß erst der Anbieter. */
export function isPlausibleAddress(address: string): boolean {
  return /^[^\s@<>]+@[^\s@<>.]+(?:\.[^\s@<>.]+)+$/.test(address);
}

function splitRecipients(line: string): string[] {
  const parts: string[] = [];
  let current = "";
  let quoted = false;
  let angled = false;
  for (const char of line) {
    if (char === '"' && !angled) {
      quoted = !quoted;
    } else if (char === "<" && !quoted) {
      angled = true;
    } else if (char === ">" && !quoted) {
      angled = false;
    } else if ((char === "," || char === ";") && !quoted && !angled) {
      parts.push(current);
      current = "";
      continue;
    }
    current += char;
  }
  parts.push(current);
  return parts.map((p) => p.trim()).filter((p) => p.length > 0);
}

function parseRecipient(part: string): Recipient | null {
  const angled = /^(.*?)<([^<>]*)>$/.exec(part);
  const address = (angled ? angled[2] : part).trim();
  if (!isPlausibleAddress(address)) {
    return null;
  }
  const name = angled?.[1].trim().replace(/^"(.*)"$/, "$1").trim() || null;
  return { name, address };
}

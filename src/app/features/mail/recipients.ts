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

/** Der Empfänger, an dem der Cursor steht: Lage in der Zeile und getippter Text. */
export interface RecipientSegment {
  /** Erstes Zeichen des Empfängers, nach Trenner und Leerraum. */
  start: number;
  /** Erstes Zeichen nach dem Empfänger: der nächste Trenner oder das Zeilenende. */
  end: number;
  /** Getippter Text bis zum Cursor, ohne Leerraum am Rand. */
  text: string;
}

/**
 * Sucht in einer Empfängerzeile den Empfänger, an dem der Cursor (`caret`)
 * steht. Trenner wie bei `parseRecipients`: Komma und Semikolon außerhalb
 * von Anführungszeichen und spitzen Klammern.
 */
export function recipientSegment(line: string, caret: number): RecipientSegment {
  const at = Math.max(0, Math.min(caret, line.length));
  let start = 0;
  let end = line.length;
  let quoted = false;
  let angled = false;
  for (let i = 0; i < line.length; i++) {
    const char = line[i];
    if (char === '"' && !angled) {
      quoted = !quoted;
    } else if (char === "<" && !quoted) {
      angled = true;
    } else if (char === ">" && !quoted) {
      angled = false;
    } else if ((char === "," || char === ";") && !quoted && !angled) {
      if (i < at) {
        start = i + 1;
      } else {
        end = i;
        break;
      }
    }
  }
  while (start < at && /\s/.test(line[start])) {
    start++;
  }
  return { start, end, text: line.slice(start, at).trim() };
}

/**
 * Setzt `recipient` an die Stelle von `segment` und hängt einen Trenner an,
 * damit gleich der nächste Empfänger folgen kann. Gibt die neue Zeile und
 * die Cursorposition dahinter zurück.
 */
export function insertRecipient(
  line: string,
  segment: RecipientSegment,
  recipient: Recipient,
): { line: string; caret: number } {
  const before = line.slice(0, segment.start);
  const after = line.slice(segment.end).replace(/^[\s,;]*/, "");
  const lead = before.length > 0 && !/\s$/.test(before) ? " " : "";
  const inserted = `${before}${lead}${formatRecipients([recipient])}, `;
  return {
    line: after ? `${inserted}${after}` : inserted,
    caret: inserted.length,
  };
}

/** Kleingeschriebene Adressen der Zeile außer der an `segment`, für Vorschläge ohne Doppelte. */
export function otherAddresses(line: string, segment: RecipientSegment): Set<string> {
  const rest = `${line.slice(0, segment.start)},${line.slice(segment.end)}`;
  return new Set(
    parseRecipients(rest)
      .recipients.map((r) => r.address?.toLowerCase())
      .filter((a): a is string => !!a),
  );
}

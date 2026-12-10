import { ComposeKind, MessageDetail, MessageSummary, Recipient } from "./mail-api";
import { formatRecipients } from "./recipients";

/** Vorbelegung des Verfassen-Formulars. Empfänger als Zeile, wie man sie tippt. */
export interface ComposeDraft {
  /** Neu je geöffnetem Formular, damit ein neues Formular frisch beginnt. */
  id: number;
  kind: ComposeKind;
  /** Bezugsmail bei Antworten und Weiterleitungen. */
  source: MessageSummary | null;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
}

/** Vorsilben, wie sie Outlook auf Deutsch setzt. */
const REPLY_PREFIX = "AW: ";
const FORWARD_PREFIX = "WG: ";
const HAS_REPLY_PREFIX = /^\s*(?:re|aw|antw)\s*:/i;
const HAS_FORWARD_PREFIX = /^\s*(?:wg|fw|fwd)\s*:/i;

export function replySubject(subject: string | null): string {
  const s = subject?.trim() ?? "";
  return HAS_REPLY_PREFIX.test(s) ? s : REPLY_PREFIX + s;
}

export function forwardSubject(subject: string | null): string {
  const s = subject?.trim() ?? "";
  return HAS_FORWARD_PREFIX.test(s) ? s : FORWARD_PREFIX + s;
}

/**
 * Empfänger einer Antwort. „Allen antworten“ nimmt Absender und An-Empfänger
 * nach „An“ und die Cc-Empfänger nach „Cc“, ohne das eigene Konto und ohne
 * doppelte Adressen.
 */
export function replyRecipients(
  kind: "reply" | "replyAll",
  source: MessageSummary,
  detail: MessageDetail | null,
  ownAddress: string | null,
): { to: Recipient[]; cc: Recipient[] } {
  const from: Recipient[] = source.fromAddress
    ? [{ name: source.fromName, address: source.fromAddress }]
    : [];
  // Auf eine eigene Mail geht die Antwort an deren Empfänger, wie in Outlook.
  const ownMail =
    !!ownAddress && source.fromAddress?.toLowerCase() === ownAddress.toLowerCase();
  if (kind === "reply") {
    const to = ownMail && detail ? detail.toRecipients.filter((r) => r.address) : from;
    return { to, cc: [] };
  }
  if (!detail) {
    return { to: from, cc: [] };
  }
  const seen = new Set<string>();
  const keep = (r: Recipient) => {
    const key = r.address?.toLowerCase();
    if (!key || seen.has(key)) {
      return false;
    }
    seen.add(key);
    return true;
  };
  if (ownAddress) {
    seen.add(ownAddress.toLowerCase());
  }
  const to = [...from, ...detail.toRecipients].filter(keep);
  const cc = detail.ccRecipients.filter(keep);
  return { to, cc };
}

let nextId = 1;

export function newDraft(): ComposeDraft {
  return { id: nextId++, kind: "new", source: null, to: "", cc: "", bcc: "", subject: "" };
}

/** Antwort oder Weiterleitung zu `source`; `detail` liefert die übrigen Empfänger. */
export function draftFor(
  kind: Exclude<ComposeKind, "new">,
  source: MessageSummary,
  detail: MessageDetail | null,
  ownAddress: string | null,
): ComposeDraft {
  if (kind === "forward") {
    return {
      ...newDraft(),
      kind,
      source,
      subject: forwardSubject(source.subject),
    };
  }
  const { to, cc } = replyRecipients(kind, source, detail, ownAddress);
  return {
    ...newDraft(),
    kind,
    source,
    to: formatRecipients(to),
    cc: formatRecipients(cc),
    subject: replySubject(source.subject),
  };
}

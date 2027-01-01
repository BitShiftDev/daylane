import { texts } from "../../texts/texts";
import type { Account } from "../account/account-api";
import {
  AttachmentItem,
  ComposeKind,
  DraftDetail,
  MessageDetail,
  MessageSummary,
  Recipient,
} from "./mail-api";
import { formatRecipients } from "./recipients";
import type { PlacedSignature, TextSignature } from "./signature-mark";

/** Vorbelegung des Verfassen-Formulars. Empfänger als Zeile, wie man sie tippt. */
export interface ComposeDraft {
  /** Neu je geöffnetem Formular, damit ein neues Formular frisch beginnt. */
  id: number;
  /** Konto, aus dem die Mail geschrieben wird; dort liegt auch der Entwurf. */
  accountId: string;
  kind: ComposeKind;
  /** Gespeicherter Entwurf, den das Formular weiterbearbeitet; `null` bei einem neuen. */
  outboxId: string | null;
  /** Bezugsmail bei Antworten und Weiterleitungen, soweit sie lokal liegt. */
  source: MessageSummary | null;
  sourceMessageId: string | null;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  /** Eigener Text als HTML; leer bei einem neuen Formular. */
  body: string;
  /** Signatur in `body`; `null` bei einem fortgesetzten Entwurf, bis das Formular nach ihr gesucht hat. */
  signature: TextSignature | null;
  /** ID der Vorgabe, mit der die Mail begann oder die der letzte Wechsel des Absenders brachte. */
  defaultSignature: string | null;
  attachments: AttachmentItem[];
  /** Am Entwurf beim Anbieter hängen Dateien, die nur dort liegen. */
  hasRemoteAttachments: boolean;
  /** Enthält Eingaben, die noch nicht gespeichert sind; das Formular holt das nach. */
  unsaved?: boolean;
}

/** Vorsilben beider Sprachen; steht schon eine da, kommt keine zweite davor. */
const HAS_REPLY_PREFIX = /^\s*(?:re|aw|antw)\s*:/i;
const HAS_FORWARD_PREFIX = /^\s*(?:wg|fw|fwd)\s*:/i;

export function replySubject(subject: string | null): string {
  const s = subject?.trim() ?? "";
  return HAS_REPLY_PREFIX.test(s) ? s : texts.compose.replyPrefix + s;
}

export function forwardSubject(subject: string | null): string {
  const s = subject?.trim() ?? "";
  return HAS_FORWARD_PREFIX.test(s) ? s : texts.compose.forwardPrefix + s;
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

/** Neue Mail, auf Wunsch mit `signature` unter einer leeren Zeile zum Schreiben. */
export function newDraft(accountId: string, signature: PlacedSignature | null = null): ComposeDraft {
  return {
    id: nextId++,
    accountId,
    kind: "new",
    outboxId: null,
    source: null,
    sourceMessageId: null,
    to: "",
    cc: "",
    bcc: "",
    subject: "",
    body: signature ? `<p></p>${signature.html}` : "",
    signature: {
      placed: signature && { id: signature.id, html: signature.html, index: 1 },
      changed: false,
      open: signature === null,
      alone: true,
    },
    defaultSignature: signature?.id ?? null,
    attachments: [],
    hasRemoteAttachments: false,
  };
}

/** Derselbe Entwurf in einem frischen Formular, nach „Rückgängig“. */
export function reopenedDraft(draft: ComposeDraft): ComposeDraft {
  return { ...draft, id: nextId++, unsaved: true };
}

/** Ein gespeicherter Entwurf zum Weiterbearbeiten; `defaultSignature` ist die Vorgabe seines Kontos. */
export function draftFromDetail(
  accountId: string,
  detail: DraftDetail,
  defaultSignature: string | null = null,
): ComposeDraft {
  return {
    ...newDraft(accountId),
    kind: detail.kind,
    outboxId: detail.id,
    source: detail.source,
    sourceMessageId: detail.sourceMessageId,
    to: formatRecipients(detail.to),
    cc: formatRecipients(detail.cc),
    bcc: formatRecipients(detail.bcc),
    subject: detail.subject,
    body: detail.bodyHtml,
    signature: null,
    defaultSignature,
    attachments: detail.attachments,
    hasRemoteAttachments: detail.hasRemoteAttachments,
  };
}

/** Antwort oder Weiterleitung zu `source`; `detail` liefert die übrigen Empfänger, `signature` steht darunter. */
export function draftFor(
  account: Account,
  kind: Exclude<ComposeKind, "new">,
  source: MessageSummary,
  detail: MessageDetail | null,
  signature: PlacedSignature | null = null,
): ComposeDraft {
  if (kind === "forward") {
    return {
      ...newDraft(account.id, signature),
      kind,
      source,
      sourceMessageId: source.id,
      subject: forwardSubject(source.subject),
    };
  }
  const { to, cc } = replyRecipients(kind, source, detail, account.email);
  return {
    ...newDraft(account.id, signature),
    kind,
    source,
    sourceMessageId: source.id,
    to: formatRecipients(to),
    cc: formatRecipients(cc),
    subject: replySubject(source.subject),
  };
}

import { language, texts } from "../../texts/texts";
import type { MessageBody, MessageDetail, MessageSummary, Recipient } from "./mail-api";
import {
  CONTENT_STYLE,
  type InlineImages,
  contentSecurityPolicy,
  escapeHtml,
  plainTextHtml,
  sanitizeMailHtml,
} from "./mail-html";
import { receivedFull } from "./received-label";

/** Eine Mail mit allem, was auf dem Papier stehen soll. */
export interface PrintableMail {
  message: MessageSummary;
  detail: MessageDetail;
  images: InlineImages;
  /** Externe Bilder nur, wenn sie für diese Mail schon freigegeben sind. */
  allowRemote: boolean;
  /** Namen der Anhänge; `null`, wenn sie sich nicht laden ließen. */
  attachments: readonly string[] | null;
}

/**
 * Gestaltung des Blatts. Sonderformen der Schrift für „:“ und „-“ zwischen
 * Ziffern fehlten beim Kopieren aus dem PDF, daher `no-contextual`. Der Kopf
 * liegt über der Mail und ist deckend: Was sie nach oben schiebt, verdeckt ihn nicht.
 */
const PAGE_STYLE = `
:root { color-scheme: light; }
html { background: #ffffff; color: #1c1d21; }
body { margin: 0; font: 10.5pt/1.45 system-ui, sans-serif; overflow-wrap: anywhere; }
body { font-variant-ligatures: no-contextual; }
h1 { margin: 0 0 8pt; font-size: 15pt; line-height: 1.25; }
header { margin: 0 0 14pt; }
table.head { border-bottom: 1px solid #b9bdc8; padding-bottom: 8pt; width: 100%; }
.head th { width: 1%; padding: 1pt 12pt 1pt 0; color: #5b5f6b; font-weight: 500; text-align: left; vertical-align: top; white-space: nowrap; }
.head td { padding: 1pt 0; }
header { position: relative; z-index: 1; background: #ffffff; }
.mail { position: relative; z-index: 0; }
`;

/** Nutzbare Breite auf A4 bei 15 mm Rand, in CSS-Pixeln. */
const PAGE_WIDTH = 680;

/**
 * Dokument zum Drucken: Kopf mit Betreff, Absender und Empfängern, darunter die
 * bereinigte Mail, immer hell. Sie steht in einem eigenen Schattenbaum, damit
 * ihre Stile den Kopf nicht verändern; ein Absender könnte sich auf dem
 * Papier sonst als jemand anderes ausgeben.
 */
export function printDocument(mail: PrintableMail): string {
  const { message, detail, allowRemote } = mail;
  const t = texts.mail.print;
  const title = escapeHtml(message.subject || texts.common.noSubject);
  const rows = [
    [t.from, personText({ name: message.fromName, address: message.fromAddress })],
    [t.to, detail.toRecipients.map(personText).join(", ")],
    [t.cc, detail.ccRecipients.map(personText).join(", ")],
    [t.date, receivedFull(message.receivedAt)],
    [t.attachments, mail.attachments === null ? t.attachmentsUnknown : mail.attachments.join(", ")],
  ]
    .filter(([, text]) => text)
    .map(([label, text]) => `<tr><th scope="row">${label}</th><td>${escapeHtml(text)}</td></tr>`)
    .join("");
  return (
    `<!doctype html><html lang="${language()}"><head>` +
    '<meta charset="utf-8">' +
    '<meta name="referrer" content="no-referrer">' +
    `<meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy(allowRemote)}">` +
    `<title>${title}</title><style>${PAGE_STYLE}</style></head><body>` +
    `<header><h1>${title}</h1><table class="head">${rows}</table></header>` +
    '<div class="mail"><template shadowrootmode="open">' +
    `<style>${CONTENT_STYLE}a { color: inherit; }</style>${bodyHtml(detail.body, allowRemote, mail.images)}` +
    "</template></div></body></html>"
  );
}

/** Dateiname für das PDF ohne Endung, etwa „2026-12-08 Rechnung Dezember“; so sortieren sich Belege nach Datum. */
export function printName({ subject, receivedAt }: MessageSummary): string {
  const name = subject?.trim() || texts.mail.print.fileName;
  return receivedAt ? `${isoDay(new Date(receivedAt))} ${name}` : name;
}

/** Tag in Ortszeit als `JJJJ-MM-TT`. */
function isoDay(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function bodyHtml(body: MessageBody, allowRemote: boolean, images: InlineImages): string {
  return body.contentType === "html"
    ? fitToPage(sanitizeMailHtml(body.content, allowRemote, images).html)
    : plainTextHtml(body.content);
}

/**
 * Feste Breiten für den Bildschirm ragten über das Blatt hinaus, und WebKit
 * schnitte dort ab. Ein `<template>` führt dabei nichts aus und lädt nichts.
 */
function fitToPage(html: string): string {
  const template = document.createElement("template");
  template.innerHTML = html;
  for (const element of template.content.querySelectorAll<HTMLElement>("[width], [style]")) {
    const fit = element.tagName === "TABLE" ? "100%" : "auto";
    if (Number(element.getAttribute("width")?.replace(/px$/, "")) > PAGE_WIDTH) {
      element.removeAttribute("width");
      element.style.width = fit;
    }
    if (element.style.width.endsWith("px") && parseFloat(element.style.width) > PAGE_WIDTH) {
      element.style.width = fit;
    }
    if (element.style.minWidth.endsWith("px") && parseFloat(element.style.minWidth) > PAGE_WIDTH) {
      element.style.minWidth = "0";
    }
  }
  return template.innerHTML;
}

function personText({ name, address }: Recipient): string {
  return name && address && name !== address ? `${name} <${address}>` : (name ?? address ?? "");
}

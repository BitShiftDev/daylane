import DOMPurify from "dompurify";

import type { MessageBody } from "./mail-api";

/**
 * Sichere Anzeige von Mailtexten.
 *
 * Fremdes HTML ist das größte Sicherheitsrisiko der App. Es wird dreifach
 * abgesichert:
 * 1. DOMPurify entfernt Skripte, Ereignis-Attribute, Formulare und alles, was
 *    nachlädt oder navigiert.
 * 2. Das Ergebnis läuft in einem iframe mit `sandbox` ohne `allow-scripts`.
 * 3. Eine eigene Content Security Policy im Dokument erlaubt keine Skripte und
 *    externe Bilder erst, wenn sie jemand anfordert.
 */

/** Ergebnis der Aufbereitung für das iframe. */
export interface MailDocument {
  /** Vollständiges HTML-Dokument für `srcdoc`, bereits bereinigt. */
  html: string;
  /** Wie viele externe Inhalte (Bilder, Hintergründe) blockiert wurden. */
  blockedRemote: number;
}

/** Adresse, die etwas aus dem Netz lädt: `http:`, `https:` oder `//host`. */
const REMOTE_URL = /^\s*(?:https?:)?\/\//i;

/** `url(...)` in CSS, das auf eine Adresse im Netz zeigt. */
const CSS_REMOTE_URL = /url\(\s*(['"]?)\s*(?:https?:)?\/\/[^'")]*\1\s*\)/gi;

/** Attribute, über die Elemente Bilder oder Medien laden. */
const LOADING_ATTRIBUTES = ["src", "srcset", "background", "poster"];

/** Elemente, die in einer Mail nichts verloren haben. */
const FORBIDDEN_TAGS = [
  "base",
  "link",
  "meta",
  "form",
  "input",
  "button",
  "select",
  "option",
  "textarea",
  "iframe",
  "frame",
  "frameset",
  "object",
  "embed",
  "audio",
  "video",
  "source",
  "track",
  "portal",
];

/** Grundgestaltung; die Mail selbst darf sie überschreiben. */
const BASE_STYLE = `
:root { color-scheme: light; }
html { background: #ffffff; color: #1c1d21; }
body {
  margin: 0;
  padding: 1rem 1.5rem 2rem;
  font: 14px/1.5 system-ui, sans-serif;
  overflow-wrap: anywhere;
}
img { max-width: 100%; height: auto; }
pre.plain { margin: 0; font: inherit; white-space: pre-wrap; }
blockquote { margin: 0 0 0 0.5rem; padding-left: 0.75rem; border-left: 3px solid #c8ccd6; }
`;

/** Baut aus dem Mailtext das Dokument für das iframe. */
export function mailDocument(body: MessageBody, allowRemote: boolean): MailDocument {
  const { html, blockedRemote } =
    body.contentType === "html"
      ? sanitizeMailHtml(body.content, allowRemote)
      : { html: plainTextHtml(body.content), blockedRemote: 0 };
  return {
    html:
      "<!doctype html><html><head>" +
      '<meta charset="utf-8">' +
      '<meta name="referrer" content="no-referrer">' +
      `<meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy(allowRemote)}">` +
      `<style>${BASE_STYLE}</style>` +
      `</head><body>${html}</body></html>`,
    blockedRemote,
  };
}

/**
 * Richtlinie für das Mail-Dokument. Ohne Freigabe darf es nur eingebettete
 * Bilder (`data:`) zeigen; Skripte, Verbindungen und Frames gibt es nie.
 */
export function contentSecurityPolicy(allowRemote: boolean): string {
  const remote = allowRemote ? " https:" : "";
  return [
    "default-src 'none'",
    "style-src 'unsafe-inline'",
    `img-src data:${remote}`,
    `font-src data:${remote}`,
  ].join("; ");
}

/**
 * Bereinigt Mail-HTML. Ohne `allowRemote` werden externe Bilder und
 * CSS-Hintergründe entfernt und gezählt.
 */
export function sanitizeMailHtml(html: string, allowRemote: boolean): MailDocument {
  const purify = DOMPurify(window);
  let blockedRemote = 0;

  const stripRemoteCss = (css: string): string =>
    css.replace(CSS_REMOTE_URL, () => {
      blockedRemote++;
      return "none";
    });

  purify.addHook("uponSanitizeElement", (node, data) => {
    if (!allowRemote && data.tagName === "style" && node.textContent) {
      node.textContent = stripRemoteCss(node.textContent);
    }
  });

  purify.addHook("afterSanitizeAttributes", (node) => {
    if (!(node instanceof Element)) {
      return;
    }
    if (node.tagName === "A") {
      // Links öffnet die App selbst im Systembrowser; kein Ziel im iframe.
      node.removeAttribute("target");
      node.setAttribute("rel", "noopener noreferrer");
    }
    if (allowRemote) {
      return;
    }
    for (const name of LOADING_ATTRIBUTES) {
      const value = node.getAttribute(name);
      if (value !== null && isRemote(name, value)) {
        node.removeAttribute(name);
        blockedRemote++;
      }
    }
    const style = node.getAttribute("style");
    if (style) {
      node.setAttribute("style", stripRemoteCss(style));
    }
  });

  const clean = purify.sanitize(withHeadStyles(html), {
    USE_PROFILES: { html: true },
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ["ping", "formaction", "http-equiv"],
    FORCE_BODY: true,
  });
  return { html: clean, blockedRemote };
}

/** Reiner Text als HTML: maskiert, Zeilen erhalten, Webadressen als Links. */
export function plainTextHtml(text: string): string {
  const linked = escapeHtml(text).replace(
    /\bhttps?:\/\/[^\s<>"']+[^\s<>"'.,;:!?)\]]/g,
    (url) => `<a href="${url}" rel="noopener noreferrer">${url}</a>`,
  );
  return `<pre class="plain">${linked}</pre>`;
}

/**
 * Mails haben ihre Stilangaben oft im `<head>`. DOMPurify liefert nur den
 * Inhalt von `<body>`; deshalb wandern `<style>`-Elemente vorher dorthin.
 * `DOMParser` führt dabei nichts aus und lädt nichts.
 */
function withHeadStyles(html: string): string {
  const doc = new DOMParser().parseFromString(html, "text/html");
  doc.body.prepend(...Array.from(doc.head.querySelectorAll("style")));
  return doc.body.innerHTML;
}

function isRemote(attribute: string, value: string): boolean {
  if (attribute === "srcset") {
    return value.split(",").some((candidate) => REMOTE_URL.test(candidate));
  }
  return REMOTE_URL.test(value);
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

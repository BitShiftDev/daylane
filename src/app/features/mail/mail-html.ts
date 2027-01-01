import DOMPurify from "dompurify";

import type { InlineImage, MessageBody } from "./mail-api";
import { lightCss } from "./mail-light";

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
  /**
   * Die Mail setzt selbst Text- oder Hintergrundfarben. Dann steht sie in ihrer
   * hellen Fassung auf Weiß, denn auf anderem Grund wären ihre Farben oft nicht
   * mehr lesbar.
   */
  ownColors: boolean;
  /** Das Dokument trägt die Farben der App (`MailColors`). */
  themed: boolean;
  /** Das Dokument ist dunkel gestaltet. */
  dark: boolean;
}

/** Farben der App für Mails, die keine eigenen mitbringen, jeweils als `#rrggbb`. */
export interface MailColors {
  dark: boolean;
  bg: string;
  text: string;
  accent: string;
}

/** Adresse, die etwas aus dem Netz lädt: `http:`, `https:` oder `//host`. */
const REMOTE_URL = /^\s*(?:https?:)?\/\//i;

/** `url(...)` in CSS, das auf eine Adresse im Netz zeigt. */
const CSS_REMOTE_URL = /url\(\s*(['"]?)\s*(?:https?:)?\/\/[^'")]*\1\s*\)/gi;

/** Eine Farbangabe in CSS: `color`, `background`, `background-color` oder `background-image`. */
const CSS_COLOR = /(?:^|[\s;{])(?:color|background(?:-color|-image)?)\s*:/i;

/** HTML-Attribute für Farben: `<font color>`, `<td bgcolor>`, `<body text>` usw. */
const COLOR_ATTRIBUTES = ["color", "bgcolor", "background", "text", "link", "vlink", "alink"];

/** Attribute, über die Elemente Bilder oder Medien laden. */
const LOADING_ATTRIBUTES = ["src", "srcset", "background", "poster"];

/** `cid:…`, der Verweis auf ein Bild, das an derselben Mail hängt. */
const CID_URL = /^\s*cid:(.+)$/i;

/** `url(cid:…)` in CSS. */
const CSS_CID_URL = /url\(\s*(['"]?)\s*cid:([^'")]+)\1\s*\)/gi;

/** Eingebettete Bilder: `data:`-Adresse je Content-ID, klein geschrieben (`inlineImageMap`). */
export type InlineImages = ReadonlyMap<string, string>;

const NO_IMAGES: InlineImages = new Map();

/**
 * Ordnet Bilder so, dass Verweise im Text sie unabhängig von der Schreibweise
 * finden. Nur `data:`-Adressen kommen infrage, damit nichts nachlädt.
 */
export function inlineImageMap(images: readonly InlineImage[]): InlineImages {
  return new Map(
    images
      .filter(({ url }) => url.startsWith("data:image/"))
      .map(({ contentId, url }) => [contentId.toLowerCase(), url]),
  );
}

/** Der Text verweist auf Bilder, die an der Mail hängen. */
export function hasInlineImages(body: MessageBody): boolean {
  return body.contentType === "html" && /cid:/i.test(body.content);
}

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

/** Bilder, reiner Text und Zitate, auf dem Bildschirm wie im Druck. */
export const CONTENT_STYLE = `
img { max-width: 100%; height: auto; }
pre.plain { margin: 0; font: inherit; white-space: pre-wrap; }
blockquote { margin: 0 0 0 0.5rem; padding-left: 0.75rem; border-left: 3px solid #c8ccd6; }
`;

/** Grundgestaltung; die Mail selbst darf sie überschreiben. */
const BASE_STYLE = `
body {
  margin: 0;
  padding: 1rem 1.5rem 2rem;
  font: 14px/1.5 system-ui, sans-serif;
  overflow-wrap: anywhere;
}
${CONTENT_STYLE}`;

/** Schwarz auf Weiß, für Mails mit eigenen Farben und auf Wunsch; die Mail darf sie überschreiben. */
const PLAIN_STYLE = `
:root { color-scheme: light; }
html { background: #ffffff; color: #1c1d21; }
`;

/** Farben der App. Ihre Variablen erreichen das iframe nicht, deshalb stehen die Werte selbst darin. */
function themedStyle({ dark, bg, text, accent }: MailColors): string {
  return `
:root { color-scheme: ${dark ? "dark" : "light"}; }
html { background: ${bg}; color: ${text}; }
a { color: ${accent}; }
blockquote { border-left-color: color-mix(in srgb, ${accent} 35%, ${bg}); }
`;
}

/**
 * Baut aus dem Mailtext das Dokument für das iframe. Mit `colors` trägt es die
 * Farben der App, sofern die Mail keine eigenen mitbringt.
 */
export function mailDocument(
  body: MessageBody,
  allowRemote: boolean,
  colors: MailColors | null = null,
  images: InlineImages = NO_IMAGES,
): MailDocument {
  const { html, blockedRemote, ownColors } =
    body.contentType === "html"
      ? sanitizeMailHtml(body.content, allowRemote, images)
      : { html: plainTextHtml(body.content), blockedRemote: 0, ownColors: false };
  const theme = ownColors ? null : colors;
  return {
    html:
      "<!doctype html><html><head>" +
      '<meta charset="utf-8">' +
      '<meta name="referrer" content="no-referrer">' +
      `<meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy(allowRemote)}">` +
      `<style>${BASE_STYLE}${theme ? themedStyle(theme) : PLAIN_STYLE}</style>` +
      `</head><body>${html}</body></html>`,
    blockedRemote,
    ownColors,
    themed: theme !== null,
    dark: theme?.dark ?? false,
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

/** Bereinigtes Mail-HTML, noch ohne Dokument drumherum. */
export interface SanitizedMail {
  html: string;
  blockedRemote: number;
  ownColors: boolean;
}

/**
 * Bereinigt Mail-HTML. Ohne `allowRemote` werden externe Bilder und
 * CSS-Hintergründe entfernt und gezählt. Bilder aus `images` treten an die
 * Stelle ihrer `cid:`-Verweise; sie laden nichts nach. Von einer Mail mit
 * eigenem dunklen Stil bleibt die helle Fassung, unabhängig vom System
 * (`lightCss`). Nebenbei wird vermerkt, ob die Mail eigene Farben setzt.
 */
export function sanitizeMailHtml(
  html: string,
  allowRemote: boolean,
  images: InlineImages = NO_IMAGES,
): SanitizedMail {
  const purify = DOMPurify(window);
  const source = withHeadStyles(html);
  let blockedRemote = 0;
  let ownColors = source.bodyColors;

  const stripRemoteCss = (css: string): string =>
    css.replace(CSS_REMOTE_URL, () => {
      blockedRemote++;
      return "none";
    });

  const embedCss = (css: string): string =>
    css.replace(CSS_CID_URL, (reference, _quote, id: string) => {
      const url = images.get(contentId(id));
      return url ? `url("${url}")` : reference;
    });

  purify.addHook("uponSanitizeElement", (node, data) => {
    if (data.tagName !== "style" || !node.textContent) {
      return;
    }
    ownColors ||= CSS_COLOR.test(node.textContent);
    node.textContent = embedCss(lightCss(node.textContent));
    if (!allowRemote) {
      node.textContent = stripRemoteCss(node.textContent);
    }
  });

  purify.addHook("afterSanitizeAttributes", (node) => {
    if (!(node instanceof Element)) {
      return;
    }
    ownColors ||= hasColors(node);
    if (node.tagName === "A") {
      // Links öffnet die App selbst im Systembrowser; kein Ziel im iframe.
      node.removeAttribute("target");
      node.setAttribute("rel", "noopener noreferrer");
    }
    embedImages(node, images);
    const css = node.getAttribute("style");
    if (css) {
      node.setAttribute("style", embedCss(lightCss(css)));
    }
    const media = node.getAttribute("media");
    if (media) {
      node.setAttribute("media", lightCss(media));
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

  const clean = purify.sanitize(source.html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: FORBIDDEN_TAGS,
    FORBID_ATTR: ["ping", "formaction", "http-equiv"],
    FORCE_BODY: true,
  });
  return { html: clean, blockedRemote, ownColors };
}

/** Farbattribute oder Farben im `style` eines Elements. */
function hasColors(element: Element): boolean {
  if (COLOR_ATTRIBUTES.some((name) => element.hasAttribute(name))) {
    return true;
  }
  const style = element.getAttribute("style");
  return style !== null && CSS_COLOR.test(style);
}

/** Setzt eingebettete Bilder in `src` und `background` ein. */
function embedImages(element: Element, images: InlineImages): void {
  for (const name of ["src", "background"]) {
    const id = CID_URL.exec(element.getAttribute(name) ?? "")?.[1];
    const url = id ? images.get(contentId(id)) : undefined;
    if (url) {
      element.setAttribute(name, url);
    }
  }
}

/** Content-ID aus einem Verweis: klein geschrieben und ohne `%40` und Ähnliches. */
function contentId(reference: string): string {
  const id = reference.trim().toLowerCase();
  try {
    return decodeURIComponent(id);
  } catch {
    return id;
  }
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
 * Die Attribute von `<body>` gehen dabei verloren; ob sie Farben setzen,
 * zählt trotzdem. `DOMParser` führt dabei nichts aus und lädt nichts.
 */
function withHeadStyles(html: string): { html: string; bodyColors: boolean } {
  const doc = new DOMParser().parseFromString(html, "text/html");
  doc.body.prepend(...Array.from(doc.head.querySelectorAll("style")));
  return { html: doc.body.innerHTML, bodyColors: hasColors(doc.body) };
}

function isRemote(attribute: string, value: string): boolean {
  if (attribute === "srcset") {
    return value.split(",").some((candidate) => REMOTE_URL.test(candidate));
  }
  return REMOTE_URL.test(value);
}

export function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

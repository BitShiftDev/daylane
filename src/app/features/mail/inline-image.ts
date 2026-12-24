import { Node, mergeAttributes } from "@tiptap/core";

import { texts } from "../../texts/texts";
import { MAX_INLINE_IMAGE_SIZE } from "./mail-api";
import type { InlineImages } from "./mail-html";

/** Bildarten, die jedes Mailprogramm zeigt; Spiegel von `EMBEDDABLE_TYPES`. */
export const INLINE_IMAGE_TYPES = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/** Breiter zeigt eine Mail ein Bild nicht. Outlook kennt kein `max-width`, deshalb steht die Breite am Bild. */
const MAX_SHOWN_WIDTH = 720;

const CID = /^cid:/i;
const DATA_URL = /^data:(image\/(?:png|jpeg|gif|webp));base64,(.+)$/i;

/** Ein Bild, das sich in den Text setzen lässt; andere werden angehängt. */
export function isInlineImage(file: File): boolean {
  return INLINE_IMAGE_TYPES.includes(file.type) && file.size <= MAX_INLINE_IMAGE_SIZE;
}

/** Angaben zu einem Bild im Text. */
export interface PlacedImage {
  contentId: string;
  alt: string;
  width: number | null;
}

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    inlineImage: {
      insertInlineImage: (image: PlacedImage) => ReturnType;
    };
  }
}

/**
 * Bild im Mailtext. Im HTML steht nur der Verweis `cid:…` auf den Anhang; die
 * Bilddaten dazu liefert `source`, solange der Editor offen ist. Bilder mit
 * anderer Adresse kennt der Editor nicht und lässt sie weg.
 */
export const InlineImageNode = Node.create<{ source: (contentId: string) => string | undefined }>({
  name: "inlineImage",
  group: "inline",
  inline: true,
  draggable: true,

  addOptions() {
    return { source: () => undefined };
  },

  addAttributes() {
    return {
      contentId: {
        default: "",
        parseHTML: (element) => element.getAttribute("src")?.replace(CID, "") ?? "",
        renderHTML: ({ contentId }) => ({ src: `cid:${contentId}` }),
      },
      alt: { default: "" },
      width: { default: null },
    };
  },

  parseHTML() {
    return [{ tag: 'img[src^="cid:" i]' }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["img", mergeAttributes(HTMLAttributes, { style: "max-width: 100%; height: auto" })];
  },

  addNodeView() {
    return ({ node }) => {
      const dom = document.createElement("img");
      const { contentId, alt, width } = node.attrs as PlacedImage;
      dom.dataset["contentId"] = contentId;
      dom.alt = alt;
      if (width) {
        dom.width = width;
      }
      showSource(dom, this.options.source);
      return { dom };
    };
  },

  addCommands() {
    return {
      insertInlineImage:
        (image) =>
        ({ commands }) =>
          commands.insertContent({ type: this.name, attrs: image }),
    };
  },
});

/** Setzt nachgeladene Bilddaten in die Bilder unter `root` ein. */
export function refreshImages(
  root: HTMLElement,
  source: (contentId: string) => string | undefined,
): void {
  root
    .querySelectorAll<HTMLImageElement>("img[data-content-id]")
    .forEach((img) => showSource(img, source));
}

function showSource(
  img: HTMLImageElement,
  source: (contentId: string) => string | undefined,
): void {
  const url = source(img.dataset["contentId"] ?? "");
  if (url && img.src !== url) {
    img.src = url;
  }
}

/**
 * Nimmt aus eingefügtem HTML alle Bilder heraus, die nicht schon zu dieser
 * Mail gehören, und nennt die Adressen derer, die in der Zwischenablage selbst
 * liegen. WebKitGTK fügt ein Bildschirmfoto als `blob:` ein, statt es als Datei
 * zu melden. Bilder aus dem Netz bleiben weg: Sie zu laden, verriete die Adresse.
 */
export function takePastedImages(
  html: string,
  known: InlineImages,
): { html: string; urls: string[] } {
  const doc = new DOMParser().parseFromString(html, "text/html");
  const urls: string[] = [];
  for (const img of Array.from(doc.querySelectorAll("img"))) {
    const src = img.getAttribute("src") ?? "";
    if (CID.test(src) && known.has(src.replace(CID, "").toLowerCase())) {
      continue;
    }
    if (src.startsWith("blob:") || DATA_URL.test(src)) {
      urls.push(src);
    }
    img.remove();
  }
  return { html: doc.body.innerHTML, urls };
}

/** Lädt ein Bild aus `takePastedImages` als Datei; `null`, wenn es nicht lesbar ist. */
export async function pastedImageFile(url: string): Promise<File | null> {
  const data = DATA_URL.exec(url);
  try {
    if (data) {
      const bytes = Uint8Array.from(atob(data[2]), (c) => c.charCodeAt(0));
      return imageFile(bytes, data[1].toLowerCase());
    }
    // `fetch` auf `blob:` verbietet die Content Security Policy der App.
    const img = new Image();
    img.src = url;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    canvas.getContext("2d")?.drawImage(img, 0, 0);
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/png"));
    return blob && imageFile(blob, "image/png");
  } catch {
    return null;
  }
}

function imageFile(content: BlobPart, type: string): File {
  return new File([content], `${texts.compose.pastedImage}.${type.slice("image/".length)}`, { type });
}

/** Breite, in der ein Bild in der Mail steht; `null`, wenn sie sich nicht ermitteln lässt. */
export async function shownWidth(file: File): Promise<number | null> {
  try {
    const bitmap = await createImageBitmap(file);
    const { width } = bitmap;
    bitmap.close();
    return Math.min(width, MAX_SHOWN_WIDTH);
  } catch {
    return null;
  }
}

/** Dateiinhalt als `data:`-Adresse, wie sie `inlineImageMap` erwartet. */
export function dataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

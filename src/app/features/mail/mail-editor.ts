import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  effect,
  inject,
  input,
  model,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { FormValueControl } from "@angular/forms/signals";
import { Editor, createDocument } from "@tiptap/core";
import { closeHistory } from "@tiptap/pm/history";
import { Fragment, Node } from "@tiptap/pm/model";
import { StarterKit } from "@tiptap/starter-kit";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { texts } from "../../texts/texts";
import {
  INLINE_IMAGE_TYPES,
  InlineImageNode,
  PlacedImage,
  isInlineImage,
  pastedImageFile,
  refreshImages,
  takePastedImages,
} from "./inline-image";
import type { InlineImages } from "./mail-html";

/** Formatierungen der Werkzeugleiste. */
type Format = "bold" | "italic" | "underline" | "bulletList" | "orderedList" | "blockquote";

/** Knöpfe der Werkzeugleiste; `format` ist zugleich der Schlüssel ihres Texts. */
const TOOLBAR: readonly { format: Format; icon: IconName }[] = [
  { format: "bold", icon: "bold" },
  { format: "italic", icon: "italic" },
  { format: "underline", icon: "underline" },
  { format: "bulletList", icon: "list-bullet" },
  { format: "orderedList", icon: "list-numbered" },
  { format: "blockquote", icon: "quote" },
];

/** Links im eigenen Text; andere Schemata entfernt der Editor. */
const LINK_SCHEMES = ["http:", "https:", "mailto:"];

/**
 * Editor für den Mailtext (Tiptap). Liefert HTML als Wert; ein leerer Text
 * ist `""`. Eingefügtes HTML reduziert Tiptap auf die erlaubten Elemente,
 * Skripte und Formulare fallen dabei weg. Bilder gibt es nur mit `images`: Der
 * Editor meldet sie mit `imagesAdded`, und wer sie ablegt, setzt sie mit
 * `insertImage` ein.
 */
@Component({
  selector: "app-mail-editor",
  imports: [Icon],
  template: `
    <div class="toolbar" role="toolbar" [attr.aria-label]="t.toolbar(label())">
      @for (button of toolbar; track button.format) {
        <button
          type="button"
          class="quiet"
          [title]="t[button.format]"
          [attr.aria-pressed]="active()[button.format]"
          (click)="toggle(button.format)"
        >
          <dl-icon [name]="button.icon" [size]="16" [label]="t[button.format]" />
        </button>
      }
      @if (images()) {
        <input
          #imageInput
          type="file"
          hidden
          multiple
          [accept]="imageTypes"
          (change)="imagesChosen(imageInput)"
        />
        <button type="button" class="quiet" [title]="t.image" (click)="imageInput.click()">
          <dl-icon name="image" [size]="16" [label]="t.image" />
        </button>
      }
      <span class="divider" aria-hidden="true"></span>
      <button type="button" class="quiet" [title]="t.undoHint" (click)="undo()">
        <dl-icon name="undo" [size]="16" [label]="t.undo" />
      </button>
      <button type="button" class="quiet" [title]="t.redoHint" (click)="redo()">
        <dl-icon name="redo" [size]="16" [label]="t.redo" />
      </button>
    </div>
    <div #surface class="surface"></div>
  `,
  styleUrl: "./mail-editor.css",
})
export class MailEditor implements FormValueControl<string> {
  protected readonly t = texts.compose.editor;

  /**
   * HTML des Texts; `""`, solange er leer ist. Von außen zählt nur der Startwert,
   * danach ändert sich der Text über den Editor, etwa mit `replaceSection`.
   */
  readonly value = model("");
  /** Name des Eingabefelds für Screenreader. */
  readonly label = input(texts.compose.body);
  /** Bilder zu den Verweisen im Text; `null`, wenn der Text keine Bilder haben kann. */
  readonly images = input<InlineImages | null>(null);
  /** Bilder zum Einfügen: gewählt, eingefügt oder auf den Text gezogen. */
  readonly imagesAdded = output<File[]>();

  private readonly surface = viewChild.required<ElementRef<HTMLElement>>("surface");

  protected readonly toolbar = TOOLBAR;
  protected readonly imageTypes = INLINE_IMAGE_TYPES.join();
  protected readonly active = signal<Record<Format, boolean>>(inactive());

  private editor: Editor | null = null;
  /** Bilder im gerade eingefügten HTML; `handlePaste` holt sie ab. */
  private pastedUrls: string[] = [];
  private readonly imageSource = (contentId: string) =>
    this.images()?.get(contentId.toLowerCase());

  constructor() {
    afterNextRender(() => this.createEditor());
    effect(() => {
      this.images();
      refreshImages(this.surface().nativeElement, this.imageSource);
    });
    inject(DestroyRef).onDestroy(() => this.editor?.destroy());
  }

  /** Setzt den Cursor an den Anfang des Texts. */
  focus(): void {
    this.editor?.commands.focus("start", { scrollIntoView: false });
  }

  /** Fügt Text an der Schreibmarke ein, als Text und nicht als HTML. */
  insert(text: string): void {
    this.editor?.chain().focus().insertContent({ type: "text", text }).run();
  }

  /** Setzt ein abgelegtes Bild an der Schreibmarke ein; `images` muss es schon kennen. */
  insertImage(image: PlacedImage): void {
    this.editor?.chain().focus().insertInlineImage(image).run();
  }

  /**
   * Ersetzt den Abschnitt `before` durch `after`, beides HTML, und lässt alles
   * andere samt Schreibmarke stehen. Gesucht wird von unten nach genau diesen
   * Absätzen; fehlen sie oder hat sie jemand geändert, passiert nichts. Ohne
   * `before` kommt `after` ans Ende. Strg+Z nimmt nur diesen Schritt zurück.
   */
  replaceSection(before: string, after: string): void {
    const editor = this.editor;
    if (!editor || before === after) {
      return;
    }
    const { doc, schema, tr } = editor.state;
    const size = doc.content.size;
    const found = before
      ? lastSection(doc, createDocument(before, schema).content)
      : { from: size, to: size };
    if (!found) {
      return;
    }
    // Ganz ohne Absatz geht es nicht; aus `""` wird ein leerer.
    const all = found.from === 0 && found.to === size;
    const content = after || all ? createDocument(after, schema).content : Fragment.empty;
    tr.replaceWith(found.from, found.to, content).setMeta("preventAutolink", true);
    // Davor und danach Getipptes ist für Strg+Z jeweils ein eigener Schritt.
    editor.view.dispatch(closeHistory(tr));
    editor.view.dispatch(closeHistory(editor.state.tr));
  }

  protected imagesChosen(input: HTMLInputElement): void {
    const files = Array.from(input.files ?? []);
    input.value = "";
    this.addImages(files);
  }

  private addImages(files: File[]): void {
    if (files.length > 0) {
      this.imagesAdded.emit(files);
    }
  }

  private async addPastedImages(urls: string[]): Promise<void> {
    const files = await Promise.all(urls.map(pastedImageFile));
    this.addImages(files.filter((file) => file !== null));
  }

  /** Ein Bildschirmfoto kommt als Datei oder, in WebKitGTK, als `blob:`-Bild im HTML. */
  private pasteImages(event: ClipboardEvent, onlyImages: boolean): boolean {
    const urls = this.pastedUrls;
    this.pastedUrls = [];
    const files = Array.from(event.clipboardData?.files ?? []).filter(isInlineImage);
    // Aus Textprogrammen kommt oft Text samt einem Bild davon; dann zählt der Text.
    if (files.length > 0 && !event.clipboardData?.getData("text/plain")) {
      this.addImages(files);
      return true;
    }
    if (urls.length > 0) {
      void this.addPastedImages(urls);
      return onlyImages;
    }
    return false;
  }

  /** Bilder landen dort, wo man sie loslässt; anderes hängt das Formular an. */
  private dropImages(event: DragEvent): boolean {
    const files = Array.from(event.dataTransfer?.files ?? []);
    if (files.length === 0 || !files.every(isInlineImage)) {
      return false;
    }
    const at = this.editor?.view.posAtCoords({ left: event.clientX, top: event.clientY });
    if (at) {
      this.editor?.commands.setTextSelection(at.pos);
    }
    this.addImages(files);
    return true;
  }

  protected toggle(format: Format): void {
    const chain = this.editor?.chain().focus();
    switch (format) {
      case "bold":
        chain?.toggleBold().run();
        break;
      case "italic":
        chain?.toggleItalic().run();
        break;
      case "underline":
        chain?.toggleUnderline().run();
        break;
      case "bulletList":
        chain?.toggleBulletList().run();
        break;
      case "orderedList":
        chain?.toggleOrderedList().run();
        break;
      case "blockquote":
        chain?.toggleBlockquote().run();
        break;
      default:
        format satisfies never;
    }
  }

  protected undo(): void {
    this.editor?.chain().focus().undo().run();
  }

  protected redo(): void {
    this.editor?.chain().focus().redo().run();
  }

  private createEditor(): void {
    const withImages = untracked(this.images) !== null;
    this.editor = new Editor({
      element: this.surface().nativeElement,
      extensions: [
        StarterKit.configure({
          heading: false,
          code: false,
          codeBlock: false,
          link: {
            openOnClick: false,
            autolink: true,
            defaultProtocol: "https",
            isAllowedUri: (url) => isAllowedLink(url),
          },
        }),
        ...(withImages ? [InlineImageNode.configure({ source: this.imageSource })] : []),
      ],
      content: untracked(this.value),
      editorProps: {
        attributes: {
          role: "textbox",
          "aria-multiline": "true",
          "aria-label": untracked(this.label),
          class: "content",
        },
        ...(withImages && {
          transformPastedHTML: (html) => {
            const taken = takePastedImages(html, this.images() ?? new Map());
            this.pastedUrls = taken.urls;
            return taken.html;
          },
          handlePaste: (_view, event, slice) => this.pasteImages(event, slice.size === 0),
          handleDrop: (_view, event, _slice, moved) => !moved && this.dropImages(event),
        }),
      },
      onUpdate: ({ editor }) => this.value.set(editor.isEmpty ? "" : editor.getHTML()),
      onTransaction: ({ editor }) =>
        this.active.set({
          bold: editor.isActive("bold"),
          italic: editor.isActive("italic"),
          underline: editor.isActive("underline"),
          bulletList: editor.isActive("bulletList"),
          orderedList: editor.isActive("orderedList"),
          blockquote: editor.isActive("blockquote"),
        }),
    });
  }
}

/** Wo die Absätze von `section` zuletzt genau so und in dieser Folge in `doc` stehen. */
function lastSection(doc: Node, section: Fragment): { from: number; to: number } | null {
  let to = doc.content.size;
  for (let end = doc.childCount; end >= section.childCount; end--) {
    const from = to - section.size;
    if (section.content.every((node, i) => node.eq(doc.child(end - section.childCount + i)))) {
      return { from, to };
    }
    to -= doc.child(end - 1).nodeSize;
  }
  return null;
}

function inactive(): Record<Format, boolean> {
  return {
    bold: false,
    italic: false,
    underline: false,
    bulletList: false,
    orderedList: false,
    blockquote: false,
  };
}

/** Nur Web- und Mailadressen werden zu Links. */
export function isAllowedLink(url: string): boolean {
  try {
    return LINK_SCHEMES.includes(new URL(url).protocol);
  } catch {
    return false;
  }
}

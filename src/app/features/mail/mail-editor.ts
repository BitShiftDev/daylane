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
import { Editor } from "@tiptap/core";
import { closeHistory } from "@tiptap/pm/history";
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
import {
  PlacedSignature,
  SignatureMark,
  TextSignature,
  describeSignature,
  placeSignature,
  recognizeSignature,
  restoreSignature,
} from "./signature-mark";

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
 * `insertImage` ein. Was in `<app-mail-editor>` steht, kommt rechts in die
 * Werkzeugleiste.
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
      <ng-content />
    </div>
    <div #surface class="surface"></div>
  `,
  styleUrl: "./mail-editor.css",
})
export class MailEditor implements FormValueControl<string> {
  protected readonly t = texts.compose.editor;

  /**
   * HTML des Texts; `""`, solange er leer ist. Von außen zählt nur der Startwert,
   * danach ändert sich der Text über den Editor, etwa mit `setSignature`.
   */
  readonly value = model("");
  /**
   * Signatur im Text; `null`, wenn der Text keine hat, die man wechseln kann.
   * Von außen zählt wie bei `value` nur der Startwert.
   */
  readonly signature = model<TextSignature | null>(null);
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

  /** Kehrt in den Text zurück, dorthin, wo die Schreibmarke zuletzt stand. */
  refocus(): void {
    this.editor?.commands.focus(null, { scrollIntoView: false });
  }

  /** Fügt Text an der Schreibmarke ein, als Text und nicht als HTML. */
  insert(text: string): void {
    this.editor?.chain().focus().insertContent({ type: "text", text }).run();
  }

  /** Setzt ein abgelegtes Bild an der Schreibmarke ein; `images` muss es schon kennen. */
  insertImage(image: PlacedImage): void {
    this.editor?.chain().focus().insertInlineImage(image).run();
  }

  /** Sucht am Ende des Texts nach einer aus `saved`, für einen fortgesetzten Entwurf. */
  recognizeSignature(saved: readonly PlacedSignature[]): void {
    const editor = this.editor;
    const placed = editor && recognizeSignature(editor.state, saved);
    if (placed) {
      const found = { placed, changed: false, open: false, alone: false };
      editor.view.dispatch(restoreSignature(editor.state, found));
      this.readSignature(editor);
    }
  }

  /**
   * Tauscht die unveränderte Signatur an Ort und Stelle, sonst kommt `next` ans
   * Ende; `null` entfernt sie. Alles andere samt Schreibmarke bleibt stehen.
   * Strg+Z nimmt nur diesen Schritt zurück. `open`: Ohne Signatur darf danach ein
   * anderer Absender wieder seine Vorgabe einsetzen.
   */
  setSignature(next: PlacedSignature | null, open = false): void {
    const editor = this.editor;
    const tr = editor && placeSignature(editor.state, next, open);
    if (tr) {
      // Davor und danach Getipptes ist für Strg+Z jeweils ein eigener Schritt.
      editor.view.dispatch(closeHistory(tr));
      editor.view.dispatch(closeHistory(editor.state.tr));
    }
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
    const signature = untracked(this.signature);
    const editor = new Editor({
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
        ...(signature ? [SignatureMark] : []),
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
      onUpdate: ({ editor }) => {
        this.value.set(editor.isEmpty ? "" : editor.getHTML());
        if (signature) {
          this.readSignature(editor);
        }
      },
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
    this.editor = editor;
    if (signature) {
      editor.view.dispatch(restoreSignature(editor.state, signature));
      this.readSignature(editor);
    }
  }

  private readSignature(editor: Editor): void {
    this.signature.set(describeSignature(editor.state.doc));
  }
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

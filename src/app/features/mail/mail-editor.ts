import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  inject,
  input,
  model,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { FormValueControl } from "@angular/forms/signals";
import { Editor } from "@tiptap/core";
import { StarterKit } from "@tiptap/starter-kit";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";

/** Formatierungen der Werkzeugleiste. */
type Format = "bold" | "italic" | "underline" | "bulletList" | "orderedList" | "blockquote";

interface ToolbarButton {
  format: Format;
  icon: IconName;
  label: string;
}

const TOOLBAR: readonly ToolbarButton[] = [
  { format: "bold", icon: "bold", label: "Fett (Strg+B)" },
  { format: "italic", icon: "italic", label: "Kursiv (Strg+I)" },
  { format: "underline", icon: "underline", label: "Unterstrichen (Strg+U)" },
  { format: "bulletList", icon: "list-bullet", label: "Aufzählung" },
  { format: "orderedList", icon: "list-numbered", label: "Nummerierung" },
  { format: "blockquote", icon: "quote", label: "Zitat" },
];

/** Links im eigenen Text; andere Schemata entfernt der Editor. */
const LINK_SCHEMES = ["http:", "https:", "mailto:"];

/**
 * Editor für den Mailtext (Tiptap). Liefert HTML als Wert; ein leerer Text
 * ist `""`. Eingefügtes HTML reduziert Tiptap auf die erlaubten Elemente,
 * Skripte, Bilder und Formulare fallen dabei weg.
 */
@Component({
  selector: "app-mail-editor",
  imports: [Icon],
  template: `
    <div class="toolbar" role="toolbar" [attr.aria-label]="'Formatierung: ' + label()">
      @for (button of toolbar; track button.format) {
        <button
          type="button"
          class="quiet"
          [title]="button.label"
          [attr.aria-pressed]="active()[button.format]"
          (click)="toggle(button.format)"
        >
          <dl-icon [name]="button.icon" [size]="16" [label]="button.label" />
        </button>
      }
      <span class="divider" aria-hidden="true"></span>
      <button type="button" class="quiet" title="Rückgängig (Strg+Z)" (click)="undo()">
        <dl-icon name="undo" [size]="16" label="Rückgängig" />
      </button>
      <button type="button" class="quiet" title="Wiederholen (Strg+Umschalt+Z)" (click)="redo()">
        <dl-icon name="redo" [size]="16" label="Wiederholen" />
      </button>
    </div>
    <div #surface class="surface"></div>
  `,
  styleUrl: "./mail-editor.css",
})
export class MailEditor implements FormValueControl<string> {
  /** HTML des Texts; `""`, solange er leer ist. */
  readonly value = model("");
  /** Name des Eingabefelds für Screenreader. */
  readonly label = input("Text der Mail");

  private readonly surface = viewChild.required<ElementRef<HTMLElement>>("surface");

  protected readonly toolbar = TOOLBAR;
  protected readonly active = signal<Record<Format, boolean>>(inactive());

  private editor: Editor | null = null;

  constructor() {
    afterNextRender(() => this.createEditor());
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
      ],
      content: untracked(this.value),
      editorProps: {
        attributes: {
          role: "textbox",
          "aria-multiline": "true",
          "aria-label": untracked(this.label),
          class: "content",
        },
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

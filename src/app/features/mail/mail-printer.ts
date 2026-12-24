import { Component, inject, input, signal } from "@angular/core";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { MailApi, MessageDetail, MessageSummary, SavedFile } from "./mail-api";
import { InlineImages, hasInlineImages, inlineImageMap } from "./mail-html";
import { printDocument, printName } from "./mail-print";

/** Auf Papier über den Druckdialog oder als PDF in den Download-Ordner. */
export type PrintMode = "paper" | "pdf";

type PrintState =
  | { step: "working"; mode: PrintMode }
  | { step: "saved"; file: SavedFile }
  | { step: "failed"; error: CommandError };

/** Druckt eine Mail und sagt, wo das PDF liegt oder warum es nicht ging. */
@Component({
  selector: "app-mail-printer",
  imports: [Icon],
  template: `
    @switch (state()?.step) {
      @case ("working") {
        <p class="muted" role="status">{{ working() }}</p>
      }
      @case ("saved") {
        @if (file(); as file) {
          <p role="status">
            <span class="name">{{ t.saved(file.name) }}</span>
            @if (file.canOpen) {
              <button type="button" class="quiet" (click)="open(file, false)">{{ files.open }}</button>
            }
            <button type="button" class="quiet" (click)="open(file, true)">
              <dl-icon name="folder" [size]="14" />
              {{ files.showInFolder }}
            </button>
            <button type="button" class="quiet" (click)="state.set(null)">
              <dl-icon name="close" [size]="14" [label]="dismiss" />
            </button>
          </p>
        }
      }
    }
    @if (error(); as error) {
      <p class="error" role="alert">{{ describeError(error) }}</p>
    }
  `,
  styles: `
    :host {
      display: block;
      font-size: 0.9em;
    }
    p {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.25rem 0.4rem;
      margin: 0;
      padding: 0.4rem 0.9rem;
    }
    .name {
      overflow-wrap: anywhere;
    }
    .muted {
      color: var(--muted);
    }
    .error {
      color: var(--error-fg);
    }
    button {
      display: inline-flex;
      align-items: center;
      gap: 0.3rem;
      padding: 0.15rem 0.4rem;
      white-space: nowrap;
    }
  `,
})
export class MailPrinter {
  protected readonly t = texts.mail.print;
  protected readonly files = texts.mail.attachments;
  protected readonly dismiss = texts.common.dismiss;

  readonly message = input.required<MessageSummary>();
  /** Empfänger und Text, falls die Mail offen ist; sonst lädt sie das Drucken. */
  readonly detail = input<MessageDetail | null>(null);
  readonly images = input<InlineImages>(new Map());
  readonly allowRemote = input(false);

  private readonly api = inject(MailApi);

  protected readonly state = signal<PrintState | null>(null);
  protected readonly describeError = describeError;

  async print(mode: PrintMode): Promise<void> {
    if (this.state()?.step === "working") {
      return;
    }
    this.state.set({ step: "working", mode });
    try {
      const message = this.message();
      const html = await this.document(message);
      if (mode === "pdf") {
        const file = await this.api.saveMailPdf(html, printName(message));
        this.state.set({ step: "saved", file });
      } else {
        await this.api.printMail(html);
        this.state.set(null);
      }
    } catch (error) {
      this.state.set({ step: "failed", error: toCommandError(error) });
    }
  }

  protected working(): string {
    const state = this.state();
    return state?.step === "working" && state.mode === "pdf"
      ? this.t.creatingPdf
      : this.t.preparing;
  }

  protected file(): SavedFile | null {
    const state = this.state();
    return state?.step === "saved" ? state.file : null;
  }

  protected error(): CommandError | null {
    const state = this.state();
    return state?.step === "failed" ? state.error : null;
  }

  protected async open(file: SavedFile, reveal: boolean): Promise<void> {
    try {
      await this.api.openSavedFile(file.path, reveal);
    } catch (error) {
      this.state.set({ step: "failed", error: toCommandError(error) });
    }
  }

  private async document(message: MessageSummary): Promise<string> {
    const { accountId } = message;
    const allowRemote = this.allowRemote();
    let images = this.images();
    const [detail, attachments] = await Promise.all([
      this.detail() ?? this.api.messageDetail(accountId, message.id),
      message.hasAttachments ? this.attachmentNames(accountId, message.id) : [],
    ]);
    if (images.size === 0 && hasInlineImages(detail.body)) {
      images = await this.inlineImages(accountId, message.id);
    }
    return printDocument({ message, detail, images, allowRemote, attachments });
  }

  /** Offline fehlen Bilder und Namen der Anhänge; der Text lässt sich trotzdem drucken. */
  private async inlineImages(accountId: string, messageId: string): Promise<InlineImages> {
    try {
      return inlineImageMap(await this.api.messageInlineImages(accountId, messageId));
    } catch {
      return new Map();
    }
  }

  private async attachmentNames(accountId: string, messageId: string): Promise<string[] | null> {
    try {
      return (await this.api.messageAttachments(accountId, messageId)).map((a) => a.name);
    } catch {
      return null;
    }
  }
}

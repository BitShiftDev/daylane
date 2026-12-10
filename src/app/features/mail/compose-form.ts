import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  signal,
  viewChild,
} from "@angular/core";
import { FormField, FormRoot, form, required, submit, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { ComposeDraft } from "./compose-draft";
import { MailEditor } from "./mail-editor";
import { OutboxStore } from "./outbox-store";
import { parseRecipients } from "./recipients";

interface ComposeModel {
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  body: string;
}

/** Fehler für eine Empfängerzeile mit unverständlichen Adressen. */
function recipientError(line: string) {
  const { invalid } = parseRecipients(line);
  return invalid.length === 0
    ? undefined
    : {
        kind: "recipients",
        message: `Keine gültige Mailadresse: ${invalid.join(", ")}`,
      };
}

/**
 * Formular für eine neue Mail, Antwort oder Weiterleitung. Senden legt die
 * Mail in die Outbox; von dort geht sie im Hintergrund an den Anbieter.
 */
@Component({
  selector: "app-compose-form",
  imports: [FormField, FormRoot, MailEditor, Icon],
  templateUrl: "./compose-form.html",
  styleUrl: "./compose-form.css",
})
export class ComposeForm {
  private readonly outbox = inject(OutboxStore);

  readonly draft = input.required<ComposeDraft>();
  /** Gesendet (in der Outbox) oder verworfen. */
  readonly closed = output<void>();

  private readonly toField = viewChild<ElementRef<HTMLInputElement>>("toField");
  private readonly editor = viewChild(MailEditor);

  protected readonly model = linkedSignal<ComposeModel>(() => {
    const d = this.draft();
    return { to: d.to, cc: d.cc, bcc: d.bcc, subject: d.subject, body: "" };
  });

  protected readonly f = form(
    this.model,
    (p) => {
      required(p.to, {
        message: "Bitte mindestens einen Empfänger angeben.",
        when: ({ valueOf }) => !valueOf(p.cc).trim() && !valueOf(p.bcc).trim(),
      });
      validate(p.to, ({ value }) => recipientError(value()));
      validate(p.cc, ({ value }) => recipientError(value()));
      validate(p.bcc, ({ value }) => recipientError(value()));
    },
    { submission: { action: async () => this.send() } },
  );

  /** Bcc-Zeile sichtbar; von selbst, sobald sie etwas enthält. */
  protected readonly showBcc = linkedSignal(() => this.draft().bcc.length > 0);

  protected readonly heading = computed(() => {
    const kind = this.draft().kind;
    switch (kind) {
      case "new":
        return "Neue Mail";
      case "reply":
        return "Antworten";
      case "replyAll":
        return "Allen antworten";
      case "forward":
        return "Weiterleiten";
      default:
        return kind satisfies never;
    }
  });

  /** Hinweis, was der Anbieter unter den eigenen Text setzt. */
  protected readonly quoteNote = computed(() => {
    const source = this.draft().source;
    if (!source) {
      return null;
    }
    const from = source.fromName || source.fromAddress || "dem Absender";
    return this.draft().kind === "forward"
      ? `Die Mail von ${from} wird samt Anhängen unter deinem Text angehängt.`
      : `Die Mail von ${from} wird unter deinem Text zitiert.`;
  });

  protected readonly sendError = signal<CommandError | null>(null);
  protected readonly describeError = describeError;

  constructor() {
    afterNextRender(() => this.focusFirstField());
  }

  /** Strg+Enter sendet, wie in den meisten Mailprogrammen. */
  protected sendNow(event: Event): void {
    event.preventDefault();
    void submit(this.f);
  }

  protected discard(): void {
    this.closed.emit();
  }

  private async send(): Promise<undefined> {
    this.sendError.set(null);
    const value = this.model();
    const draft = this.draft();
    try {
      await this.outbox.queue({
        kind: draft.kind,
        sourceMessageId: draft.source?.id ?? null,
        subject: value.subject,
        to: parseRecipients(value.to).recipients,
        cc: parseRecipients(value.cc).recipients,
        bcc: parseRecipients(value.bcc).recipients,
        bodyHtml: value.body,
      });
      this.closed.emit();
    } catch (error) {
      this.sendError.set(toCommandError(error));
    }
    return undefined;
  }

  /** Antworten beginnen im Text, neue Mails und Weiterleitungen bei „An“. */
  private focusFirstField(): void {
    if (this.draft().to) {
      this.editor()?.focus();
    } else {
      this.toField()?.nativeElement.focus();
    }
  }
}

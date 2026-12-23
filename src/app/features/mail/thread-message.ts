import { NgTemplateOutlet } from "@angular/common";
import { Component, computed, inject, input, output, resource, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { RuleNote } from "../rules/rule-note";
import { ComposeKind, MailApi, MessageDetail, MessageSummary, Recipient } from "./mail-api";
import { MailBody } from "./mail-body";
import { hasInlineImages, inlineImageMap } from "./mail-html";
import { MailCategories } from "./mail-categories";
import { MailPrinter, PrintMode } from "./mail-printer";
import { MessageAttachments } from "./message-attachments";
import { resourceError } from "./mail-store";
import { receivedFull, receivedLabel } from "./received-label";

/**
 * Eine Mail im Verlauf einer Konversation. Zugeklappt zeigt sie Absender,
 * Datum und Vorschau; aufgeklappt Empfänger und Text, der erst dann geladen wird.
 */
@Component({
  selector: "app-thread-message",
  imports: [MailBody, MailCategories, MailPrinter, MessageAttachments, Icon, NgTemplateOutlet, RuleNote],
  templateUrl: "./thread-message.html",
  styleUrl: "./thread-message.css",
  host: {
    "[class.expanded]": "expanded()",
    "[class.unread]": "!message().isRead",
  },
})
export class ThreadMessage {
  readonly message = input.required<MessageSummary>();
  readonly expanded = input(true);
  /** Allein im Verlauf lässt sich eine Mail nicht zuklappen. */
  readonly collapsible = input(false);
  /** Name des Ordners, wenn die Mail woanders liegt als der angezeigte Ordner. */
  readonly folderName = input<string | null>(null);
  /** Namen als Knöpfe, die `personOpened` melden; sonst einfacher Text. */
  readonly linksPeople = input(false);
  /** Antworten, Weiterleiten und Drucken in der Mail; ohne, wenn sie schon in einer Leiste darüber stehen. */
  readonly replies = input(true);
  /** Bezugszeitpunkt für „heute“; im Test fest vorgegeben. */
  readonly now = input<Date>(new Date());

  readonly toggled = output<void>();
  readonly linkOpened = output<string>();
  readonly personOpened = output<PersonLink>();
  readonly linkHovered = output<string | null>();
  /** Antworten oder Weiterleiten; mit den geladenen Empfängern für „Allen antworten“. */
  readonly composed = output<ComposeRequest>();

  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);
  private readonly printer = viewChild.required(MailPrinter);
  private readonly body = viewChild(MailBody);

  protected readonly remoteAllowed = computed(() => this.body()?.remoteAllowed() ?? false);

  /** Empfänger und Text, nur solange die Mail aufgeklappt ist. */
  protected readonly detail = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      return accountId && this.expanded() ? { accountId, messageId: this.message().id } : undefined;
    },
    loader: ({ params }) => this.api.messageDetail(params.accountId, params.messageId),
  });

  /** Bilder im Text, etwa Logos; bis sie da sind (oder offline) steht der Text ohne sie. */
  private readonly inlineImages = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      return accountId && this.detail.hasValue() && hasInlineImages(this.detail.value().body)
        ? { accountId, messageId: this.message().id }
        : undefined;
    },
    loader: ({ params }) => this.api.messageInlineImages(params.accountId, params.messageId),
  });
  protected readonly images = computed(() =>
    inlineImageMap(this.inlineImages.hasValue() ? this.inlineImages.value() : []),
  );

  protected readonly view = computed(() => {
    const m = this.message();
    return {
      fromName: m.fromName || m.fromAddress || "Unbekannter Absender",
      fromAddress: m.fromName ? m.fromAddress : null,
      sender: personLinks([{ name: m.fromName, address: m.fromAddress }])[0] ?? null,
      receivedAt: m.receivedAt,
      receivedFull: receivedFull(m.receivedAt),
      receivedShort: receivedLabel(m.receivedAt, this.now()),
      preview: m.preview ?? "",
    };
  });

  protected readonly recipients = computed(() => {
    if (!this.detail.hasValue()) {
      return null;
    }
    const detail = this.detail.value();
    return [
      { label: "An", text: recipientList(detail.toRecipients), people: personLinks(detail.toRecipients) },
      { label: "Cc", text: recipientList(detail.ccRecipients), people: personLinks(detail.ccRecipients) },
    ].filter((line) => line.text);
  });

  /** Warum der Text nicht angezeigt werden kann. */
  protected readonly bodyProblem = computed(() => {
    const error = resourceError(this.detail.error());
    if (!error) {
      return null;
    }
    switch (error.kind) {
      case "network":
        return "Der Text dieser Mail ist offline noch nicht verfügbar.";
      case "notFound":
        return "Diese Mail gibt es nicht mehr.";
      default:
        return describeError(error);
    }
  });

  /** Druckt die Mail oder sichert sie als PDF, auch zugeklappt. */
  print(mode: PrintMode): void {
    void this.printer().print(mode);
  }

  protected retry(): void {
    this.detail.reload();
  }

  protected compose(kind: Exclude<ComposeKind, "new">): void {
    this.composed.emit({
      kind,
      message: this.message(),
      detail: this.detail.hasValue() ? this.detail.value() : null,
    });
  }
}

/** Jemand aus einer Mail, dessen Seite sich öffnen lässt. */
export interface PersonLink {
  name: string | null;
  address: string;
}

/** Wunsch, auf eine Mail zu antworten oder sie weiterzuleiten. */
export interface ComposeRequest {
  kind: Exclude<ComposeKind, "new">;
  message: MessageSummary;
  detail: MessageDetail | null;
}

function personLinks(recipients: Recipient[]): PersonLink[] {
  return recipients.flatMap(({ name, address }) => (address ? [{ name, address }] : []));
}

function recipientList(recipients: Recipient[]): string {
  return recipients
    .map((r) => r.name || r.address)
    .filter((label): label is string => !!label)
    .join(", ");
}

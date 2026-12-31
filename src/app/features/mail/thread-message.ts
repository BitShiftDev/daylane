import { NgTemplateOutlet } from "@angular/common";
import { Component, computed, inject, input, output, resource, viewChild } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import type { OwnedId } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { RuleNote } from "../rules/rule-note";
import { ComposeStore } from "./compose-store";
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
  protected readonly t = texts.mail;
  protected readonly retryLabel = texts.common.retry;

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
  private readonly composing = inject(ComposeStore);
  private readonly printer = viewChild.required(MailPrinter);
  private readonly body = viewChild(MailBody);

  protected readonly remoteAllowed = computed(() => this.body()?.remoteAllowed() ?? false);

  /** Bleibt gleich, wenn sich an der Mail nur etwas ändert, etwa „gelesen“. */
  private readonly reference = computed<OwnedId>(
    () => ({ accountId: this.message().accountId, id: this.message().id }),
    { equal: (a, b) => a.accountId === b.accountId && a.id === b.id },
  );

  /** Ohne Text stehen stattdessen ein Hinweis und die Vorschau da. */
  protected readonly hasText = computed(() => this.session.hasText(this.message().accountId));
  protected readonly canAnswer = computed(() => this.composing.canAnswer(this.message()));

  /** Empfänger und Text, nur solange die Mail aufgeklappt ist. */
  protected readonly detail = resource({
    params: () => (this.expanded() && this.hasText() ? this.reference() : undefined),
    loader: ({ params }) => this.api.messageDetail(params.accountId, params.id),
  });

  /** Bilder im Text, etwa Logos; bis sie da sind (oder offline) steht der Text ohne sie. */
  private readonly inlineImages = resource({
    params: () =>
      this.detail.hasValue() && hasInlineImages(this.detail.value().body)
        ? this.reference()
        : undefined,
    loader: ({ params }) => this.api.messageInlineImages(params.accountId, params.id),
  });
  protected readonly images = computed(() =>
    inlineImageMap(this.inlineImages.hasValue() ? this.inlineImages.value() : []),
  );

  protected readonly view = computed(() => {
    const m = this.message();
    return {
      fromName: m.fromName || m.fromAddress || this.t.unknownSender,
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
      { label: this.t.reading.to, text: recipientList(detail.toRecipients), people: personLinks(detail.toRecipients) },
      { label: this.t.reading.cc, text: recipientList(detail.ccRecipients), people: personLinks(detail.ccRecipients) },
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
        return this.t.reading.offline;
      case "notFound":
        return this.t.noLongerThere;
      default:
        return describeError(error);
    }
  });

  /** Druckt die Mail oder sichert sie als PDF, auch zugeklappt; `false`, wenn ihr Text fehlt. */
  print(mode: PrintMode): boolean {
    if (!this.hasText()) {
      return false;
    }
    void this.printer().print(mode);
    return true;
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

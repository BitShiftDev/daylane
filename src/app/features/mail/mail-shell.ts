import { Component, OnInit, computed, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { FolderList } from "./folder-list";
import { Recipient } from "./mail-api";
import { MailBody } from "./mail-body";
import { MailStore } from "./mail-store";
import { MessageList } from "./message-list";
import { receivedFull } from "./received-label";

/** Mailansicht: Ordnerleiste, Mailliste und Lesebereich. */
@Component({
  selector: "app-mail-shell",
  imports: [FolderList, MessageList, MailBody, Icon],
  templateUrl: "./mail-shell.html",
  styleUrl: "./mail-shell.css",
})
export class MailShell implements OnInit {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);

  protected readonly describeError = describeError;

  protected readonly reading = computed(() => {
    const message = this.store.selectedMessage();
    return message && {
      subject: message.subject || "(kein Betreff)",
      fromName: message.fromName || message.fromAddress || "Unbekannter Absender",
      fromAddress: message.fromName ? message.fromAddress : null,
      receivedAt: message.receivedAt,
      received: receivedFull(message.receivedAt),
      preview: message.preview ?? "",
    };
  });

  protected readonly recipients = computed(() => {
    if (!this.store.detail.hasValue()) {
      return null;
    }
    const detail = this.store.detail.value();
    return {
      to: recipientList(detail.toRecipients),
      cc: recipientList(detail.ccRecipients),
    };
  });

  /** Warum der Text nicht angezeigt werden kann. */
  protected readonly bodyProblem = computed(() => {
    const error = this.store.detailError();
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

  ngOnInit(): void {
    this.syncOnStart();
  }

  private syncOnStart(): void {
    void this.store.syncAll();
  }
}

function recipientList(recipients: Recipient[]): string {
  return recipients
    .map((r) => r.name || r.address)
    .filter((label): label is string => !!label)
    .join(", ");
}

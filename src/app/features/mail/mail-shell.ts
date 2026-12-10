import { Component, OnInit, computed, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { FolderList } from "./folder-list";
import { MailStore } from "./mail-store";
import { MessageList } from "./message-list";
import { receivedFull } from "./received-label";

/** Mailansicht: Ordnerleiste, Mailliste und Lesebereich. */
@Component({
  selector: "app-mail-shell",
  imports: [FolderList, MessageList, Icon],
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

  ngOnInit(): void {
    this.syncOnStart();
  }

  private syncOnStart(): void {
    void this.store.syncAll();
  }
}

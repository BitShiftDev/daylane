import { Component, OnInit, computed, inject } from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { ConversationView } from "./conversation-view";
import { FolderList } from "./folder-list";
import { MailStore } from "./mail-store";
import { MessageList } from "./message-list";

/** Mailansicht: Ordnerleiste, Mailliste und Lesebereich mit dem Verlauf. */
@Component({
  selector: "app-mail-shell",
  imports: [FolderList, MessageList, ConversationView, Icon],
  templateUrl: "./mail-shell.html",
  styleUrl: "./mail-shell.css",
})
export class MailShell implements OnInit {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);

  protected readonly describeError = describeError;

  /** Warum der Verlauf der gewählten Zeile nicht angezeigt werden kann. */
  protected readonly threadProblem = computed(() => {
    const error = this.store.threadError();
    if (!error) {
      return null;
    }
    return error.kind === "notFound" ? "Diese Mail gibt es nicht mehr." : describeError(error);
  });

  ngOnInit(): void {
    this.syncOnStart();
  }

  private syncOnStart(): void {
    void this.store.syncAll();
  }
}

import { Component, OnInit, computed, inject } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "../account/session-store";
import { ComposeForm } from "./compose-form";
import { ComposeStore } from "./compose-store";
import { ConversationView } from "./conversation-view";
import { FolderList } from "./folder-list";
import { MailActionsStore } from "./mail-actions-store";
import { MailChangesPanel } from "./mail-changes-panel";
import { MailStore } from "./mail-store";
import { MailToolbar } from "./mail-toolbar";
import { MessageList } from "./message-list";
import { OutboxPanel } from "./outbox-panel";
import { OutboxStore } from "./outbox-store";
import { ComposeRequest } from "./thread-message";

/** Mailansicht: Ordnerleiste, Mailliste und Lesebereich mit dem Verlauf. */
@Component({
  selector: "app-mail-shell",
  imports: [
    FolderList,
    MessageList,
    ConversationView,
    ComposeForm,
    OutboxPanel,
    MailChangesPanel,
    MailToolbar,
    Icon,
  ],
  templateUrl: "./mail-shell.html",
  styleUrl: "./mail-shell.css",
})
export class MailShell implements OnInit {
  protected readonly store = inject(MailStore);
  protected readonly session = inject(SessionStore);
  protected readonly compose = inject(ComposeStore);
  protected readonly outbox = inject(OutboxStore);
  protected readonly actions = inject(MailActionsStore);

  protected readonly describeError = describeError;

  /** Warum der Verlauf der gewählten Zeile nicht angezeigt werden kann. */
  protected readonly threadProblem = computed(() => {
    const error = this.store.threadError();
    if (!error) {
      return null;
    }
    return error.kind === "notFound" ? "Diese Mail gibt es nicht mehr." : describeError(error);
  });

  /** Ordnernamen je ID, damit Suchtreffer zeigen, wo sie liegen. */
  protected readonly folderNames = computed(
    () =>
      new Map(
        (this.store.folders.hasValue() ? this.store.folders.value() : []).map((f) => [
          f.id,
          f.name,
        ]),
      ),
  );

  protected draftProblem(error: CommandError): string {
    switch (error.kind) {
      case "network":
        return "Der Entwurf liegt nur beim Anbieter und lässt sich offline nicht öffnen.";
      case "notFound":
        return "Diesen Entwurf gibt es nicht mehr.";
      default:
        return describeError(error);
    }
  }

  protected composeFor(request: ComposeRequest): void {
    this.compose.openFor(request.kind, request.message, request.detail);
  }

  ngOnInit(): void {
    this.syncOnStart();
  }

  /** Beim Start abrufen; kehrt man aus dem Kalender zurück, genügt der Abruf im Hintergrund. */
  private syncOnStart(): void {
    if (!this.store.lastSync()) {
      void this.store.syncAll();
    }
  }
}

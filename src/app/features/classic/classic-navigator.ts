import { DOCUMENT, Service, afterRenderEffect, inject, signal, untracked } from "@angular/core";

import { focusLost } from "../../shared/focus-rescue";
import { SessionStore } from "../account/session-store";
import { ContactsStore } from "../contacts/contacts-store";
import type { FinderTargets } from "../finder/finder-targets";
import { ComposeStore } from "../mail/compose-store";
import type { MessageSummary } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import type { RecipientSuggestion } from "../mail/suggestions-api";
import { SettingsStore } from "../settings/settings-store";
import { NotificationRouter } from "../workspace/notification-router";
import { WorkspaceStore } from "../workspace/workspace-store";
import type { PaneSwitch } from "./pane-frame";

/** Was ein Bereich nach dem Suchfeld zeigen soll, wenn nur eine Spalte Platz hat. */
export type Arrival = "list" | "detail";

/** Wege zwischen den Bereichen der klassischen Oberfläche: zu Ordnern, Mails und Kontakten. */
@Service()
export class ClassicNavigator implements FinderTargets {
  private readonly workspace = inject(WorkspaceStore);
  private readonly router = inject(NotificationRouter);
  private readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly contacts = inject(ContactsStore);
  private readonly settings = inject(SettingsStore);

  private readonly arrivalState = signal<Arrival | null>(null);
  /** Gesetzt, bis der geöffnete Bereich es mit `onArrival` abholt. */
  readonly arrival = this.arrivalState.asReadonly();

  readonly home = {
    title: "Zur Mail",
    also: "Posteingang Ordner",
    run: () => {
      this.arrive("list");
      this.workspace.select("mail");
    },
  };

  readonly everyone = {
    title: "Alle Kontakte",
    also: "Personen Verzeichnis Adressbuch",
    run: () => {
      this.arrive("list");
      this.showContacts();
    },
  };

  readonly otherLayout = {
    title: "Zur Zeitspur wechseln",
    also: "neue Oberfläche Layout Ansicht umschalten",
    run: () => this.settings.update("general", { layout: "lane" }),
  };

  arrive(at: Arrival): void {
    this.arrivalState.set(at);
  }

  arrived(): void {
    this.arrivalState.set(null);
  }

  /** Ordner zeigt nur ihr eigenes Konto, auch wenn gerade alle zu sehen sind. */
  openFolder(folderId: string, accountId: string): void {
    this.arrive("list");
    this.session.showOnly(accountId);
    void this.mail.selectFolder(folderId);
    this.workspace.select("mail");
  }

  openHits(text: string): void {
    this.arrive("list");
    this.mail.searchNow(text);
    this.workspace.select("mail");
  }

  /** Öffnet eine Mail in ihrem Ordner, einen Entwurf im Formular. */
  openMail(message: MessageSummary, query: string): void {
    this.arrive("detail");
    if (this.mail.roleOf(message) === "drafts") {
      this.mail.openFolder(message.folderId, message.accountId);
      this.workspace.select("mail");
      void this.compose.adoptDraft(message.id);
      return;
    }
    this.router.openMessage(message, query);
  }

  /** Öffnet den Kontakt. Wer keiner ist, hat hier keine Seite; dann zeigt die Mail, was es von und an ihn gibt. */
  openPerson({ address, source }: RecipientSuggestion): void {
    if (source !== "contact") {
      this.openHits(address);
      return;
    }
    // Erst mit dem gefundenen Kontakt ist man angekommen.
    this.arrived();
    this.showContacts();
    // Ein offenes Formular bleibt offen, damit nichts Eingegebenes verloren geht.
    if (this.contacts.editor()) {
      this.arrive("detail");
      return;
    }
    void this.contacts.findByAddress(address).then((id) => {
      if (id && !this.contacts.editor()) {
        this.contacts.select(id);
      }
      this.arrive("detail");
    });
  }

  personDetail({ address, name, source }: RecipientSuggestion): string | undefined {
    if (source !== "contact") {
      return name ? `Mails mit ${address}` : "Mails anzeigen";
    }
    return name ? address : undefined;
  }

  private showContacts(): void {
    this.contacts.clearSearch();
    this.contacts.selectFolder(null);
    this.workspace.select("contacts");
  }
}

/**
 * Holt ab, was das Suchfeld geöffnet hat: Im engen Fenster kommt die richtige
 * Spalte nach vorn, und ist der Fokus mit dem Suchfeld verschwunden, setzt ihn
 * `focus`. `ready` lässt darauf warten, etwa bis die Liste geladen ist.
 * Im Konstruktor eines Bereichs aufrufen.
 */
export function onArrival(options: {
  view?: PaneSwitch;
  ready?: (at: Arrival) => boolean;
  focus: (at: Arrival) => void;
}): void {
  const navigator = inject(ClassicNavigator);
  const document = inject(DOCUMENT);
  afterRenderEffect(() => {
    const at = navigator.arrival();
    if (!at || options.ready?.(at) === false) {
      return;
    }
    untracked(() => {
      navigator.arrived();
      if (at === "list") {
        options.view?.showList();
      } else {
        options.view?.showDetail();
      }
      if (focusLost(document)) {
        options.focus(at);
      }
    });
  });
}

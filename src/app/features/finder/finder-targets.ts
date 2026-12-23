import type { MessageSummary } from "../mail/mail-api";
import type { RecipientSuggestion } from "../mail/suggestions-api";

/** Ein Befehl, der je Oberfläche anders heißt oder woandershin führt. */
export interface FinderTarget {
  title: string;
  /** Weitere Wörter, unter denen er zu finden ist. */
  also: string;
  run: () => void;
}

/** Wohin die Treffer des Suchfelds in einer Oberfläche führen. */
export interface FinderTargets {
  /** Erste Seite der Mail. */
  readonly home: FinderTarget;
  /** Alle Kontakte bzw. Personen. */
  readonly everyone: FinderTarget;
  readonly otherLayout: FinderTarget;

  openFolder(folderId: string, accountId: string): void;
  /** Zeigt alle Mails, die zu `text` passen. */
  openHits(text: string): void;
  /** Öffnet eine Mail; `query` wie bei `NotificationRouter.openMessage`. */
  openMail(message: MessageSummary, query: string): void;
  openPerson(person: RecipientSuggestion): void;
  /** Zweite Angabe neben dem Namen einer Person. */
  personDetail(person: RecipientSuggestion): string | undefined;
}

import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { FolderRole } from "../mail/mail-api";

/** Bereich, zu dem eine eigene Änderung gehört; Spiegel von `ChangeArea` im Rust-Kern. */
export type ChangeArea = "mail" | "calendar" | "contacts";

/**
 * Was eine Änderung tut. `delete` heißt bei Mails endgültig löschen; der Weg in
 * den Papierkorb ist ein `move`.
 */
export type ChangeAction =
  | "create"
  | "update"
  | "delete"
  | "respond"
  | "markRead"
  | "markUnread"
  | "flag"
  | "unflag"
  | "categorize"
  | "move"
  | "label";

/** Eine eigene Änderung an Mail, Termin oder Kontakt, die noch nicht beim Anbieter ist. */
export interface PendingChange {
  id: string;
  area: ChangeArea;
  action: ChangeAction;
  /** Betreff, Titel oder Name; leer, wenn es keinen gibt. */
  subject: string;
  /** Zielordner beim Verschieben. */
  folderName: string | null;
  folderRole: FolderRole | null;
  /** Namen der Labels, die eine Mail bekommt, und derer, die sie verliert. */
  addedLabels: string[];
  removedLabels: string[];
  /** `failed`: vom Anbieter abgelehnt; wartet auf „Erneut versuchen“ oder „Verwerfen“. */
  status: "queued" | "failed";
  attempts: number;
  lastError: string | null;
  createdAt: string;
  nextAttemptAt: string;
}

/** Zugriff auf die Kommandos für eigene Änderungen aller Bereiche. */
@Service()
export class PendingChangesApi {
  /** Was in `area` noch nicht beim Anbieter ist, älteste zuerst. */
  list(accountId: string, area: ChangeArea): Promise<PendingChange[]> {
    return invoke("pending_changes", { accountId, area });
  }

  retry(accountId: string, id: string): Promise<void> {
    return invoke("retry_pending_change", { accountId, id });
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  discard(accountId: string, id: string): Promise<void> {
    return invoke("discard_pending_change", { accountId, id });
  }
}

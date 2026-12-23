import { Service } from "@angular/core";

import type { CommandError } from "../../shared/command-error";
import { AccountErrors } from "./per-account";

/**
 * Warum sich ein Konto oder geteiltes Postfach nicht abgleichen lässt, bis
 * jemand etwas tut: neu anmelden, zustimmen oder den Zugriff vergeben. Steht
 * auch bei den Konten, die gerade nicht zu sehen sind.
 */
@Service()
export class SyncProblems {
  private readonly errors = new AccountErrors();

  of(accountId: string): CommandError | null {
    return this.errors.of(accountId);
  }

  noteSyncFailed(accountId: string, error: CommandError): void {
    this.errors.noteSyncFailed(accountId, error);
  }

  noteSynced(accountId: string): void {
    this.errors.noteSynced(accountId);
  }
}

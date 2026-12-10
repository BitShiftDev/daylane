import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Spiegel der Rust-Typen in `src-tauri/src/commands` und `model.rs`. */
export interface Account {
  id: string;
  email: string;
  displayName: string | null;
}

export interface AuthStatus {
  account: Account | null;
  configured: boolean;
  problem: string | null;
  configPath: string;
}

export interface SyncSummary {
  foldersChanged: number;
  messagesChanged: number;
}

export interface MessageSummary {
  id: string;
  subject: string | null;
  fromName: string | null;
  fromAddress: string | null;
  receivedAt: string | null;
  isRead: boolean;
  preview: string | null;
}

export type ErrorKind =
  | "notConfigured"
  | "signedOut"
  | "reauthRequired"
  | "cancelled"
  | "denied"
  | "network"
  | "other";

export interface CommandError {
  kind: ErrorKind;
  message: string;
}

/** Wandelt jede Ablehnung von `invoke` in einen `CommandError`. */
export function toCommandError(error: unknown): CommandError {
  if (
    typeof error === "object" &&
    error !== null &&
    "kind" in error &&
    "message" in error
  ) {
    return error as CommandError;
  }
  return { kind: "other", message: String(error) };
}

/** Tauri-Kommandos rund um Anmeldung und Posteingang. */
@Service()
export class AccountApi {
  authStatus(): Promise<AuthStatus> {
    return invoke("auth_status");
  }

  signIn(): Promise<Account> {
    return invoke("sign_in");
  }

  cancelSignIn(): Promise<void> {
    return invoke("cancel_sign_in");
  }

  signOut(): Promise<void> {
    return invoke("sign_out");
  }

  syncInbox(): Promise<SyncSummary> {
    return invoke("sync_inbox");
  }

  inboxMessages(limit: number): Promise<MessageSummary[]> {
    return invoke("inbox_messages", { limit });
  }
}

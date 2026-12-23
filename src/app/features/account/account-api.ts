import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Spiegel der Rust-Typen in `src-tauri/src/commands` und `model.rs`. */
export interface Account {
  id: string;
  email: string;
  displayName: string | null;
}

export interface AuthStatus {
  /** Angemeldete Konten in der Reihenfolge ihrer Anmeldung. */
  accounts: Account[];
  configured: boolean;
  problem: string | null;
  configPath: string;
  /** Hier liegt die bisherige Datenbank, falls sie sich beim Start nicht öffnen ließ; sonst `null`. */
  setAside: string | null;
}

/** Tauri-Kommandos rund um die Anmeldung. */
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

  signOut(accountId: string): Promise<void> {
    return invoke("sign_out", { accountId });
  }
}

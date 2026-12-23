import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Spiegel der Rust-Typen in `src-tauri/src/commands` und `model.rs`. */
export interface Account {
  id: string;
  email: string;
  displayName: string | null;
}

/** Eigene App-Registrierung; ohne Mandanten gilt der aus `config.json`. */
export interface OwnRegistration {
  clientId: string;
  tenant: string | null;
}

export interface SignedInAccount extends Account {
  /** Die eigene App-Registrierung des Kontos; `null`, wenn die von Daylane gilt. */
  ownRegistration: OwnRegistration | null;
}

/** Was eine Anmeldung bewirken soll; ohne Angaben kommt ein Konto dazu. */
export interface SignInRequest {
  /** Nur dieses Konto erneut anmelden; mit einem anderen scheitert es. */
  accountId?: string;
  registration?: OwnRegistration;
}

export interface AuthStatus {
  /** Angemeldete Konten in der Reihenfolge ihrer Anmeldung. */
  accounts: SignedInAccount[];
  configured: boolean;
  problem: string | null;
  configPath: string;
  /** Hier liegt die bisherige Datenbank, falls sie sich beim Start nicht öffnen ließ; sonst `null`. */
  setAside: string | null;
  /** Ob sich ein Konto mit einer eigenen App-Registrierung anmelden darf. */
  ownRegistrationAllowed: boolean;
  /** Mandant, auf den `config.json` alle Konten festlegt; sonst `null`. */
  fixedTenant: string | null;
}

/** Tauri-Kommandos rund um die Anmeldung. */
@Service()
export class AccountApi {
  authStatus(): Promise<AuthStatus> {
    return invoke("auth_status");
  }

  signIn({ accountId, registration }: SignInRequest = {}): Promise<Account> {
    return invoke("sign_in", { accountId: accountId ?? null, registration: registration ?? null });
  }

  cancelSignIn(): Promise<void> {
    return invoke("cancel_sign_in");
  }

  signOut(accountId: string): Promise<void> {
    return invoke("sign_out", { accountId });
  }
}

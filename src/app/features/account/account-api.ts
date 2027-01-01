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

/** Was Daylane mit einem geteilten Postfach von selbst tut; am Anfang nichts. */
export interface MailboxOptions {
  /** Neue Mails melden. */
  notify: boolean;
  /** Mails beim Öffnen als gelesen markieren. */
  markRead: boolean;
  /** Regeln anwenden und vorschlagen. */
  rules: boolean;
  /** Unter „Alle Konten“ mitzeigen. */
  joint: boolean;
}

/** Ein geteiltes Postfach läuft über die Anmeldung eines Kontos. */
export interface SharedMailbox extends MailboxOptions {
  ownerId: string;
}

/** Was ein Konto kann; was fehlt, blendet die Oberfläche aus. Mails zeigt jedes. */
export interface Capabilities {
  calendar: boolean;
  contacts: boolean;
  /** Mails lassen sich Kategorien geben. */
  categories: boolean;
  /** Über dieses Konto lassen sich geteilte Postfächer hinzufügen. */
  sharedMailboxes: boolean;
  autoReply: boolean;
  /** Mails lassen sich ändern; sonst zeigt Daylane sie nur. */
  changesMail: boolean;
  /** Ordner lassen sich anlegen, umbenennen und löschen. */
  changesFolders: boolean;
  /** Regeln sortieren neue Mails. */
  rules: boolean;
  /** Mails gehen hinaus; ohne das lassen sich auch Entwürfe nur lesen. */
  sends: boolean;
  /** Im Papierkorb löscht „Löschen“ endgültig; sonst räumt ihn nur der Anbieter. */
  deletesForever: boolean;
  /**
   * Mails tragen eigene Labels, die in keinem Ordner stehen. Auch ihr Platz folgt aus Labels:
   * Nach „Gesendet“ lässt sich nichts verschieben, und was dort liegt, ist schon archiviert.
   */
  labels: boolean;
}

/** Der Server eines IMAP-Kontos; die Verbindung ist immer mit TLS verschlüsselt. */
export interface MailServer {
  host: string;
  port: number;
  /** Benutzername; meist die Adresse. */
  user: string;
}

/** Kalender eines IMAP-Kontos, dessen Termine nur auf diesem Rechner liegen. */
export interface LocalCalendar {
  /** Eingeschaltet; erst dann hat das Konto einen Kalender. */
  on: boolean;
  /** Er enthält Termine, auch wenn er ausgeschaltet ist. */
  hasEvents: boolean;
}

/** `tls`: verschlüsselt ab dem ersten Byte; `startTls`: gleich nach der Begrüßung. */
export type Encryption = "tls" | "startTls";

/** Der Server, über den ein IMAP-Konto sendet (SMTP). */
export interface OutgoingServer {
  host: string;
  port: number;
  encryption: Encryption;
  /** Leer: wie beim Server zum Lesen. */
  user: string;
}

/** Was bei einem Anbieter vor der ersten Anmeldung zu tun ist. */
export interface MailServerHint {
  kind: "enableImap" | "appPassword" | "mailPassword";
  /** Name des Anbieters. */
  provider: string;
  /** Seite des Anbieters, die erklärt, wie es geht. */
  url: string;
}

/** Was zu einer Mailadresse bekannt ist. */
export interface MailServerLookup {
  /** `null`: Der Server muss von Hand eingetragen werden. */
  server: MailServer | null;
  /** Ebenso für den Server zum Senden. */
  outgoing: OutgoingServer | null;
  hint: MailServerHint | null;
  /** Das Postfach liegt bei Microsoft und meldet sich dort im Browser an. */
  microsoft: boolean;
}

/** Bei wem ein Konto ist; ein geteiltes Postfach beim Anbieter seines Kontos. */
export type AccountProvider = "microsoft" | "google" | "imap";

/** Anbieter, bei denen man sich im Browser anmeldet. */
export type BrowserProvider = Exclude<AccountProvider, "imap">;

/** Ein angemeldetes Konto oder ein geteiltes Postfach; beide stehen im Umschalter. */
export interface SignedInAccount extends Account {
  provider: AccountProvider;
  /** Die eigene App-Registrierung des Kontos; `null`, wenn die von Daylane gilt. */
  ownRegistration: OwnRegistration | null;
  /** Nur bei einem Konto über IMAP. */
  mailServer: MailServer | null;
  /** `null` beim Konto selbst. */
  mailbox: SharedMailbox | null;
  /** `null`, wenn das Konto keinen lokalen Kalender haben kann; nur IMAP-Konten können es. */
  localCalendar: LocalCalendar | null;
  capabilities: Capabilities;
}

/** Was eine Anmeldung bewirken soll; ohne Angaben kommt ein Konto dazu. */
export interface SignInRequest {
  /** Nur dieses Konto erneut anmelden; mit einem anderen scheitert es. */
  accountId?: string;
  /** Eigene App-Registrierung; nur bei Microsoft. */
  registration?: OwnRegistration;
  /** Ohne Angabe Microsoft. */
  provider?: BrowserProvider;
}

export interface AuthStatus {
  /** Angemeldete Konten und geteilte Postfächer in der Reihenfolge, in der sie dazukamen. */
  accounts: SignedInAccount[];
  /** Microsoft ist eingerichtet. */
  configured: boolean;
  /** Warum die Anmeldung bei Microsoft nicht möglich ist. */
  problem: string | null;
  /** Google ist eingerichtet; sonst ist davon nichts zu sehen. */
  googleConfigured: boolean;
  /** Warum die Anmeldung bei Google nicht möglich ist; `null` auch, wenn niemand sie eingerichtet hat. */
  googleProblem: string | null;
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

  signIn({ accountId, registration, provider }: SignInRequest = {}): Promise<Account> {
    return invoke("sign_in", {
      accountId: accountId ?? null,
      registration: registration ?? null,
      provider: provider ?? null,
    });
  }

  cancelSignIn(): Promise<void> {
    return invoke("cancel_sign_in");
  }

  /** Sucht die Mailserver zu einer Adresse. */
  findMailServer(address: string): Promise<MailServerLookup> {
    return invoke("find_mail_server", { address });
  }

  /**
   * Fügt ein Konto über IMAP hinzu; `denied`, wenn ein Server Benutzername oder Passwort
   * ablehnt. `name` steht bei Empfängern als Absender und darf leer sein.
   */
  addMailAccount(
    address: string,
    name: string,
    password: string,
    server: MailServer,
    outgoing: OutgoingServer,
  ): Promise<Account> {
    return invoke("add_mail_account", { address, name, password, server, outgoing });
  }

  /** Meldet ein IMAP-Konto mit einem neuen Passwort an. */
  renewMailPassword(accountId: string, password: string): Promise<void> {
    return invoke("renew_mail_password", { accountId, password });
  }

  /** Meldet ein Konto samt seinen geteilten Postfächern ab oder entfernt ein geteiltes Postfach. */
  signOut(accountId: string): Promise<void> {
    return invoke("sign_out", { accountId });
  }

  /** Holt im Browser die Zustimmung zu geteilten Postfächern ein. */
  allowSharedMailboxes(accountId: string): Promise<void> {
    return invoke("allow_shared_mailboxes", { accountId });
  }

  /** Fügt ein geteiltes Postfach hinzu und liefert seine Konto-ID. */
  addSharedMailbox(accountId: string, address: string): Promise<string> {
    return invoke("add_shared_mailbox", { accountId, address });
  }

  setMailboxOptions(accountId: string, options: MailboxOptions): Promise<void> {
    return invoke("set_mailbox_options", { accountId, options });
  }

  /** Schaltet den lokalen Kalender eines IMAP-Kontos ein oder aus; seine Termine bleiben. */
  setLocalCalendar(accountId: string, on: boolean): Promise<void> {
    return invoke("set_local_calendar", { accountId, on });
  }
}

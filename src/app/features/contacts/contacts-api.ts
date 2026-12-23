import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { Recipient } from "../mail/mail-api";

/** Spiegel der Rust-Typen in `src-tauri/src/commands/contacts.rs`. */
export interface ContactFolderSummary {
  id: string;
  /** Den Standardordner nennt Graph ohne Namen; angezeigt wird er als „Kontakte“. */
  name: string | null;
  isDefault: boolean;
  contactCount: number;
}

/** Eine Zeile der Kontaktliste. */
export interface ContactSummary {
  id: string;
  folderId: string;
  /** Anzeigename oder der beste Ersatz (Name, Firma, Mailadresse). */
  name: string | null;
  /** Erste Mailadresse. */
  email: string | null;
  companyName: string | null;
  jobTitle: string | null;
}

export interface PostalAddress {
  street?: string;
  postalCode?: string;
  city?: string;
  state?: string;
  countryOrRegion?: string;
}

/** Alles, was die Detailansicht zeigt; leere Angaben fehlen bzw. sind leere Listen. */
export interface ContactDetail {
  id: string;
  folderId: string;
  name: string | null;
  /** Anzeigename, wie er beim Anbieter steht; `name` ist der beste Ersatz. */
  displayName: string | null;
  givenName: string | null;
  middleName: string | null;
  surname: string | null;
  nickName: string | null;
  title: string | null;
  generation: string | null;
  emailAddresses: Recipient[];
  imAddresses: string[];
  businessPhones: string[];
  homePhones: string[];
  mobilePhone: string | null;
  companyName: string | null;
  department: string | null;
  jobTitle: string | null;
  officeLocation: string | null;
  profession: string | null;
  manager: string | null;
  assistantName: string | null;
  spouseName: string | null;
  businessHomePage: string | null;
  businessAddress: PostalAddress | null;
  homeAddress: PostalAddress | null;
  otherAddress: PostalAddress | null;
  /** `YYYY-MM-DD`. */
  birthday: string | null;
  personalNotes: string | null;
  categories: string[];
  modifiedAt: string | null;
  /** Eine eigene Änderung wartet noch auf den Anbieter. */
  isPending: boolean;
}

export interface ContactsSyncSummary {
  foldersChanged: number;
  contactsChanged: number;
}

/** Werte des Kontaktformulars; leere Felder heißen „kein Wert“. */
export interface ContactInput {
  /** Nur beim Anlegen: Zielordner; `null` ist der Standardordner. */
  folderId: string | null;
  /** Leer: aus den Namensteilen, sonst Firma oder Mailadresse. */
  displayName: string;
  title: string;
  givenName: string;
  middleName: string;
  surname: string;
  /** Höchstens drei. */
  emailAddresses: string[];
  mobilePhone: string;
  /** Je höchstens zwei. */
  businessPhones: string[];
  homePhones: string[];
  companyName: string;
  department: string;
  jobTitle: string;
  businessHomePage: string;
  businessAddress: PostalAddress;
  homeAddress: PostalAddress;
  /** `YYYY-MM-DD` oder leer. */
  birthday: string;
  personalNotes: string;
}

/** Eine eigene Änderung an einem Kontakt, die noch nicht beim Anbieter ist. */
export interface ContactChange {
  id: string;
  contactId: string;
  kind: "create" | "update" | "delete";
  name: string;
  status: "queued" | "failed";
  attempts: number;
  lastError: string | null;
  createdAt: string;
  nextAttemptAt: string;
}

/** Inhalt des Ereignisses `contact-changes`. */
export interface ContactChangesSummary {
  /** Neue Kontakte, die der Anbieter angelegt hat: lokale und neue ID. */
  created: { localId: string; id: string }[];
}

/** Zugriff auf die Kontakt-Kommandos des Rust-Kerns. */
@Service()
export class ContactsApi {
  /** Gleicht Kontaktordner und Kontakte sofort ab. */
  syncContacts(accountId: string): Promise<ContactsSyncSummary> {
    return invoke("sync_contacts", { accountId });
  }

  contactFolders(accountId: string): Promise<ContactFolderSummary[]> {
    return invoke("contact_folders", { accountId });
  }

  /** Kontakte nach Namen sortiert; `folderId` `null` heißt alle Ordner, `query` filtert. */
  contacts(
    accountId: string,
    folderId: string | null,
    query: string | null,
  ): Promise<ContactSummary[]> {
    return invoke("contacts", { accountId, folderId, query });
  }

  contactDetail(accountId: string, contactId: string): Promise<ContactDetail> {
    return invoke("contact_detail", { accountId, contactId });
  }

  /** Legt einen Kontakt an; gibt seine lokale ID zurück. */
  createContact(accountId: string, contact: ContactInput): Promise<string> {
    return invoke("create_contact", { accountId, contact });
  }

  updateContact(accountId: string, contactId: string, contact: ContactInput): Promise<void> {
    return invoke("update_contact", { accountId, contactId, contact });
  }

  deleteContact(accountId: string, contactId: string): Promise<void> {
    return invoke("delete_contact", { accountId, contactId });
  }

  /** Eigene Änderungen, die noch nicht beim Anbieter sind, älteste zuerst. */
  contactChanges(accountId: string): Promise<ContactChange[]> {
    return invoke("contact_changes", { accountId });
  }

  retryContactChange(accountId: string, id: string): Promise<void> {
    return invoke("retry_contact_change", { accountId, id });
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  discardContactChange(accountId: string, id: string): Promise<void> {
    return invoke("discard_contact_change", { accountId, id });
  }
}

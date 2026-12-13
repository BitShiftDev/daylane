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
}

export interface ContactsSyncSummary {
  foldersChanged: number;
  contactsChanged: number;
}

/** Zugriff auf die Kontakt-Kommandos des Rust-Kerns. */
@Service()
export class ContactsApi {
  /** Gleicht Kontaktordner und Kontakte sofort ab. */
  syncContacts(): Promise<ContactsSyncSummary> {
    return invoke("sync_contacts");
  }

  contactFolders(): Promise<ContactFolderSummary[]> {
    return invoke("contact_folders");
  }

  /** Kontakte nach Namen sortiert; `folderId` `null` heißt alle Ordner, `query` filtert. */
  contacts(folderId: string | null, query: string | null): Promise<ContactSummary[]> {
    return invoke("contacts", { folderId, query });
  }

  contactDetail(contactId: string): Promise<ContactDetail> {
    return invoke("contact_detail", { contactId });
  }
}

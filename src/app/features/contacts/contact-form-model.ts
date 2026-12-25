import { texts } from "../../texts/texts";
import type { ContactDetail, ContactInput, PostalAddress } from "./contacts-api";

/** Offenes Kontaktformular: neuer Kontakt (in einem Ordner) oder Änderung. */
export type ContactEditor =
  | { mode: "create"; folderId: string | null; prefill?: ContactPrefill }
  | { mode: "edit"; contact: ContactDetail };

/** Womit das Formular für jemanden aus einer Mail beginnt. */
export interface ContactPrefill {
  name: string | null;
  address: string;
}

export interface AddressModel {
  street: string;
  postalCode: string;
  city: string;
  state: string;
  countryOrRegion: string;
}

/**
 * Werte des Kontaktformulars, alles als Zeichenkette. Mailadressen und
 * Telefonnummern stehen in festen Feldern, so viele, wie Exchange annimmt.
 */
export interface ContactFormModel {
  /** Zielordner beim Anlegen; leer ist der Standardordner. */
  folderId: string;
  title: string;
  givenName: string;
  middleName: string;
  surname: string;
  /** Leer: ergibt sich aus Name, Firma oder Mailadresse. */
  displayName: string;
  email1: string;
  email2: string;
  email3: string;
  mobilePhone: string;
  businessPhone1: string;
  businessPhone2: string;
  homePhone1: string;
  homePhone2: string;
  companyName: string;
  department: string;
  jobTitle: string;
  businessHomePage: string;
  businessAddress: AddressModel;
  homeAddress: AddressModel;
  /** `YYYY-MM-DD` oder leer. */
  birthday: string;
  personalNotes: string;
}

function addressModel(address: PostalAddress | null): AddressModel {
  return {
    street: address?.street ?? "",
    postalCode: address?.postalCode ?? "",
    city: address?.city ?? "",
    state: address?.state ?? "",
    countryOrRegion: address?.countryOrRegion ?? "",
  };
}

/**
 * Anzeigename, der sich ohne eigene Eingabe ergibt, wie im Kern: Vor-,
 * zweiter und Nachname, sonst Firma, sonst die erste Mailadresse.
 */
export function automaticDisplayName(
  m: Pick<ContactFormModel, "givenName" | "middleName" | "surname" | "companyName" | "email1" | "email2" | "email3">,
): string {
  const name = [m.givenName, m.middleName, m.surname]
    .map((p) => p.trim())
    .filter(Boolean)
    .join(" ");
  return (
    name ||
    m.companyName.trim() ||
    [m.email1, m.email2, m.email3].map((e) => e.trim()).find(Boolean) ||
    ""
  );
}

/** „Anna Berger“ oder „Berger, Anna“ in Vor- und Nachname; eine Adresse ist kein Name. */
function splitName(name: string | null): { givenName: string; surname: string } {
  const text = name?.includes("@") ? "" : (name?.trim() ?? "");
  const comma = text.indexOf(",");
  if (comma !== -1) {
    return { givenName: text.slice(comma + 1).trim(), surname: text.slice(0, comma).trim() };
  }
  const space = text.lastIndexOf(" ");
  return space === -1
    ? { givenName: text, surname: "" }
    : { givenName: text.slice(0, space).trim(), surname: text.slice(space + 1) };
}

/** Werte, mit denen das Formular beginnt. */
export function initialModel(editor: ContactEditor): ContactFormModel {
  if (editor.mode === "create") {
    const { givenName, surname } = splitName(editor.prefill?.name ?? null);
    return {
      folderId: editor.folderId ?? "",
      title: "",
      givenName,
      middleName: "",
      surname,
      displayName: "",
      email1: editor.prefill?.address ?? "",
      email2: "",
      email3: "",
      mobilePhone: "",
      businessPhone1: "",
      businessPhone2: "",
      homePhone1: "",
      homePhone2: "",
      companyName: "",
      department: "",
      jobTitle: "",
      businessHomePage: "",
      businessAddress: addressModel(null),
      homeAddress: addressModel(null),
      birthday: "",
      personalNotes: "",
    };
  }
  const c = editor.contact;
  const emails = c.emailAddresses.map((e) => e.address ?? "");
  const model: ContactFormModel = {
    folderId: c.folderId,
    title: c.title ?? "",
    givenName: c.givenName ?? "",
    middleName: c.middleName ?? "",
    surname: c.surname ?? "",
    displayName: c.displayName ?? "",
    email1: emails[0] ?? "",
    email2: emails[1] ?? "",
    email3: emails[2] ?? "",
    mobilePhone: c.mobilePhone ?? "",
    businessPhone1: c.businessPhones[0] ?? "",
    businessPhone2: c.businessPhones[1] ?? "",
    homePhone1: c.homePhones[0] ?? "",
    homePhone2: c.homePhones[1] ?? "",
    companyName: c.companyName ?? "",
    department: c.department ?? "",
    jobTitle: c.jobTitle ?? "",
    businessHomePage: c.businessHomePage ?? "",
    businessAddress: addressModel(c.businessAddress),
    homeAddress: addressModel(c.homeAddress),
    birthday: c.birthday ?? "",
    personalNotes: c.personalNotes ?? "",
  };
  // Entspricht der Anzeigename dem Namen, folgt er ihm auch weiter.
  if (model.displayName.trim() === automaticDisplayName(model)) {
    model.displayName = "";
  }
  return model;
}

function address(a: AddressModel): PostalAddress {
  const part = (v: string) => v.trim() || undefined;
  return {
    street: part(a.street),
    postalCode: part(a.postalCode),
    city: part(a.city),
    state: part(a.state),
    countryOrRegion: part(a.countryOrRegion),
  };
}

/** Eingabe für den Kern; leere Mailadressen und Telefonnummern fallen weg. */
export function toContactInput(model: ContactFormModel, mode: ContactEditor["mode"]): ContactInput {
  const list = (...values: string[]) => values.map((v) => v.trim()).filter(Boolean);
  return {
    folderId: mode === "create" ? model.folderId || null : null,
    displayName: model.displayName.trim(),
    title: model.title.trim(),
    givenName: model.givenName.trim(),
    middleName: model.middleName.trim(),
    surname: model.surname.trim(),
    emailAddresses: list(model.email1, model.email2, model.email3),
    mobilePhone: model.mobilePhone.trim(),
    businessPhones: list(model.businessPhone1, model.businessPhone2),
    homePhones: list(model.homePhone1, model.homePhone2),
    companyName: model.companyName.trim(),
    department: model.department.trim(),
    jobTitle: model.jobTitle.trim(),
    businessHomePage: model.businessHomePage.trim(),
    businessAddress: address(model.businessAddress),
    homeAddress: address(model.homeAddress),
    birthday: model.birthday,
    personalNotes: model.personalNotes.trim(),
  };
}

/** Wie `is_plausible_address` im Kern: etwas vor dem @, ein Punkt in der Domain. */
export function isPlausibleAddress(value: string): boolean {
  const at = value.indexOf("@");
  if (at <= 0 || /[\s<>]/.test(value)) {
    return false;
  }
  const domain = value.slice(at + 1);
  return (
    domain.includes(".") &&
    !domain.startsWith(".") &&
    !domain.endsWith(".") &&
    !domain.includes("@")
  );
}

/** Fehlertext für eine Mailadresse; leer ist erlaubt. */
export function emailError(value: string): string | undefined {
  const trimmed = value.trim();
  return trimmed && !isPlausibleAddress(trimmed)
    ? texts.contacts.form.emailInvalid(trimmed)
    : undefined;
}

import { dateFormat } from "../../texts/format";
import { locale, texts } from "../../texts/texts";
import type {
  ContactDetail,
  ContactFolderSummary,
  ContactSummary,
  PostalAddress,
} from "./contacts-api";

/** Name aus dem Postfach; den Standardordner liefert Graph ohne Namen. */
export function folderName(folder: ContactFolderSummary): string {
  return folder.name ?? (folder.isDefault ? texts.contacts.defaultFolder : texts.common.unnamed);
}

/** Name des Ordners, mit `account` auch, wem er gehört (unter „Alle Konten“). */
export function ownedFolderName(folder: ContactFolderSummary, account: string | null): string {
  const name = folderName(folder);
  return account ? texts.contacts.folderIn(name, account) : name;
}

/**
 * Bis zu zwei Anfangsbuchstaben für das Namensbild: vom ersten und letzten
 * Wort, bei einer Mailadresse nur der erste Buchstabe. Titel wie „Dr.“ zählen nicht.
 */
export function initials(name: string | null): string {
  const text = (name ?? "").trim();
  if (!text) {
    return "?";
  }
  if (text.includes("@") && !text.includes(" ")) {
    return firstLetter(text) ?? "?";
  }
  const words = text
    .split(/[\s,]+/)
    .filter((w) => w && !w.endsWith(".") && firstLetter(w));
  if (words.length === 0) {
    return firstLetter(text) ?? "?";
  }
  // „Müller, Renée“ ist schon „Nachname, Vorname“: Vorname zuerst.
  const ordered = text.includes(",") ? [...words.slice(1), words[0]] : words;
  const first = firstLetter(ordered[0])!;
  const last = ordered.length > 1 ? firstLetter(ordered[ordered.length - 1])! : "";
  return first + last;
}

function firstLetter(word: string): string | undefined {
  return word.match(/\p{L}|\p{N}/u)?.[0].toLocaleUpperCase(locale());
}

/** Farbton 0–359 für das Namensbild, fest je Kontakt. */
export function avatarHue(id: string): number {
  let hash = 0;
  for (const char of id) {
    hash = (hash * 31 + char.codePointAt(0)!) >>> 0;
  }
  return hash % 360;
}

/** Zeilen einer Anschrift, wie man sie in Deutschland schreibt. */
export function addressLines(address: PostalAddress | null): string[] {
  if (!address) {
    return [];
  }
  const clean = (v: string | undefined) => v?.trim() ?? "";
  const lines = clean(address.street).split(/\r?\n/);
  lines.push([clean(address.postalCode), clean(address.city)].filter(Boolean).join(" "));
  lines.push(clean(address.state), clean(address.countryOrRegion));
  return lines.map((l) => l.trim()).filter(Boolean);
}

/**
 * Geburtstag wie „12. April 1985“. Outlook speichert Geburtstage ohne Jahr
 * mit einem Platzhalterjahr (etwa 1604); dann bleibt das Jahr weg.
 */
export function birthdayLabel(birthday: string | null): string | null {
  const match = birthday?.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!match) {
    return null;
  }
  const [year, month, day] = match.slice(1).map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  if (Number.isNaN(date.getTime()) || date.getUTCDate() !== day) {
    return null;
  }
  date.setUTCFullYear(year);
  return dateFormat({
    day: "numeric",
    month: "long",
    year: year < 1800 ? undefined : "numeric",
    timeZone: "UTC",
  }).format(date);
}

export interface PhoneEntry {
  label: string;
  number: string;
}

/** Telefonnummern mit Art, Mobil zuerst. */
export function phoneEntries(contact: ContactDetail): PhoneEntry[] {
  const t = texts.contacts.kinds;
  return [
    ...(contact.mobilePhone ? [{ label: t.mobile, number: contact.mobilePhone }] : []),
    ...contact.businessPhones.map((number) => ({ label: t.business, number })),
    ...contact.homePhones.map((number) => ({ label: t.home, number })),
  ].filter((p) => p.number.trim());
}

/** Adresse einer Webseite zum Öffnen; ohne Schema gilt `https`. Andere Schemata nicht. */
export function webLink(url: string | null): string | null {
  const text = url?.trim();
  if (!text) {
    return null;
  }
  if (/^https?:\/\//i.test(text)) {
    return text;
  }
  return /^[a-z][a-z0-9+.-]*:/i.test(text) ? null : `https://${text}`;
}

/** Position und Abteilung, Firma: Unterzeile unter dem Namen. */
export function roleLine(contact: {
  jobTitle: string | null;
  companyName: string | null;
  department?: string | null;
}): string {
  const role = [contact.jobTitle, contact.department].filter(Boolean).join(", ");
  return [role, contact.companyName].filter(Boolean).join(" · ");
}

/** Zweite Zeile der Liste: Mailadresse, sonst Position und Firma; nie dasselbe wie der Name. */
export function secondaryLine(c: ContactSummary): string {
  return [c.email, roleLine(c)].find((text) => text && text !== c.name) ?? "";
}

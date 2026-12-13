import type {
  ContactDetail,
  ContactFolderSummary,
  ContactSummary,
  ContactsSyncSummary,
} from "../features/contacts/contacts-api";
import type { CommandError } from "../shared/command-error";

/** Erfundene Kontaktordner; den Standardordner liefert Graph ohne Namen. */
const FOLDERS: Omit<ContactFolderSummary, "contactCount">[] = [
  { id: "demo-cf-default", name: null, isDefault: true },
  { id: "demo-cf-family", name: "Familie", isDefault: false },
];

function contact(overrides: Partial<ContactDetail> & Pick<ContactDetail, "id">): ContactDetail {
  return {
    folderId: "demo-cf-default",
    name: null,
    givenName: null,
    middleName: null,
    surname: null,
    nickName: null,
    title: null,
    generation: null,
    emailAddresses: [],
    imAddresses: [],
    businessPhones: [],
    homePhones: [],
    mobilePhone: null,
    companyName: null,
    department: null,
    jobTitle: null,
    officeLocation: null,
    profession: null,
    manager: null,
    assistantName: null,
    spouseName: null,
    businessHomePage: null,
    businessAddress: null,
    homeAddress: null,
    otherAddress: null,
    birthday: null,
    personalNotes: null,
    categories: [],
    modifiedAt: "2026-11-20T10:00:00Z",
    ...overrides,
  };
}

/** Erfundene Kontakte; Namen passen zu den Absendern der Demo-Mails. */
export const DEMO_CONTACTS: ContactDetail[] = [
  contact({
    id: "demo-ct-anna",
    name: "Anna Berger",
    givenName: "Anna",
    surname: "Berger",
    emailAddresses: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    businessPhones: ["+49 30 1234567-12"],
    mobilePhone: "+49 171 5550123",
    companyName: "Nordlicht Planung GmbH",
    department: "Projektleitung",
    jobTitle: "Projektleiterin",
    officeLocation: "Berlin, 3. OG",
    manager: "Jonas Wagner",
    businessHomePage: "www.nordlicht-planung.example",
    businessAddress: {
      street: "Friedrichstraße 112",
      postalCode: "10117",
      city: "Berlin",
      countryOrRegion: "Deutschland",
    },
    categories: ["Projekt Q1", "Kundin"],
    personalNotes: "Bevorzugt Abstimmungen am Dienstagvormittag.\nVertretung im Januar: Jonas Wagner.",
  }),
  contact({
    id: "demo-ct-jonas",
    name: "Jonas Wagner",
    givenName: "Jonas",
    surname: "Wagner",
    emailAddresses: [{ name: "Jonas Wagner", address: "jonas.wagner@example.org" }],
    businessPhones: ["+49 30 1234567-10"],
    companyName: "Nordlicht Planung GmbH",
    jobTitle: "Geschäftsführer",
    assistantName: "Lea Hofmann",
  }),
  contact({
    id: "demo-ct-renee",
    name: "Dr. Renée Müller",
    title: "Dr.",
    givenName: "Renée",
    surname: "Müller",
    emailAddresses: [{ name: "Renée Müller", address: "r.mueller@praxis.example.de" }],
    businessPhones: ["0221 998877"],
    companyName: "Praxis am Ring",
    profession: "Ärztin",
    businessAddress: { street: "Hohenzollernring 48", postalCode: "50672", city: "Köln" },
  }),
  contact({
    id: "demo-ct-joerg",
    name: "Jörg Krämer",
    givenName: "Jörg",
    surname: "Krämer",
    emailAddresses: [
      { name: "Jörg Krämer", address: "joerg@moebel.example" },
      { name: "Jörg Krämer (privat)", address: "joerg.kraemer@mail.example" },
    ],
    mobilePhone: "+49 160 4448899",
    companyName: "Krämer Büromöbel",
    jobTitle: "Vertrieb",
  }),
  contact({
    id: "demo-ct-it",
    name: "IT-Service",
    companyName: "Nordlicht Planung GmbH",
    department: "IT",
    emailAddresses: [{ name: "IT-Service", address: "it-service@example.org" }],
    businessPhones: ["+49 30 1234567-99"],
    categories: ["Intern"],
  }),
  contact({
    id: "demo-ct-sofia",
    name: "Sofia Lindqvist",
    givenName: "Sofia",
    surname: "Lindqvist",
    emailAddresses: [{ name: "Sofia Lindqvist", address: "sofia.lindqvist@example.se" }],
    companyName: "Fjord Analytics AB",
    jobTitle: "Data Engineer",
    businessAddress: {
      street: "Kungsgatan 8",
      postalCode: "111 43",
      city: "Stockholm",
      countryOrRegion: "Schweden",
    },
  }),
  contact({
    id: "demo-ct-praxis",
    companyName: "Zahnarztpraxis Sonnenweg",
    businessPhones: ["030 555 1020"],
    businessAddress: { street: "Sonnenweg 3", postalCode: "10827", city: "Berlin" },
  }),
  contact({
    id: "demo-ct-mama",
    folderId: "demo-cf-family",
    name: "Mama",
    givenName: "Birgit",
    surname: "Neumann",
    emailAddresses: [{ name: "Birgit Neumann", address: "birgit.neumann@mail.example" }],
    homePhones: ["040 7654321"],
    mobilePhone: "+49 151 2223344",
    homeAddress: { street: "Am Deich 17", postalCode: "21129", city: "Hamburg" },
    birthday: "1961-03-08",
    spouseName: "Peter Neumann",
  }),
  contact({
    id: "demo-ct-max",
    folderId: "demo-cf-family",
    name: "Max Neumann",
    givenName: "Max",
    surname: "Neumann",
    nickName: "Maxi",
    mobilePhone: "+49 152 9876543",
    birthday: "1604-07-21",
    personalNotes: "Geburtstag ohne Jahr, wie Outlook ihn speichert.",
  }),
  contact({
    id: "demo-ct-oma",
    folderId: "demo-cf-family",
    givenName: "Ilse",
    surname: "Hartmann",
    name: "Ilse Hartmann",
    homePhones: ["04131 22334"],
    homeAddress: { street: "Lindenstraße 5\nHinterhaus", postalCode: "21335", city: "Lüneburg" },
    birthday: "1938-11-30",
  }),
];

/**
 * Kontakte des Demo-Modus: Ordner, Liste, Suche und Details wie die
 * Kommandos in `src-tauri/src/commands/contacts.rs`. Die Suche verlangt wie
 * der Volltextindex jedes Wort als Wortanfang; Umlaute zählen nicht.
 */
export class DemoContacts {
  constructor(private readonly offline: boolean) {}

  sync(): ContactsSyncSummary | Promise<never> {
    return this.offline
      ? Promise.reject<never>({ kind: "network", message: "Demo im Offline-Modus" } satisfies CommandError)
      : { foldersChanged: 0, contactsChanged: 0 };
  }

  folders(): ContactFolderSummary[] {
    return FOLDERS.map((f) => ({
      ...f,
      contactCount: DEMO_CONTACTS.filter((c) => c.folderId === f.id).length,
    }));
  }

  contacts(folderId: string | null, query: string | null): ContactSummary[] {
    const words = normalize(query ?? "").split(/\s+/).filter(Boolean);
    return DEMO_CONTACTS.filter((c) => !folderId || c.folderId === folderId)
      .filter((c) => words.every((w) => searchWords(c).some((t) => t.startsWith(w))))
      .map(summary)
      .sort((a, b) => (a.name ?? "").localeCompare(b.name ?? "", "de", { sensitivity: "base" }));
  }

  detail(contactId: string): ContactDetail | Promise<never> {
    const found = DEMO_CONTACTS.find((c) => c.id === contactId);
    return (
      found ??
      Promise.reject<never>({ kind: "notFound", message: "Den Kontakt gibt es nicht mehr." } satisfies CommandError)
    );
  }
}

function summary(c: ContactDetail): ContactSummary {
  const email = c.emailAddresses[0]?.address ?? null;
  return {
    id: c.id,
    folderId: c.folderId,
    name:
      c.name ??
      ([c.givenName, c.middleName, c.surname].filter(Boolean).join(" ") || c.companyName || email),
    email,
    companyName: c.companyName,
    jobTitle: c.jobTitle,
  };
}

function searchWords(c: ContactDetail): string[] {
  const phones = [c.mobilePhone, ...c.businessPhones, ...c.homePhones];
  return normalize(
    [
      c.name,
      c.givenName,
      c.middleName,
      c.surname,
      c.nickName,
      ...c.emailAddresses.flatMap((e) => [e.name, e.address]),
      c.companyName,
      c.department,
      c.jobTitle,
      ...phones,
    ]
      .filter(Boolean)
      .join(" "),
  )
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean);
}

export function normalize(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase("de");
}

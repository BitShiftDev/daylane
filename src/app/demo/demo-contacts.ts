import type { ChangeAction, PendingChange } from "../features/areas/pending-changes-api";
import type {
  ContactChangesSummary,
  ContactDetail,
  ContactFolderSummary,
  ContactInput,
  ContactSummary,
  ContactsSyncSummary,
  PostalAddress,
} from "../features/contacts/contacts-api";
import { CONTACT_CHANGES_EVENT } from "../features/contacts/contacts-store";
import type { CommandError } from "../shared/command-error";
import { language } from "../texts/texts";
import type { DemoAccount } from "./demo-accounts";
import { emitForAccount } from "./demo-events";
import { ANNA, JONAS } from "./demo-people";
import { isRejected, say } from "./demo-text";

/** So lange „übermittelt“ die Demo eine Änderung an einem Kontakt. */
const APPLY_DELAY_MS = 1200;

/** Erfundene Kontaktordner; den Standardordner liefert Graph ohne Namen. */
const FOLDERS: Omit<ContactFolderSummary, "contactCount">[] = [
  { id: "demo-cf-default", name: null, isDefault: true },
  { id: "demo-cf-family", name: say({ de: "Familie", en: "Family" }), isDefault: false },
];

export function contact(overrides: Partial<ContactDetail> & Pick<ContactDetail, "id">): ContactDetail {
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
    isPending: false,
    displayName: overrides.name ?? null,
    ...overrides,
  };
}

/** Erfundene Kontakte; Namen passen zu den Absendern der Demo-Mails. */
export const DEMO_CONTACTS: ContactDetail[] = [
  contact({
    id: "demo-ct-anna",
    name: ANNA.name,
    givenName: "Anna",
    surname: say({ de: "Berger", en: "Baker" }),
    emailAddresses: [ANNA],
    businessPhones: [say({ de: "+49 30 1234567-12", en: "020 7946 0112" })],
    mobilePhone: say({ de: "+49 171 5550123", en: "07700 900123" }),
    companyName: say({ de: "Nordlicht Planung GmbH", en: "Northlight Planning Ltd" }),
    department: say({ de: "Projektleitung", en: "Planning" }),
    jobTitle: say({ de: "Projektleiterin", en: "Project manager" }),
    officeLocation: say({ de: "Berlin, 3. OG", en: "Westhaven, 3rd floor" }),
    manager: JONAS.name,
    businessHomePage: say({ de: "www.nordlicht-planung.example", en: "www.northlight-planning.example" }),
    businessAddress: {
      street: say({ de: "Friedrichstraße 112", en: "112 Lantern Street" }),
      postalCode: say({ de: "10117", en: "WH1 4QT" }),
      city: say({ de: "Berlin", en: "Westhaven" }),
      countryOrRegion: say({ de: "Deutschland", en: "United Kingdom" }),
    },
    categories: [say({ de: "Projekt Q1", en: "Q1 project" }), say({ de: "Kundin", en: "Client" })],
    personalNotes: say({
      de: "Bevorzugt Abstimmungen am Dienstagvormittag.\nVertretung im Januar: Jonas Wagner.",
      en: "Prefers meetings on Tuesday mornings.\nStand-in in January: Joel Walker.",
    }),
  }),
  contact({
    id: "demo-ct-jonas",
    name: JONAS.name,
    givenName: say({ de: "Jonas", en: "Joel" }),
    surname: say({ de: "Wagner", en: "Walker" }),
    emailAddresses: [JONAS],
    businessPhones: [say({ de: "+49 30 1234567-10", en: "020 7946 0110" })],
    companyName: say({ de: "Nordlicht Planung GmbH", en: "Northlight Planning Ltd" }),
    jobTitle: say({ de: "Geschäftsführer", en: "Managing director" }),
    assistantName: say({ de: "Lea Hofmann", en: "Leah Hoffman" }),
  }),
  contact({
    id: "demo-ct-renee",
    name: say({ de: "Dr. Renée Müller", en: "Dr Renée Miller" }),
    title: say({ de: "Dr.", en: "Dr" }),
    givenName: "Renée",
    surname: say({ de: "Müller", en: "Miller" }),
    emailAddresses: [{ name: say({ de: "Renée Müller", en: "Renée Miller" }), address: say({ de: "r.mueller@praxis.example.de", en: "r.miller@surgery.example" }) }],
    businessPhones: [say({ de: "0221 998877", en: "01632 960877" })],
    companyName: say({ de: "Praxis am Ring", en: "Ringway Surgery" }),
    profession: say({ de: "Ärztin", en: "Doctor" }),
    businessAddress: { street: say({ de: "Hohenzollernring 48", en: "48 Ringway" }), postalCode: say({ de: "50672", en: "WH3 7RS" }), city: say({ de: "Köln", en: "Westhaven" }) },
  }),
  contact({
    id: "demo-ct-joerg",
    name: say({ de: "Jörg Krämer", en: "George Cramer" }),
    givenName: say({ de: "Jörg", en: "George" }),
    surname: say({ de: "Krämer", en: "Cramer" }),
    emailAddresses: [
      { name: say({ de: "Jörg Krämer", en: "George Cramer" }), address: say({ de: "joerg@moebel.example", en: "george@furniture.example" }) },
      { name: say({ de: "Jörg Krämer (privat)", en: "George Cramer (personal)" }), address: say({ de: "joerg.kraemer@mail.example", en: "george.cramer@mail.example" }) },
    ],
    mobilePhone: say({ de: "+49 160 4448899", en: "07700 900899" }),
    companyName: say({ de: "Krämer Büromöbel", en: "Cramer Office Furniture" }),
    jobTitle: say({ de: "Vertrieb", en: "Sales" }),
  }),
  contact({
    id: "demo-ct-it",
    name: say({ de: "IT-Service", en: "IT service desk" }),
    companyName: say({ de: "Nordlicht Planung GmbH", en: "Northlight Planning Ltd" }),
    department: "IT",
    emailAddresses: [{ name: say({
      de: "IT-Service",
      en: "IT service desk",
    }), address: "it-service@example.org" }],
    businessPhones: [say({ de: "+49 30 1234567-99", en: "020 7946 0199" })],
    categories: [say({ de: "Intern", en: "Internal" })],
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
      countryOrRegion: say({ de: "Schweden", en: "Sweden" }),
    },
  }),
  contact({
    id: "demo-ct-praxis",
    companyName: say({ de: "Zahnarztpraxis Sonnenweg", en: "Sunny Lane Dental Practice" }),
    businessPhones: [say({ de: "030 555 1020", en: "01632 960020" })],
    businessAddress: { street: say({ de: "Sonnenweg 3", en: "3 Sunny Lane" }), postalCode: say({ de: "10827", en: "WH2 9LB" }), city: say({ de: "Berlin", en: "Westhaven" }) },
  }),
  contact({
    id: "demo-ct-mama",
    folderId: "demo-cf-family",
    name: say({ de: "Mama", en: "Mum" }),
    givenName: say({ de: "Birgit", en: "Bridget" }),
    surname: say({ de: "Neumann", en: "Newman" }),
    emailAddresses: [{ name: say({ de: "Birgit Neumann", en: "Bridget Newman" }), address: say({ de: "birgit.neumann@mail.example", en: "bridget.newman@mail.example" }) }],
    homePhones: [say({ de: "040 7654321", en: "01632 960321" })],
    mobilePhone: say({ de: "+49 151 2223344", en: "07700 900344" }),
    homeAddress: { street: say({ de: "Am Deich 17", en: "17 Harbour View" }), postalCode: say({ de: "21129", en: "SH4 2DN" }), city: say({ de: "Hamburg", en: "Seaholm" }) },
    birthday: "1961-03-08",
    spouseName: say({ de: "Peter Neumann", en: "Peter Newman" }),
  }),
  contact({
    id: "demo-ct-max",
    folderId: "demo-cf-family",
    name: say({ de: "Max Neumann", en: "Max Newman" }),
    givenName: "Max",
    surname: say({ de: "Neumann", en: "Newman" }),
    nickName: "Maxi",
    mobilePhone: say({ de: "+49 152 9876543", en: "07700 900543" }),
    birthday: "1604-07-21",
    personalNotes: say({
      de: "Geburtstag ohne Jahr, wie Outlook ihn speichert.",
      en: "Birthday without a year, the way Outlook stores it.",
    }),
  }),
  contact({
    id: "demo-ct-oma",
    folderId: "demo-cf-family",
    givenName: say({ de: "Ilse", en: "Elsie" }),
    surname: say({ de: "Hartmann", en: "Hartman" }),
    name: say({ de: "Ilse Hartmann", en: "Elsie Hartman" }),
    homePhones: [say({ de: "04131 22334", en: "01632 960334" })],
    homeAddress: { street: say({ de: "Lindenstraße 5\nHinterhaus", en: "5 Orchard Row\nGarden flat" }), postalCode: say({ de: "21335", en: "SH2 6EP" }), city: say({ de: "Lüneburg", en: "Seaholm" }) },
    birthday: "1938-11-30",
  }),
];

/** Eine wartende Änderung samt Zustand davor, damit „Verwerfen“ ihn wiederherstellt. */
type DemoChange = PendingChange & { contactId: string; before: ContactDetail | null };

/**
 * Kontakte des Demo-Modus: Ordner, Liste, Suche und Details wie die
 * Kommandos in `src-tauri/src/commands/contacts.rs`. Die Suche verlangt wie
 * der Volltextindex jedes Wort als Wortanfang; Umlaute zählen nicht.
 *
 * Anlegen, Ändern und Löschen wirken sofort, warten kurz als „Wird
 * abgeglichen …“ und gelten dann als angenommen; neue Kontakte bekommen
 * dabei ihre ID „beim Anbieter“. Einen Namen mit „abgelehnt“ lehnt die Demo
 * beim ersten Versuch ab; offline bleiben Änderungen liegen.
 */
export class DemoContacts {
  private readonly changes: DemoChange[] = [];
  private nextId = 1;

  private readonly entries: ContactDetail[];

  constructor(
    private readonly data: DemoAccount,
    private readonly offline: boolean,
  ) {
    this.entries = data.contacts;
  }

  create(input: ContactInput): string {
    const id = `local:demo-${this.nextId++}`;
    const folderId = input.folderId ?? "demo-cf-default";
    const created = { ...applyInput(contact({ id, folderId }), input), isPending: true };
    this.entries.push(created);
    this.queue("create", created, null);
    return id;
  }

  update(contactId: string, input: ContactInput): void {
    const index = this.entries.findIndex((c) => c.id === contactId);
    if (index < 0) {
      throw notFound();
    }
    const before = this.entries[index];
    this.entries[index] = { ...applyInput(before, input), isPending: true };
    this.queue("update", this.entries[index], before);
  }

  delete(contactId: string): void {
    const index = this.entries.findIndex((c) => c.id === contactId);
    if (index < 0) {
      throw notFound();
    }
    const [before] = this.entries.splice(index, 1);
    // Ein neuer Kontakt, der noch wartet, verschwindet ohne Aufruf.
    const unsent = this.changes.findIndex((c) => c.contactId === contactId && c.action === "create");
    if (unsent >= 0 && this.changes[unsent].attempts === 0) {
      this.changes.splice(unsent, 1);
      return;
    }
    this.queue("delete", before, before);
  }

  list(): PendingChange[] {
    return this.changes.map(({ contactId: _contactId, before: _before, ...change }) => change);
  }

  retry(id: string): void {
    const change = this.changes.find((c) => c.id === id);
    if (!change) {
      throw { kind: "notFound", message: say({
        de: "Die Änderung wartet nicht mehr.",
        en: "The change is no longer pending.",
      }) } satisfies CommandError;
    }
    change.status = "queued";
    change.lastError = null;
    this.later(change.id);
  }

  discard(id: string): void {
    const index = this.changes.findIndex((c) => c.id === id);
    if (index < 0) {
      return;
    }
    const [change] = this.changes.splice(index, 1);
    const current = this.entries.findIndex((c) => c.id === change.contactId);
    if (current >= 0) {
      this.entries.splice(current, 1);
    }
    if (change.before) {
      this.entries.push({ ...change.before, isPending: false });
    }
  }

  private queue(action: ChangeAction, c: ContactDetail, before: ContactDetail | null): void {
    const now = new Date().toISOString();
    const change: DemoChange = {
      id: `demo-contact-change-${this.nextId++}`,
      area: "contacts",
      action,
      subject: summary(c).name ?? "",
      folderName: null,
      folderRole: null,
      addedLabels: [],
      removedLabels: [],
      contactId: c.id,
      status: "queued",
      attempts: 0,
      lastError: null,
      createdAt: now,
      nextAttemptAt: now,
      before,
    };
    this.changes.push(change);
    this.later(change.id);
  }

  /** Übermittelt eine Änderung nach kurzer Zeit, außer offline. */
  private later(id: string): void {
    if (this.offline) {
      return;
    }
    setTimeout(() => {
      const change = this.changes.find((c) => c.id === id);
      if (!change || change.status !== "queued") {
        return;
      }
      change.attempts += 1;
      const summaryOut: ContactChangesSummary = { created: [] };
      if (isRejected(change.subject) && change.attempts === 1) {
        change.status = "failed";
        change.lastError =
          say({
            de: "HTTP 400 (ErrorInvalidRequest): Die Demo lehnt Kontakte mit „abgelehnt“ im Namen ab.",
            en: "HTTP 400 (ErrorInvalidRequest): The demo rejects contacts with “rejected” in their name.",
          });
      } else {
        this.changes.splice(this.changes.indexOf(change), 1);
        const stored = this.entries.find((c) => c.id === change.contactId);
        if (stored && change.action === "create") {
          const newId = `demo-ct-new-${this.nextId++}`;
          summaryOut.created.push({ localId: stored.id, id: newId });
          for (const later of this.changes.filter((c) => c.contactId === stored.id)) {
            later.contactId = newId;
          }
          stored.id = newId;
        }
        if (stored && !this.changes.some((c) => c.contactId === stored.id)) {
          stored.isPending = false;
        }
      }
      emitForAccount(this.data.account.id, CONTACT_CHANGES_EVENT, summaryOut);
    }, APPLY_DELAY_MS);
  }

  sync(): ContactsSyncSummary | Promise<never> {
    return this.offline
      ? Promise.reject<never>({ kind: "network", message: say({
        de: "Demo im Offline-Modus",
        en: "Demo in offline mode",
      }) } satisfies CommandError)
      : { foldersChanged: 0, contactsChanged: 0 };
  }

  folders(): ContactFolderSummary[] {
    return FOLDERS.map((f) => ({
      ...f,
      contactCount: this.entries.filter((c) => c.folderId === f.id).length,
    }));
  }

  contacts(folderId: string | null, query: string | null): ContactSummary[] {
    const words = normalize(query ?? "").split(/[^\p{L}\p{N}]+/u).filter(Boolean);
    return this.entries.filter((c) => !folderId || c.folderId === folderId)
      .filter((c) => words.every((w) => searchWords(c).some((t) => t.startsWith(w))))
      .map(summary)
      .sort((a, b) => (a.name ?? "").localeCompare(b.name ?? "", language(), { sensitivity: "base" }));
  }

  detail(contactId: string): ContactDetail | Promise<never> {
    const found = this.entries.find((c) => c.id === contactId);
    return found ?? Promise.reject<never>(notFound());
  }
}

function notFound(): CommandError {
  return { kind: "notFound", message: say({
    de: "Den Kontakt gibt es nicht mehr.",
    en: "This contact no longer exists.",
  }) };
}

/** Werte des Formulars auf einen Kontakt übertragen, wie der Kern es lokal tut. */
function applyInput(c: ContactDetail, input: ContactInput): ContactDetail {
  const text = (v: string) => v.trim() || null;
  const address = (a: PostalAddress) => (Object.values(a).some((v) => v?.trim()) ? a : null);
  const names = [input.givenName, input.middleName, input.surname].map((p) => p.trim()).filter(Boolean);
  const displayName =
    text(input.displayName) ??
    (names.join(" ") || text(input.companyName) || input.emailAddresses[0] || null);
  return {
    ...c,
    name: displayName,
    displayName,
    title: text(input.title),
    givenName: text(input.givenName),
    middleName: text(input.middleName),
    surname: text(input.surname),
    emailAddresses: input.emailAddresses.map((address) => ({
      name: c.emailAddresses.find((e) => e.address === address)?.name ?? displayName,
      address,
    })),
    mobilePhone: text(input.mobilePhone),
    businessPhones: input.businessPhones,
    homePhones: input.homePhones,
    companyName: text(input.companyName),
    department: text(input.department),
    jobTitle: text(input.jobTitle),
    businessHomePage: text(input.businessHomePage),
    businessAddress: address(input.businessAddress),
    homeAddress: address(input.homeAddress),
    birthday: text(input.birthday),
    personalNotes: text(input.personalNotes),
  };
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

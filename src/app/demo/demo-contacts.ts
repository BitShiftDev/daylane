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
import type { DemoAccount } from "./demo-accounts";
import { emitForAccount } from "./demo-events";

/** So lange „übermittelt“ die Demo eine Änderung an einem Kontakt. */
const APPLY_DELAY_MS = 1200;

/** Erfundene Kontaktordner; den Standardordner liefert Graph ohne Namen. */
const FOLDERS: Omit<ContactFolderSummary, "contactCount">[] = [
  { id: "demo-cf-default", name: null, isDefault: true },
  { id: "demo-cf-family", name: "Familie", isDefault: false },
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

/** Eine wartende Änderung samt Zustand davor, damit „Verwerfen“ ihn wiederherstellt. */
type DemoChange = PendingChange & { contactId: string; before: ContactDetail | null };

/**
 * Kontakte des Demo-Modus: Ordner, Liste, Suche und Details wie die
 * Kommandos in `src-tauri/src/commands/contacts.rs`. Die Suche verlangt wie
 * der Volltextindex jedes Wort als Wortanfang; Umlaute zählen nicht.
 *
 * Anlegen, Ändern und Löschen wirken sofort, warten kurz als „Wird mit
 * Microsoft abgeglichen …“ und gelten dann als angenommen; neue Kontakte
 * bekommen dabei ihre ID „beim Anbieter“. Einen Namen mit „abgelehnt“ lehnt
 * die Demo beim ersten Versuch ab; offline bleiben Änderungen liegen.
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
      throw { kind: "notFound", message: "Die Änderung wartet nicht mehr." } satisfies CommandError;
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
      if (change.subject.includes("abgelehnt") && change.attempts === 1) {
        change.status = "failed";
        change.lastError =
          "HTTP 400 (ErrorInvalidRequest): Die Demo lehnt Kontakte mit „abgelehnt“ im Namen ab.";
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
      ? Promise.reject<never>({ kind: "network", message: "Demo im Offline-Modus" } satisfies CommandError)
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
      .sort((a, b) => (a.name ?? "").localeCompare(b.name ?? "", "de", { sensitivity: "base" }));
  }

  detail(contactId: string): ContactDetail | Promise<never> {
    const found = this.entries.find((c) => c.id === contactId);
    return found ?? Promise.reject<never>(notFound());
  }
}

function notFound(): CommandError {
  return { kind: "notFound", message: "Den Kontakt gibt es nicht mehr." };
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

import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import { namedAccount, needsAccount } from "../demo/account-commands";
import type { PendingChange } from "../features/areas/pending-changes-api";
import type { AuthStatus, Capabilities, SignedInAccount } from "../features/account/account-api";
import { SessionStore } from "../features/account/session-store";
import type {
  ContactDetail,
  ContactFolderSummary,
  ContactSummary,
} from "../features/contacts/contacts-api";
import type {
  ConversationSummary,
  FolderSummary,
  LabelSummary,
  MessageDetail,
  MessageSummary,
  OutboxItem,
} from "../features/mail/mail-api";
import type { MailListEntry } from "../features/mail/mail-store";
import {
  DEFAULT_SETTINGS,
  type Settings,
  type SettingsState,
} from "../features/settings/settings-api";
import type { CommandError } from "../shared/command-error";

/** Antwort auf ein Kommando: Wert, Fehler oder eine Funktion der Argumente und des Kontos. */
type Handler = (args: Record<string, unknown>, accountId: string | undefined) => unknown;

interface Call {
  cmd: string;
  /** Konto, das der Aufruf nennt; steht nicht noch einmal in `args`. */
  accountId?: string;
  args: Record<string, unknown>;
}

/**
 * Ersetzt die Rust-Kommandos im Test. Unbekannte Kommandos schlagen fehl,
 * damit kein Aufruf unbemerkt bleibt. `calls` hält alle Aufrufe fest; wer ein
 * Konto nennen muss und es nicht tut, lässt den Test in `clear` scheitern.
 * Ereignisse aus Rust stellt `emit` nach.
 */
export class MockCommands {
  readonly calls: Call[] = [];
  private readonly handlers = new Map<string, Handler>();

  constructor() {
    mockIPC((cmd, payload) => {
      let args = (payload ?? {}) as Record<string, unknown>;
      const accountId = needsAccount(cmd) ? namedAccount(args) : undefined;
      if (accountId !== undefined && !(args instanceof Uint8Array)) {
        const { accountId: _, ...rest } = args;
        args = rest;
      }
      this.calls.push({ cmd, accountId, args });
      const handler = this.handlers.get(cmd);
      if (!handler) {
        throw new Error(`Kein Testverhalten für Kommando ${cmd}`);
      }
      return handler(args, accountId);
    }, { shouldMockEvents: true });
    // Fast jede Ansicht gehört zu einem Konto.
    this.returns("auth_status", status({ accounts: [ACCOUNT] }));
    // Fast jede Ansicht liest oder schreibt Einstellungen; Tests überschreiben das bei Bedarf.
    this.returns("settings", settingsState());
    this.returns("mail_rules", []);
    this.returns("message_rule_entry", null);
    this.returns("rule_job", null);
    this.returns("rule_suggestion", null);
    this.returns("used_categories", []);
    // Nur Konten bei Google haben Labels.
    this.returns("mail_labels", []);
    // Jede geöffnete Mail fragt nach Anhängen und Bildern im Text.
    this.returns("message_attachments", []);
    this.returns("message_inline_images", []);
    this.returns("draft_inline_images", []);
    // Die Einstellungen fragen danach, sobald der Abschnitt aufgeht.
    this.fails("auto_reply", { kind: "consentRequired", message: "Zustimmung fehlt" });
    // Das Terminformular fragt, sobald jemand eingeladen ist.
    this.returns("attendee_times", []);
    this.handles("update_settings", (args) => args["settings"]);
  }

  /** Ereignis zu einem Konto, wie es der Rust-Kern sendet. */
  emit(event: string, content: object = {}, accountId = ACCOUNT.id): Promise<void> {
    return emit(event, { ...content, accountId });
  }

  /** Kommando liefert `value`. */
  returns(cmd: string, value: unknown): this {
    this.handlers.set(cmd, () => value);
    return this;
  }

  /** Kommando antwortet je nach Argumenten. */
  handles(cmd: string, handler: Handler): this {
    this.handlers.set(cmd, handler);
    return this;
  }

  /** Kommando antwortet jedem Konto etwas anderes. */
  perAccount(cmd: string, values: Record<string, unknown>): this {
    return this.handles(cmd, (_, accountId) => values[accountId ?? ""]);
  }

  /** Kommando schlägt mit `error` fehl, wie ein `Err` aus Rust. */
  fails(cmd: string, error: CommandError): this {
    this.handlers.set(cmd, () => Promise.reject(error));
    return this;
  }

  /** Kommando antwortet erst, wenn der Test `resolve` aufruft. */
  waits(cmd: string): { resolve: (value: unknown) => void } {
    let resolve!: (value: unknown) => void;
    const pending = new Promise((r) => (resolve = r));
    this.handlers.set(cmd, () => pending);
    return { resolve: (value) => resolve(value) };
  }

  /** Einstellungen aus dem letzten Aufruf von `update_settings`. */
  savedSettings(): Settings | undefined {
    return this.calls.filter((c) => c.cmd === "update_settings").at(-1)?.args["settings"] as
      | Settings
      | undefined;
  }

  count(cmd: string): number {
    return this.calls.filter((c) => c.cmd === cmd).length;
  }

  clear(): void {
    clearMocks();
    const nameless = this.calls.filter((c) => needsAccount(c.cmd) && !c.accountId);
    if (nameless.length > 0) {
      throw new Error(`Ohne Konto aufgerufen: ${nameless.map((c) => c.cmd).join(", ")}`);
    }
  }
}

/** Was ein Geschäftskonto bei Microsoft kann. */
const ALL_CAPABILITIES: Capabilities = {
  calendar: true,
  contacts: true,
  categories: true,
  sharedMailboxes: true,
  autoReply: true,
  changesMail: true,
  changesFolders: true,
  rules: true,
  sends: true,
  deletesForever: true,
  labels: false,
};
const MAIL_ONLY: Capabilities = {
  calendar: false,
  contacts: false,
  categories: false,
  sharedMailboxes: false,
  autoReply: false,
  changesMail: true,
  changesFolders: true,
  rules: true,
  sends: true,
  deletesForever: true,
  labels: false,
};

export const ACCOUNT: SignedInAccount = {
  id: "user-1",
  provider: "microsoft",
  email: "alex.neumann@example.org",
  displayName: "Alex Neumann",
  ownRegistration: null,
  mailServer: null,
  mailbox: null,
  localCalendar: null,
  capabilities: ALL_CAPABILITIES,
};

/** Ein zweites Konto, etwa privat neben dem der Firma. */
export const OTHER_ACCOUNT: SignedInAccount = {
  id: "user-2",
  provider: "microsoft",
  email: "post@example.com",
  displayName: null,
  ownRegistration: null,
  mailServer: null,
  mailbox: null,
  localCalendar: null,
  capabilities: { ...ALL_CAPABILITIES, sharedMailboxes: false },
};

/** Ein geteiltes Postfach, das über `ACCOUNT` läuft; Daylane tut darin nichts von selbst. */
export const MAILBOX: SignedInAccount = {
  id: "shared-1",
  provider: "microsoft",
  email: "info@example.org",
  displayName: null,
  ownRegistration: null,
  mailServer: null,
  mailbox: { ownerId: ACCOUNT.id, notify: false, markRead: false, rules: false, joint: false },
  localCalendar: null,
  capabilities: { ...MAIL_ONLY, categories: true },
};

/** Ein Konto, das nur Mail hat, ohne Kalender, Kontakte und Kategorien. */
export const MAIL_ACCOUNT: SignedInAccount = {
  id: "user-3",
  provider: "imap",
  email: "nur-mail@example.net",
  displayName: null,
  ownRegistration: null,
  mailServer: { host: "imap.example.net", port: 993, user: "nur-mail@example.net" },
  mailbox: null,
  localCalendar: { on: false, hasEvents: false },
  capabilities: MAIL_ONLY,
};

/** Ein Google-Konto; senden, Ordner und Regeln fehlen ihm noch. */
export const GOOGLE_ACCOUNT: SignedInAccount = {
  id: "google-1",
  provider: "google",
  email: "alex@mail.example",
  displayName: null,
  ownRegistration: null,
  mailServer: null,
  mailbox: null,
  localCalendar: null,
  capabilities: {
    ...MAIL_ONLY,
    changesFolders: false,
    rules: false,
    sends: false,
    deletesForever: false,
    labels: true,
  },
};

/** Dasselbe Konto mit eingeschaltetem lokalem Kalender. */
export const LOCAL_CALENDAR_ACCOUNT: SignedInAccount = {
  ...MAIL_ACCOUNT,
  localCalendar: { on: true, hasEvents: true },
  capabilities: { ...MAIL_ONLY, calendar: true },
};

/** Wartet nach `render`, bis das Konto geladen ist; im Programm ist es das immer schon. */
export async function signedIn(): Promise<void> {
  TestBed.inject(SessionStore);
  await TestBed.inject(ApplicationRef).whenStable();
}

export function status(overrides: Partial<AuthStatus> = {}): AuthStatus {
  return {
    accounts: [],
    configured: true,
    problem: null,
    googleConfigured: false,
    googleProblem: null,
    configPath: "/home/test/.config/io.github.BitShiftDev.daylane/config.json",
    setAside: null,
    ownRegistrationAllowed: true,
    fixedTenant: null,
    ...overrides,
  };
}

/** Antwort von `settings`; `settings` überschreibt einzelne Abschnitte. */
export function settingsState(
  settings: { [K in keyof Settings]?: Partial<Settings[K]> } = {},
  overrides: Partial<Omit<SettingsState, "settings">> = {},
): SettingsState {
  return {
    settings: {
      general: { ...DEFAULT_SETTINGS.general, ...settings.general },
      mail: { ...DEFAULT_SETTINGS.mail, ...settings.mail },
      calendar: { ...DEFAULT_SETTINGS.calendar, ...settings.calendar },
      colors: { ...DEFAULT_SETTINGS.colors, ...settings.colors },
      classic: { ...DEFAULT_SETTINGS.classic, ...settings.classic },
      notifications: { ...DEFAULT_SETTINGS.notifications, ...settings.notifications },
      background: { ...DEFAULT_SETTINGS.background, ...settings.background },
    },
    fresh: false,
    problem: null,
    setup: {
      settingsPath: "/home/test/.config/io.github.BitShiftDev.daylane/settings.json",
      configPath: "/home/test/.config/io.github.BitShiftDev.daylane/config.json",
      clientId: "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc",
      tenant: "common",
      people: false,
    },
    ...overrides,
  };
}

/** Ein eigenes Label bei Gmail; der Kern nennt sie nach Name sortiert. */
export function label(
  id: string,
  name: string,
  overrides: Partial<LabelSummary> = {},
): LabelSummary {
  return {
    id,
    name,
    textColor: null,
    backgroundColor: null,
    sidebar: "show",
    inLists: true,
    unreadCount: 0,
    olderMissing: false,
    ...overrides,
  };
}

export function folder(overrides: Partial<FolderSummary> = {}): FolderSummary {
  return {
    id: "inbox-id",
    parentId: "root",
    name: "Posteingang",
    role: "inbox",
    unreadCount: 0,
    totalCount: 0,
    olderMissing: false,
    ...overrides,
  };
}

/** Typischer Ordnerbaum: Standardordner und ein Archiv mit Unterordner. */
export const FOLDERS: FolderSummary[] = [
  folder({ id: "archive-id", name: "Archiv", role: "archive", totalCount: 120 }),
  folder({ id: "inbox-id", name: "Posteingang", role: "inbox", unreadCount: 2, totalCount: 3 }),
  folder({ id: "projects-id", parentId: "archive-id", name: "Projekte", role: null }),
  folder({ id: "sent-id", name: "Gesendete Elemente", role: "sentitems" }),
  folder({ id: "news-id", name: "Newsletter", role: null, unreadCount: 7 }),
];

export function message(overrides: Partial<MessageSummary> = {}): MessageSummary {
  return {
    accountId: ACCOUNT.id,
    id: "msg-1",
    folderId: "inbox-id",
    conversationId: "conv-1",
    subject: "Abstimmung Projektplan Q1",
    fromName: "Anna Berger",
    fromAddress: "anna.berger@example.org",
    receivedAt: "2026-12-08T07:42:10Z",
    isRead: false,
    hasAttachments: false,
    isFlagged: false,
    preview: "Hallo zusammen, anbei der Entwurf.",
    categories: [],
    labels: [],
    fromPerson: true,
    ...overrides,
  };
}

/** Konversation mit `latest` als neuester Mail; Zähler passend zu ihr. */
export function conversation(
  latest: MessageSummary = message(),
  overrides: Partial<Omit<ConversationSummary, "latest">> = {},
): ConversationSummary {
  return {
    latest,
    messageCount: 1,
    unreadCount: latest.isRead ? 0 : 1,
    hasAttachments: latest.hasAttachments,
    isFlagged: latest.isFlagged,
    labels: latest.labels,
    folderIds: [latest.folderId],
    ...overrides,
  };
}

/** Zeile der Mailliste für eine Mail; Schlüssel ist ihre Mail-ID. */
export function entry(
  latest: MessageSummary = message(),
  overrides: Partial<MailListEntry> = {},
): MailListEntry {
  return {
    key: latest.id,
    latest,
    messageCount: 1,
    unreadCount: latest.isRead ? 0 : 1,
    hasAttachments: latest.hasAttachments,
    isFlagged: latest.isFlagged,
    labels: latest.labels,
    folderIds: [latest.folderId],
    ...overrides,
  };
}

export function detail(overrides: Partial<MessageDetail> = {}): MessageDetail {
  return {
    toRecipients: [{ name: "Alex Neumann", address: "alex.neumann@example.org" }],
    ccRecipients: [],
    body: {
      contentType: "html",
      content: '<p>Hallo zusammen,</p><p>anbei der <a href="https://example.org/plan">Entwurf</a>.</p>',
    },
    ...overrides,
  };
}

export function outboxItem(overrides: Partial<OutboxItem> = {}): OutboxItem {
  return {
    id: "out-1",
    kind: "new",
    subject: "Termin am Dienstag",
    to: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    status: "queued",
    accepted: false,
    attempts: 0,
    lastError: null,
    atSendLimit: false,
    createdAt: "2026-12-10T09:00:00.000Z",
    nextAttemptAt: "2026-12-10T09:00:00.000Z",
    remoteDraftId: null,
    ...overrides,
  };
}

/** Eine abgelehnte Änderung, ohne Angabe an einer Mail. */
export function pendingChange(overrides: Partial<PendingChange> = {}): PendingChange {
  return {
    id: "change-1",
    area: "mail",
    action: "move",
    folderName: "Projekte",
    folderRole: null,
    addedLabels: [],
    removedLabels: [],
    subject: "Abstimmung Projektplan Q1",
    status: "failed",
    attempts: 1,
    lastError: "HTTP 403 (ErrorAccessDenied): Access is denied.",
    createdAt: "2026-12-10T09:00:00.000Z",
    nextAttemptAt: "2026-12-10T09:00:00.000Z",
    ...overrides,
  };
}

/** Standardordner (ohne Namen, wie von Graph) und ein eigener Ordner. */
export const CONTACT_FOLDERS: ContactFolderSummary[] = [
  { id: "cf-default", name: null, isDefault: true, contactCount: 2 },
  { id: "cf-family", name: "Familie", isDefault: false, contactCount: 1 },
];

export function contactSummary(overrides: Partial<ContactSummary> = {}): ContactSummary {
  return {
    id: "ct-anna",
    folderId: "cf-default",
    name: "Anna Berger",
    email: "anna.berger@example.org",
    companyName: "Nordlicht Planung GmbH",
    jobTitle: "Projektleiterin",
    ...overrides,
  };
}

export function contactDetail(overrides: Partial<ContactDetail> = {}): ContactDetail {
  return {
    id: "ct-anna",
    folderId: "cf-default",
    name: "Anna Berger",
    givenName: "Anna",
    middleName: null,
    surname: "Berger",
    nickName: null,
    title: null,
    generation: null,
    emailAddresses: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
    imAddresses: [],
    businessPhones: ["+49 30 1234567-12"],
    homePhones: [],
    mobilePhone: "+49 171 5550123",
    companyName: "Nordlicht Planung GmbH",
    department: "Projektleitung",
    jobTitle: "Projektleiterin",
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
    displayName: "Anna Berger",
    isPending: false,
    ...overrides,
  };
}

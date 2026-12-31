import type { Account } from "../features/account/account-api";
import type { CalendarSummary, EventSummary } from "../features/calendar/calendar-api";
import type { ContactDetail } from "../features/contacts/contacts-api";
import type { FolderSummary, MessageSummary } from "../features/mail/mail-api";
import type { MailRule } from "../features/rules/rules-api";
import { DEMO_CALENDARS, demoBusyDay, demoEvents, localCalendar } from "./demo-calendar";
import { DEMO_CONTACTS } from "./demo-contacts";
import { DEMO_FOLDERS, DEMO_MESSAGES, WORK_ACCOUNT } from "./demo-data";
import {
  CLUB_ACCOUNT,
  CLUB_MESSAGES,
  GOOGLE_ACCOUNT,
  PRIVATE_ACCOUNT,
  PRIVATE_CALENDARS,
  PRIVATE_CONTACTS,
  PRIVATE_FOLDERS,
  PRIVATE_MESSAGES,
  privateEvents,
} from "./demo-private-data";
import type { DemoFiling } from "./demo-rule-habits";
import type { DemoLogEntry } from "./demo-rules";
import { SHARED_FOLDERS, SHARED_MAILBOX, SHARED_MESSAGES } from "./demo-shared-data";
import { say } from "./demo-text";
import { WORK_RULES, WORK_RULE_LOG } from "./demo-work-rules";

/** Womit ein Konto der Demo beginnt. Ordner, Mails und Kontakte ändert die Demo an Ort und Stelle. */
export interface DemoAccount {
  account: Account;
  folders: FolderSummary[];
  messages: MessageSummary[];
  contacts: ContactDetail[];
  calendars: readonly CalendarSummary[];
  events: readonly EventSummary[];
  rules: readonly MailRule[];
  ruleLog: readonly DemoLogEntry[];
  filings: readonly DemoFiling[];
}

/** Arbeit: das ausführliche Konto; `busyDay` überlädt den heutigen Tag mit Terminen. */
export function workAccount(busyDay = false): DemoAccount {
  return {
    account: WORK_ACCOUNT,
    folders: copies(DEMO_FOLDERS),
    messages: [...DEMO_MESSAGES],
    contacts: copies(DEMO_CONTACTS),
    calendars: DEMO_CALENDARS,
    events: [...demoEvents(), ...(busyDay ? demoBusyDay() : [])],
    rules: WORK_RULES,
    ruleLog: WORK_RULE_LOG,
    filings: Array.from({ length: 2 }, () => ({
      address: say({ de: "buchhaltung@example.org", en: "billing@example.org" }),
      name: say({ de: "Buchhaltung", en: "Billing" }),
      folderId: "projects-id",
      unread: false,
    })),
  };
}

/** Das zweite, private Konto derselben Person. */
export function privateAccount(): DemoAccount {
  return {
    ...emptyAccount(PRIVATE_ACCOUNT),
    folders: copies(PRIVATE_FOLDERS),
    messages: [...PRIVATE_MESSAGES],
    contacts: copies(PRIVATE_CONTACTS),
    events: privateEvents(),
  };
}

/** Kommt mit „Microsoft-Konto“ dazu: ein Konto einer weiteren Organisation. */
export function clubAccount(): DemoAccount {
  return { ...emptyAccount(CLUB_ACCOUNT), messages: [...CLUB_MESSAGES] };
}

/** Google-Konto: Bis zum ersten Abruf ist es leer, Ordner und Mails bringt `DemoGmailBackend`. */
export function googleAccount(): DemoAccount {
  return { ...emptyAccount(GOOGLE_ACCOUNT), folders: [], calendars: [] };
}

/** Konto über IMAP: Es hat nur Mail, keine Kategorien und auf Wunsch einen lokalen Kalender. */
export function mailAccount(): DemoAccount {
  return mailOnly(PRIVATE_ACCOUNT, PRIVATE_MESSAGES);
}

/** Kommt über das Fenster für IMAP-Konten dazu; das erste bringt Mails mit. */
export function furtherMailAccount(
  email: string,
  displayName: string | null,
  first: boolean,
): DemoAccount {
  const account = { id: `demo-imap-${email}`, email, displayName };
  return mailOnly(account, first ? CLUB_MESSAGES : []);
}

function mailOnly(account: Account, messages: readonly MessageSummary[]): DemoAccount {
  return {
    ...emptyAccount(account),
    messages: messages.map((m) => ({ ...m, categories: [] })),
    calendars: [localCalendar(account.id)],
  };
}

/**
 * Geteiltes Postfach, das über das Konto `owner` läuft, mit dessen Kontakten
 * und Terminen. Eine andere Adresse als die der Beispieldaten ist noch leer.
 */
export function sharedMailbox(owner: DemoAccount, address = SHARED_MAILBOX.email): DemoAccount {
  const known = address === SHARED_MAILBOX.email;
  return {
    ...emptyAccount(
      known ? SHARED_MAILBOX : { id: `demo-geteilt-${address}`, email: address, displayName: null },
    ),
    folders: copies(SHARED_FOLDERS),
    messages: known ? [...SHARED_MESSAGES] : [],
    contacts: owner.contacts,
    calendars: owner.calendars,
    events: owner.events,
  };
}

function emptyAccount(account: Account): DemoAccount {
  return {
    account,
    folders: copies(PRIVATE_FOLDERS),
    messages: [],
    contacts: [],
    calendars: PRIVATE_CALENDARS,
    events: [],
    rules: [],
    ruleLog: [],
    filings: [],
  };
}

function copies<T extends object>(items: readonly T[]): T[] {
  return items.map((item) => ({ ...item }));
}

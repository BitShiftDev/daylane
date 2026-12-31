import type { Account } from "../features/account/account-api";
import type {
  CalendarSummary,
  EventDetail,
  EventSummary,
} from "../features/calendar/calendar-api";
import { ALEX, ANNA, JANA, MAREK, SOPHIE } from "./demo-people";
import { say } from "./demo-text";

/**
 * Erfundene Kalender und Termine für den Demo-Modus, rund um die laufende
 * Woche, damit die Wochenansicht beim Öffnen gefüllt ist.
 */

export const DEMO_CALENDARS: CalendarSummary[] = [
  {
    id: "cal-default",
    name: say({ de: "Kalender", en: "Calendar" }),
    color: "auto",
    hexColor: null,
    isDefault: true,
    canEdit: true,
    teamsMeetings: true,
    isLocal: false,
  },
  {
    id: "cal-birthdays",
    name: say({ de: "Geburtstage", en: "Birthdays" }),
    color: "lightOrange",
    hexColor: "#e07a1f",
    isDefault: false,
    canEdit: false,
    teamsMeetings: false,
    isLocal: false,
  },
  {
    id: "cal-holidays",
    name: say({ de: "Feiertage Deutschland", en: "Public holidays" }),
    color: "lightGreen",
    hexColor: null,
    isDefault: false,
    canEdit: false,
    teamsMeetings: false,
    isLocal: false,
  },
];

/** Kalender eines IMAP-Kontos, dessen Termine nur auf diesem Rechner liegen. */
export function localCalendar(accountId: string): CalendarSummary {
  return {
    id: `local-calendar:${accountId}`,
    name: say({ de: "Lokaler Kalender", en: "Local calendar" }),
    color: "lightTeal",
    hexColor: null,
    isDefault: true,
    canEdit: true,
    teamsMeetings: false,
    isLocal: true,
  };
}

/** Montag der laufenden Woche, 0 Uhr Ortszeit. */
export function monday(now: Date): Date {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  return d;
}

/** UTC-Zeit im Format des Kerns für Tag `day` (0 = Montag) um `hh:mm` Ortszeit. */
export function at(base: Date, day: number, hh: number, mm = 0): string {
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate() + day, hh, mm);
  return d.toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** Ganztägig: Mitternacht UTC des Tags `day` (0 = Montag). */
function allDay(base: Date, day: number): string {
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate() + day);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T00:00:00Z`;
}

export function event(partial: Partial<EventSummary> & Pick<EventSummary, "id" | "subject" | "start" | "end">): EventSummary {
  return {
    calendarId: "cal-default",
    isAllDay: false,
    location: null,
    showAs: "busy",
    responseStatus: "organizer",
    isCancelled: false,
    isRecurring: false,
    isOnlineMeeting: false,
    isOrganizer: true,
    isPrivate: false,
    isPending: false,
    ...partial,
  };
}

/** Termine von zwei Wochen vor bis drei Wochen nach der laufenden Woche. */
export function demoEvents(now = new Date()): EventSummary[] {
  const base = monday(now);
  const events: EventSummary[] = [];
  for (let week = -2; week <= 3; week++) {
    for (let day = 0; day < 5; day++) {
      const d = week * 7 + day;
      events.push(
        event({
          id: `standup-${d}`,
          subject: "Stand-up",
          start: at(base, d, 9, 15),
          end: at(base, d, 9, 30),
          isRecurring: true,
          isOnlineMeeting: true,
        }),
      );
    }
    events.push(
      event({
        id: `jana-${week}`,
        subject: say({ de: "1:1 mit Jana", en: "1:1 with Jenna" }),
        start: at(base, week * 7 + 3, 16),
        end: at(base, week * 7 + 3, 16, 30),
        isRecurring: true,
        responseStatus: "accepted",
        isOrganizer: false,
      }),
    );
  }
  events.push(
    event({
      id: "sprint",
      subject: say({ de: "Sprint-Planung", en: "Sprint planning" }),
      start: at(base, 0, 13),
      end: at(base, 0, 14, 30),
      location: say({ de: "Raum Rhein", en: "River room" }),
    }),
    event({
      id: "kunde",
      subject: say({ de: "Kundentermin", en: "Client meeting" }),
      start: at(base, 1, 11),
      end: at(base, 1, 12),
      location: say({ de: "Musterstraße 12, Köln", en: "12 Example Street" }),
      responseStatus: "accepted",
      isOrganizer: false,
    }),
    event({
      id: "projektplan",
      subject: say({ de: "Abstimmung Projektplan", en: "Project plan review" }),
      start: at(base, 2, 14),
      end: at(base, 2, 15),
      location: say({ de: "Online-Besprechung", en: "Online meeting" }),
      showAs: "tentative",
      responseStatus: "notResponded",
      isOrganizer: false,
      isOnlineMeeting: true,
    }),
    event({
      id: "review",
      subject: say({ de: "Architektur-Review", en: "Architecture review" }),
      start: at(base, 3, 10),
      end: at(base, 3, 12),
      responseStatus: "tentativelyAccepted",
      isOrganizer: false,
    }),
    event({
      id: "lunch",
      subject: "Lunch & Learn",
      start: at(base, 4, 12),
      end: at(base, 4, 13),
      isCancelled: true,
      isOrganizer: false,
      responseStatus: "accepted",
    }),
    event({
      id: "rueckblick",
      subject: say({ de: "Wochenrückblick", en: "Weekly review" }),
      start: at(base, 4, 15),
      end: at(base, 4, 16),
    }),
    event({
      id: "arzt",
      subject: say({ de: "Arzttermin", en: "Check-up" }),
      start: at(base, 1, 17, 30),
      end: at(base, 1, 18, 15),
      isPrivate: true,
    }),
    event({
      id: "offsite",
      subject: say({ de: "Team-Offsite", en: "Team offsite" }),
      start: allDay(base, 9),
      end: allDay(base, 11),
      isAllDay: true,
      showAs: "oof",
      location: say({ de: "Bonn", en: "Westhaven" }),
    }),
    event({
      id: "geburtstag-jana",
      calendarId: "cal-birthdays",
      subject: say({ de: "Geburtstag Jana Köhler", en: "Jenna Cole’s birthday" }),
      start: allDay(base, 5),
      end: allDay(base, 6),
      isAllDay: true,
      showAs: "free",
      isRecurring: true,
    }),
    event({
      id: "feiertag",
      calendarId: "cal-holidays",
      subject: say({ de: "Tag der Demo", en: "Demo Day" }),
      start: allDay(base, 16),
      end: allDay(base, 17),
      isAllDay: true,
      showAs: "free",
    }),
  );
  return events;
}

/**
 * Ein überladener heutiger Tag (`?demo=voller-tag`): viele gleichzeitige und
 * sehr kurze Termine, früh, spät und über Mitternacht.
 */
export function demoBusyDay(now = new Date()): EventSummary[] {
  const day = (now.getDay() + 6) % 7;
  const base = monday(now);
  const busy: [string, number, number, number, number][] = [
    [say({ de: "Frühschicht übergeben", en: "Early shift handover" }), 5, 45, 6, 15],
    [say({ de: "Workshop Migration", en: "Migration workshop" }), 9, 0, 12, 30],
    [say({ de: "Kurze Rückfrage", en: "Quick question" }), 9, 30, 9, 40],
    [say({ de: "Bewerbungsgespräch", en: "Job interview" }), 9, 30, 10, 30],
    [say({ de: "Budgetrunde", en: "Budget round" }), 10, 0, 11, 30],
    [say({
      de: "Lieferantengespräch mit sehr langem Titel zum Rahmenvertrag",
      en: "Supplier meeting with a very long title about the framework agreement",
    }), 10, 15, 11, 0],
    [say({ de: "Presseanfrage", en: "Press enquiry" }), 10, 30, 10, 45],
    [say({ de: "Sicherheitsfreigabe", en: "Security sign-off" }), 10, 30, 12, 0],
    [say({ de: "Mittagessen", en: "Lunch" }), 12, 30, 13, 15],
    [say({ de: "Anruf Steuerbüro", en: "Call the tax office" }), 13, 15, 13, 30],
    [say({ de: "Anruf Vermieter", en: "Call the landlord" }), 13, 30, 13, 45],
    [say({ de: "Elternabend", en: "Parents’ evening" }), 19, 30, 21, 0],
    [say({ de: "Wartungsfenster", en: "Maintenance window" }), 22, 30, 26, 0],
  ];
  return [
    ...busy.map(([subject, h1, m1, h2, m2], i) =>
      event({ id: `voll-${i}`, subject, start: at(base, day, h1, m1), end: at(base, day, h2, m2) }),
    ),
    ...say({
      de: ["Messe Köln", "Urlaub Sophie", "Rufbereitschaft"],
      en: ["Trade fair", "Sophie on holiday", "On call"],
    }).map((subject, i) =>
      event({
        id: `voll-ganztags-${i}`,
        subject,
        start: allDay(base, day - i),
        end: allDay(base, day + 1 + i),
        isAllDay: true,
      }),
    ),
  ];
}

const PROJEKTPLAN_BODY = `${say({
  de: `<p>Hallo zusammen,</p>
<p>lasst uns den Entwurf für den Projektplan Q1 durchgehen:</p>
<ul><li>Meilensteine</li><li>Budget</li><li>Risiken</li></ul>
<p><a href="https://teams.example.org/l/meetup/demo">Besprechung beitreten</a></p>
<p>Viele Grüße<br>Jana</p>`,
  en: `<p>Hello everyone,</p>
<p>let’s go through the draft of the Q1 project plan:</p>
<ul><li>Milestones</li><li>Budget</li><li>Risks</li></ul>
<p><a href="https://teams.example.org/l/meetup/demo">Join the meeting</a></p>
<p>Best wishes<br>Jenna</p>`,
})}
<img src="https://tracker.example.org/pixel.gif" width="1" height="1">`;

/** Details je Termin; fehlt ein Eintrag, gibt es nur den Organisator. */
export const DEMO_EVENT_DETAILS: Record<string, EventDetail> = {
  projektplan: {
    organizer: JANA,
    attendees: [
      { ...JANA, kind: "required", response: "organizer" },
      { ...MAREK, kind: "required", response: "accepted" },
      { ...SOPHIE, kind: "optional", response: "tentativelyAccepted" },
      { ...ALEX, kind: "required", response: "none" },
      { name: say({ de: "Raum Rhein", en: "River room" }), address: say({ de: "raum.rhein@example.org", en: "river.room@example.org" }), kind: "resource", response: "accepted" },
    ],
    body: { contentType: "html", content: PROJEKTPLAN_BODY },
    ownHtml: null,
    joinUrl: "https://teams.example.org/l/meetup/demo",
    categories: [],
    responseRequested: true,
    reminderMinutes: 15,
  },
  sprint: {
    organizer: ALEX,
    attendees: [
      { ...MAREK, kind: "required", response: "accepted" },
      { ...SOPHIE, kind: "required", response: "accepted" },
      { ...ANNA, kind: "optional", response: "none" },
    ],
    body: null,
    ownHtml: null,
    joinUrl: null,
    categories: [],
    responseRequested: true,
    reminderMinutes: 15,
  },
  review: {
    organizer: MAREK,
    attendees: [
      { ...ALEX, kind: "required", response: "tentativelyAccepted" },
      { ...SOPHIE, kind: "required", response: "accepted" },
    ],
    body: { contentType: "text", content: say({
      de: "Bitte die Diagramme aus dem Wiki vorher ansehen.",
      en: "Please look at the diagrams in the wiki beforehand.",
    }) },
    ownHtml: null,
    joinUrl: null,
    categories: [],
    responseRequested: true,
    reminderMinutes: 60,
  },
};

/** `account` hat die Termine angelegt, zu denen es keinen Eintrag gibt. */
export function demoEventDetail(id: string, account: Account): EventDetail {
  return (
    DEMO_EVENT_DETAILS[id] ?? {
      organizer: { name: account.displayName, address: account.email },
      attendees: id.startsWith("jana-")
        ? [{ ...JANA, kind: "required", response: "accepted" }]
        : [],
      body: null,
      ownHtml: null,
      joinUrl: null,
      categories: [],
      responseRequested: false,
      reminderMinutes: id.startsWith("standup") ? null : 15,
    }
  );
}

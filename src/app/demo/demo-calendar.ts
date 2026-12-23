import type { Account } from "../features/account/account-api";
import type {
  CalendarSummary,
  EventDetail,
  EventSummary,
} from "../features/calendar/calendar-api";

/**
 * Erfundene Kalender und Termine für den Demo-Modus, rund um die laufende
 * Woche, damit die Wochenansicht beim Öffnen gefüllt ist.
 */

export const DEMO_CALENDARS: CalendarSummary[] = [
  {
    id: "cal-default",
    name: "Kalender",
    color: "auto",
    hexColor: null,
    isDefault: true,
    canEdit: true,
    teamsMeetings: true,
  },
  {
    id: "cal-birthdays",
    name: "Geburtstage",
    color: "lightOrange",
    hexColor: "#e07a1f",
    isDefault: false,
    canEdit: false,
    teamsMeetings: false,
  },
  {
    id: "cal-holidays",
    name: "Feiertage Deutschland",
    color: "lightGreen",
    hexColor: null,
    isDefault: false,
    canEdit: false,
    teamsMeetings: false,
  },
];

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
        subject: "1:1 mit Jana",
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
      subject: "Sprint-Planung",
      start: at(base, 0, 13),
      end: at(base, 0, 14, 30),
      location: "Raum Rhein",
    }),
    event({
      id: "kunde",
      subject: "Kundentermin",
      start: at(base, 1, 11),
      end: at(base, 1, 12),
      location: "Musterstraße 12, Köln",
      responseStatus: "accepted",
      isOrganizer: false,
    }),
    event({
      id: "projektplan",
      subject: "Abstimmung Projektplan",
      start: at(base, 2, 14),
      end: at(base, 2, 15),
      location: "Online-Besprechung",
      showAs: "tentative",
      responseStatus: "notResponded",
      isOrganizer: false,
      isOnlineMeeting: true,
    }),
    event({
      id: "review",
      subject: "Architektur-Review",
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
      subject: "Wochenrückblick",
      start: at(base, 4, 15),
      end: at(base, 4, 16),
    }),
    event({
      id: "arzt",
      subject: "Arzttermin",
      start: at(base, 1, 17, 30),
      end: at(base, 1, 18, 15),
      isPrivate: true,
    }),
    event({
      id: "offsite",
      subject: "Team-Offsite",
      start: allDay(base, 9),
      end: allDay(base, 11),
      isAllDay: true,
      showAs: "oof",
      location: "Bonn",
    }),
    event({
      id: "geburtstag-jana",
      calendarId: "cal-birthdays",
      subject: "Geburtstag Jana Köhler",
      start: allDay(base, 5),
      end: allDay(base, 6),
      isAllDay: true,
      showAs: "free",
      isRecurring: true,
    }),
    event({
      id: "feiertag",
      calendarId: "cal-holidays",
      subject: "Tag der Demo",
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
    ["Frühschicht übergeben", 5, 45, 6, 15],
    ["Workshop Migration", 9, 0, 12, 30],
    ["Kurze Rückfrage", 9, 30, 9, 40],
    ["Bewerbungsgespräch", 9, 30, 10, 30],
    ["Budgetrunde", 10, 0, 11, 30],
    ["Lieferantengespräch mit sehr langem Titel zum Rahmenvertrag", 10, 15, 11, 0],
    ["Presseanfrage", 10, 30, 10, 45],
    ["Sicherheitsfreigabe", 10, 30, 12, 0],
    ["Mittagessen", 12, 30, 13, 15],
    ["Anruf Steuerbüro", 13, 15, 13, 30],
    ["Anruf Vermieter", 13, 30, 13, 45],
    ["Elternabend", 19, 30, 21, 0],
    ["Wartungsfenster", 22, 30, 26, 0],
  ];
  return [
    ...busy.map(([subject, h1, m1, h2, m2], i) =>
      event({ id: `voll-${i}`, subject, start: at(base, day, h1, m1), end: at(base, day, h2, m2) }),
    ),
    ...["Messe Köln", "Urlaub Sophie", "Rufbereitschaft"].map((subject, i) =>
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

const PROJEKTPLAN_BODY = `<p>Hallo zusammen,</p>
<p>lasst uns den Entwurf für den Projektplan Q1 durchgehen:</p>
<ul><li>Meilensteine</li><li>Budget</li><li>Risiken</li></ul>
<p><a href="https://teams.example.org/l/meetup/demo">Besprechung beitreten</a></p>
<p>Viele Grüße<br>Jana</p>
<img src="https://tracker.example.org/pixel.gif" width="1" height="1">`;

/** Details je Termin; fehlt ein Eintrag, gibt es nur den Organisator. */
export const DEMO_EVENT_DETAILS: Record<string, EventDetail> = {
  projektplan: {
    organizer: { name: "Jana Köhler", address: "jana.koehler@example.org" },
    attendees: [
      { name: "Jana Köhler", address: "jana.koehler@example.org", kind: "required", response: "organizer" },
      { name: "Marek Nowak", address: "marek.nowak@example.org", kind: "required", response: "accepted" },
      { name: "Sophie Wagner", address: "sophie.wagner@example.org", kind: "optional", response: "tentativelyAccepted" },
      { name: "Alex Neumann", address: "alex.neumann@example.org", kind: "required", response: "none" },
      { name: "Raum Rhein", address: "raum.rhein@example.org", kind: "resource", response: "accepted" },
    ],
    body: { contentType: "html", content: PROJEKTPLAN_BODY },
    ownHtml: null,
    joinUrl: "https://teams.example.org/l/meetup/demo",
    categories: [],
    responseRequested: true,
    reminderMinutes: 15,
  },
  sprint: {
    organizer: { name: "Alex Neumann", address: "alex.neumann@example.org" },
    attendees: [
      { name: "Marek Nowak", address: "marek.nowak@example.org", kind: "required", response: "accepted" },
      { name: "Sophie Wagner", address: "sophie.wagner@example.org", kind: "required", response: "accepted" },
      { name: "Anna Berger", address: "anna.berger@example.org", kind: "optional", response: "none" },
    ],
    body: null,
    ownHtml: null,
    joinUrl: null,
    categories: [],
    responseRequested: true,
    reminderMinutes: 15,
  },
  review: {
    organizer: { name: "Marek Nowak", address: "marek.nowak@example.org" },
    attendees: [
      { name: "Alex Neumann", address: "alex.neumann@example.org", kind: "required", response: "tentativelyAccepted" },
      { name: "Sophie Wagner", address: "sophie.wagner@example.org", kind: "required", response: "accepted" },
    ],
    body: { contentType: "text", content: "Bitte die Diagramme aus dem Wiki vorher ansehen." },
    ownHtml: null,
    joinUrl: null,
    categories: [],
    responseRequested: true,
    reminderMinutes: 60,
  },
};

const JANA = { name: "Jana Köhler", address: "jana.koehler@example.org" };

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

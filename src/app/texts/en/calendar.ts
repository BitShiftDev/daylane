import type { CalendarTexts, SeriesWords } from "../de/calendar";
import { plural } from "../format";

/** `1st`, `2nd`, `3rd`, `4th`. */
function ordinal(n: number): string {
  return plural(n, { one: `${n}st`, two: `${n}nd`, few: `${n}rd`, other: `${n}th` }, "ordinal");
}

/** Etwa „Every 2 weeks on Monday and Wednesday, 10 occurrences“. */
function describeSeries(s: SeriesWords): string {
  const n = s.interval;
  const rhythm = {
    daily: plural(n, { one: "Every day", other: `Every ${n} days` }),
    weekly: plural(n, { one: "Every week", other: `Every ${n} weeks` }),
    monthly: plural(n, { one: "Every month", other: `Every ${n} months` }),
    yearly: plural(n, { one: "Every year", other: `Every ${n} years` }),
  }[s.kind];
  const on = s.weekdays ?? s.date ?? (s.dayOfMonth === null ? null : `the ${ordinal(s.dayOfMonth)}`);
  const text = on === null ? rhythm : `${rhythm} on ${on}`;
  if (s.count !== null) {
    return plural(s.count, { one: `${text}, 1 occurrence`, other: `${text}, ${s.count} occurrences` });
  }
  return s.until === null ? text : `${text}, until ${s.until}`;
}

export const calendar: CalendarTexts = {
  newEvent: "New event",
  today: "Today",
  previous: "Back",
  next: "Forward",
  views: { day: "Day", week: "Week", month: "Month" },
  viewSwitch: "View",
  sideWidth: "Width of the calendar column",
  previousMonth: "Previous month",
  nextMonth: "Next month",
  calendars: "My calendars",
  noCalendars: "No calendars synced yet.",
  outsideSync:
    "Events are synced from three months back to twelve months ahead. Outside that range, they’re missing here.",

  outsideLocal: "Series only show events from the past and the next five years here.",

  cancelledTitle: (title) => `Cancelled: ${title}`,
  allDay: "All day",
  severalDays: "Several days",
  timeRange: (from, to) => `${from}–${to}`,

  responses: {
    accepted: "Accepted",
    tentative: "Tentative",
    declined: "Declined",
    organizer: "Organiser",
    none: "No response",
  },
  optional: (response) => `${response} · optional`,

  scope: {
    occurrence: "Only this event",
    occurrenceOnly: "Only this event",
    series: "Whole series",
  },

  detail: {
    cancelled: "Cancelled",
    pending: "Invitation · Awaiting your response",
    time: "Time",
    location: "Location",
    series: "Series",
    partOfSeries: "Part of a series",
    calendar: "Calendar",
    private: "Private",
    reminder: "Reminder",
    reminderAt: (when) => `Reminder: ${when}`,
    description: "Description",
    imagesBlocked: "External images were blocked.",
    people: (n) => `Attendees (${n})`,
    rooms: (names) => `Rooms: ${names}`,
    join: "Join meeting",
    joinLinkComing: "The link to join will appear shortly.",
    gone: "This event no longer exists.",

    respond: "Respond to the invitation",
    accept: "Accept",
    tentative: "Tentative",
    decline: "Decline",
    response: "Response",
    appliesTo: "Applies to",
    comment: "Comment (optional)",
    sendResponse: (organizer) => `Send response to ${organizer ?? "the organiser"}`,

    editWhat: "Edit what?",
    editQuestion: "Edit this event or the whole series?",
    deleteQuestion: "Delete this event?",
    deleteSeriesQuestion: "Delete this event or the whole series?",
    deleteNotifies: "The attendees will be told that it’s cancelled.",
  },

  form: {
    editTitle: "Edit event",
    editSeriesTitle: "Edit series",
    seriesNote:
      "The change applies to every event in the series. You can change the start time and duration, but not the day.",
    title: "Title",
    calendar: "Calendar",
    allDay: "All day",
    start: "Start",
    end: "End",
    startTime: "Start time",
    endTime: "End time",
    location: "Location",
    teams: "Teams meeting",
    teamsStays: "The meeting stays online. You can only turn that off in Outlook.",
    teamsSeriesOnly: "This is only possible for the whole series.",
    teamsLinkLater: "The link to join will appear once you’ve saved the event.",
    attendees: "Attendees",
    attendeesHint: "Separate with commas",
    optional: "Optional",
    showAs: "Show as",
    reminder: "Reminder",
    private: "Private",
    description: "Description",
    sendsInvitation: "The attendees will receive an invitation.",
    sendsUpdate: "The attendees will be told about the change.",

    timeMissing: "Please enter a complete date and time.",
    endBeforeStart: "The end is before the start.",
    wholeNumber: (max) => `Please enter a whole number from 1 to ${max}.`,
    seriesTooShort: "The series ends before its first event.",
    untilMissing: "Please enter the last day of the series.",
  },

  showAs: {
    busy: "Busy",
    tentative: "Tentative",
    free: "Free",
    oof: "Out of office",
    workingElsewhere: "Working elsewhere",
  },

  series: {
    repeat: "Repeat",
    none: "Never",
    daily: "Daily",
    weekly: "Weekly",
    monthly: (day) => (day === null ? "Monthly" : `Monthly on the ${ordinal(day)}`),
    yearly: (date) => (date === null ? "Yearly" : `Yearly on ${date}`),

    interval: "Interval",
    every: "every",
    units: {
      daily: (n) => plural(n, { one: "day", other: "days" }),
      weekly: (n) => plural(n, { one: "week", other: "weeks" }),
      monthly: (n) => plural(n, { one: "month", other: "months" }),
      yearly: (n) => plural(n, { one: "year", other: "years" }),
    },
    weekdays: "Days of the week",
    firstDay: "Day of the first event",

    end: "Series ends",
    ends: { never: "Never", until: "On a date", count: "After a number" },
    lastDay: "Last day of the series",
    count: "Number of occurrences",

    describe: describeSeries,
  },

  times: {
    title: "Attendees’ availability",
    loading: "Loading availability…",
    you: "You",
    onlyThisOne: "Only this event was checked, not the whole series.",
    better: "Better times:",
    noneFits: "There’s no time in the next few days that suits everyone.",

    states: {
      free: "free",
      tentative: "tentative",
      busy: "busy",
      oof: "out of office",
      unknown: "may be busy",
      hidden: "availability not visible",
    },
    during: (state, time) => `${state} ${time}`,
    allDay: (state) => `${state} all day`,
    until: (state, until) => `${state} until ${until}`,

    everyone: "Everyone is available.",
    everyoneVisible: "Everyone whose availability is visible is free.",
    hiddenOne: "The provider doesn’t show this person’s availability.",
    hiddenAll: "The provider doesn’t show the attendees’ availability.",
    cannot: {
      you: "You’re not available.",
      one: (name) => `${name} isn’t available.`,
      two: (first, second) => `${first} and ${second} aren’t available.`,
      many: (n) => `${n} people aren’t available.`,
    },
    maybeNot: {
      you: "You may not be available.",
      one: (name) => `${name} may not be available.`,
      two: (first, second) => `${first} and ${second} may not be available.`,
      many: (n) => `${n} people may not be available.`,
    },
  },

  move: {
    move: { title: "Move event?", confirm: "Move" },
    extend: { title: "Extend event?", confirm: "Extend" },
    shorten: { title: "Shorten event?", confirm: "Shorten" },
    before: "Before",
    after: "New",
    invited: (names, n) =>
      plural(n, {
        one: `Invited: ${names}. They’ll be told about the new time.`,
        other: `Invited: ${names}. They’ll all be told about the new time.`,
      }),
    rooms: (names) => `Booked: ${names}. A new request will be sent.`,
    others: (n) => plural(n, { one: "1 other", other: `${n} others` }),
    unknownPerson: "Unknown",
    onlyThisOne: "This only applies to this event, not to the whole series.",
    moved: (title, when) => `“${title}”: now ${when}`,
    movedOccurrence: (title, when) => `“${title}” (only this event): now ${when}`,
  },
};

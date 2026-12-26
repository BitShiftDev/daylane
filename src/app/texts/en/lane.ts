import type { LaneTexts } from "../de/lane";
import { formatClock, plural } from "../format";

export const lane: LaneTexts = {
  arrived: {
    title: "Arrived",
    openedActions: "Actions for the open message",
    selectionActions: "Actions for the selection",
    selected: (n) => plural(n, { one: "1 message selected", other: `${n} messages selected` }),

    people: "From people",
    automatic: "Automated",
    noPeople: "No one is waiting for you here.",
    noAutomatic: "No automated messages.",
    allDone: (n) => `Mark all ${n} as done`,

    flagged: "Flagged",
    pick: (subject) => `Select: ${subject}`,
    done: (subject) => `Done: ${subject}`,
    senderToPeople: "Move sender to “From people”",
    senderToAutomatic: "Move sender to “Automated”",
    toPeople: (sender) => `Move to “From people”: ${sender}`,
    toAutomatic: (sender) => `Move to “Automated”: ${sender}`,

    empty: "All done",
    emptyHint:
      "New messages appear here automatically. Older ones are still in the inbox under “Folders”.",
    allPlanned: "Everything has its slot",
    allPlannedHint: (n) =>
      plural(n, {
        one: "1 message is on your timeline. Anything new appears here automatically.",
        other: `${n} messages are on your timeline. Anything new appears here automatically.`,
      }),
    loading: "Refreshing messages…",

    doneFolder: "Folder for done messages",
    chooseDoneFolder: "Choose the folder for done messages",
    noArchive: (account) =>
      `${account ?? "Your mailbox"} has no archive folder. Where should done messages go?`,
    alwaysHere: "Always here",

    replySent: "Reply sent, message marked as done",
  },

  actions: {
    done: "Done",
    doneHint: "Done: move to the archive",
    moveHint: "Move",
    makeRule: "Make a rule from this…",
  },

  reader: {
    label: "Open message",
    goneFromInbox: "This message is no longer in the inbox.",
    goneFromFolder: "This message is no longer in this folder.",
  },

  plan: {
    question: "When will you deal with this?",
    planned: "Scheduled",
    plannedAt: (when) => `Its slot is ${when}.`,
    back: "Back to “Arrived”",
    moveTo: "Move to",
    slot: (context, length) => `${context}, ${length} free`,
    noSlots: (from, to) =>
      `Nothing is free between ${formatClock(from * 60)} and ${formatClock(to * 60)} in the next few days.`,
    failed: "The calendar could not be read.",
    loading: "Reading calendar…",
    otherTime: "Another time",
    submit: "Schedule",
    duration: (hours, minutes) =>
      minutes === 0 ? `${hours} hr` : hours === 0 ? `${minutes} min` : `${hours} hr ${minutes} min`,

    put: (subject, when) => `“${subject}” has a slot ${when}`,
    putBack: (subject) => `“${subject}” is back in “Arrived”`,
  },

  slots: {
    now: "right now",
    beforeFirst: "before your first event",
    wholeDay: "the day is still free",
    after: (title) => `after “${title}”`,
    afterElsewhere: (account) => `after an event in ${account}`,
    afterMail: (sender) => `after the message from ${sender}`,
  },
  freeTimes: (times) =>
    `I’m available ${times.map(({ day, time }) => `on ${day} at ${time}`).join(" or ")}.`,

  slips: {
    title: "Scheduled messages",
    label: (sender, subject, time) => `Message from ${sender}: ${subject}, scheduled for ${time}`,
    dueLabel: (sender, subject, time) =>
      `Message from ${sender}: ${subject}, scheduled for ${time}, due`,
  },

  calendar: {
    range: "Time range",
    aside: "Date and calendars",
    openDay: "Open this day",
    dayOfMonth: (day) => `${day}`,
    openWeekday: (weekday, day, date) => `${weekday} ${day}, open ${date}`,
    todayLabel: (date) => `${date}, today`,
    monthHint: "Click a day to open its timeline.",
    createHint: "Drag across a free stretch of the timeline to create an event there.",
    timeZone: (zone) => `Times in ${zone}.`,

    openMonthDay: (date, planned) => `${date}, ${planned}, open`,
    planned: (events, mails) => {
      const counted = [
        plural(events, { one: "1 event", other: `${events} events` }),
        plural(mails, { one: "1 scheduled message", other: `${mails} scheduled messages` }),
      ];
      return counted.filter((_, i) => [events, mails][i] > 0).join(", ") || "nothing planned";
    },
    more: (n) => `+${n} more`,
    moreOn: (n, date) => `${n} more on ${date}`,
  },

  people: {
    title: "People",
    filter: "Filter",
    filterLabel: "Filter people",
  },

  person: {
    open: "Open",
    nothingOpen: "Nothing is waiting for you here.",
    upcoming: "Coming up",
    past: "Earlier",
    nothingPast: "No messages or events yet.",
    contact: "Contact details",
    createContact: "Create contact",
    planned: (when) => `Has a slot ${when}`,
    unplanned: "No slot yet",
  },

  intro: {
    title: "How Daylane works",
    day: "Your day runs along the top.",
    dayText: "Events and scheduled messages share the same timeline.",
    dayTextMailOnly: "Messages you schedule sit on this timeline.",
    open: "Below it is whatever’s still open.",
    openText:
      " marks a message as done. While you’re reading one, free slots are offered where you can put it.",
    rest: "Search finds everything else.",
    restText: "opens folders, people, messages and commands.",
    understood: "Got it",
  },
};

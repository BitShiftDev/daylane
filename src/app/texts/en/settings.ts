import type { SettingsTexts } from "../de/settings";
import { dateFormat, plural } from "../format";

export const settings: SettingsTexts = {
  title: "Settings",
  nav: "Settings sections",
  sections: {
    accounts: "Accounts",
    general: "General",
    colors: "Colours",
    mail: "Mail",
    absence: "Automatic replies",
    rules: "Rules",
    calendar: "Calendar",
    notifications: "Notifications",
    background: "Background",
  },
  mailboxesElsewhere: "For shared mailboxes, you set this under “Accounts”.",

  technical: {
    title: "Technical details",
    clientId: "Client ID",
    notSetUp: "not set up",
    tenant: "Tenant",
    people: "Suggestions from the provider",
    peopleOn: "On (People.Read)",
    peopleOff: "Off",
    configFile: "Sign-in file",
    settingsFile: "Settings file",
    hint: {
      before: "The client ID, tenant and suggestions from the provider (",
      after:
        ") are set in the sign-in file and take effect after a restart. For the suggestions, you then need to sign in again.",
    },
  },

  general: {
    language: "Language",
    displayLanguage: "Display language",
    systemLanguage: "Same as system",
    languageHint:
      "Applies to all accounts on this computer. When you change it, Daylane reloads its window; a message you have started will be in your drafts.",
    languageBlocked:
      "A sign-in or consent is still waiting in your browser. Complete or cancel it, then you can change the language.",
    look: "Appearance",
    layout: "Layout",
    layouts: {
      lane: "Timeline",
      laneHint: "Your day runs along the top, with everything that’s open below it.",
      classic: "Classic",
      classicHint: "Folders, message list and reading pane side by side.",
    },
    layoutHint: "Both show the same messages, events and contacts. The change applies immediately.",
    theme: "Theme",
    themes: { system: "Same as system", light: "Light", dark: "Dark" },
    mascot: "Show Dayli",
    mascotHint: "The mascot appears in empty areas, in the introduction and on the sign-in page.",
    start: "Startup",
    startArea: "Open at startup",
    lastArea: "Last used area",
  },

  colors: {
    editFor: "Edit colours for",
    light: "Light",
    dark: "Dark",
    resetLight: "Reset light colours",
    resetDark: "Reset dark colours",
    hint: "Your own colours apply to the timeline and the classic layout.",
    nowLight: "Daylane is using the light theme right now, so you only see these colours in the example.",
    nowDark: "Daylane is using the dark theme right now, so you only see these colours in the example.",

    sample: {
      inbox: "Inbox",
      drafts: "Drafts",
      sender: "Anna Baker",
      text: { before: "The draft is ready, see ", link: "project plan", after: "." },
      reply: "Reply",
      archive: "Archive",
    },

    main: "Main colours",
    more: "More colours",
    groups: {
      surfaces: "Surfaces and secondary text",
      messages: "Messages",
      calendar: "Calendar",
    },
    roles: {
      bg: "Background",
      ground: "Frame",
      text: "Text",
      accent: "Accent",
      "accent-fg": "Text on accent",
      "selected-bg": "Selection",
      "selected-fg": "Text in the selection",
      surface: "Buttons and cards",
      line: "Lines",
      muted: "Secondary text",
      "error-bg": "Error",
      "error-fg": "Error text",
      "warning-bg": "Warning",
      "warning-fg": "Warning text",
      notice: "Dot for new items",
      now: "Now",
      "now-fg": "Text on now",
      slip: "Notes",
      "slip-line": "Note border",
    },
    roleHints: {
      bg: "Behind lists, messages and forms",
      ground: "Sidebar and folders in the classic layout",
      accent: "Important buttons, links and events in the timeline",
      "selected-bg": "Selected rows, and events in the classic calendar",
      notice: "On the account switcher, when another account has new mail",
      now: "Line for the current time and today’s date",
      slip: "Scheduled messages and free events in the timeline",
    },
    sky: "Timeline sky",

    invalid: "That isn’t a colour. Write it as # followed by six digits, such as #35245c.",
    restore: "Restore default",
    restoreRole: (role) => `${role}: restore default`,
    picker: (role) => `${role}, colour picker`,

    lowContrast: (minimum) => `Hard to read (a contrast of at least ${minimum}:1 is good):`,
    contrast: (text, surface, ratio) => `“${text}” on “${surface}”: ${ratio}:1`,
    useDefault: "Default",
    useDefaultFor: (text, surface) => `Default for “${text}” on “${surface}”`,
  },

  mail: {
    reading: "Reading",
    threaded: "Group the message list by conversation",
    markRead: "Mark unread messages as read when opened",
    markReadHint: "Otherwise a message stays unread until you mark it with “Read”.",
    sending: "Sending",
    sendDelay: "Undo period after “Send”",
    sendDelayHint: "During this time, “Undo” brings the message back into the form.",
    noSendDelay: "None, send immediately",
    seconds: (n) => plural(n, { one: "1 second", other: `${n} seconds` }),
  },

  signatures: {
    title: "Signatures",
    hint: "You can use every signature with all accounts.",
    empty: (address) =>
      `No signature yet. The first one appears right away below new messages, replies and forwarded messages${address ? ` from ${address}` : ""}.`,
    add: "New signature",
    name: "Name",
    text: "Signature text",
    textHint:
      "You can still change it below the message. Shift+Enter starts a new line without spacing.",
    delete: (name) => `Delete “${name}”`,
    deleteQuestion: (name) => `Delete the signature “${name}”?`,
    deleteDefault: (accounts) =>
      `It is the default for ${accounts}. After that, “None” applies there.`,
    signedOut: (n) =>
      plural(n, { one: "one signed-out account", other: `${n} signed-out accounts` }),

    defaults: "Default signatures",
    defaultsOwner: (address) =>
      `The defaults apply to ${address}. You can choose another account at the top of the window.`,
    newMail: "New messages",
    replies: "Replies and forwarded messages",
    none: "None",

    movedName: "Signature",
  },

  absenceOwner: (address) =>
    `The automatic reply applies to ${address}. You can choose another account at the top of the window.`,
  rulesOwner: (address) =>
    `The rules apply to ${address}. You can choose another account at the top of the window.`,

  calendar: {
    view: "View",
    firstDay: "Week starts on",
    dayStart: "Show day and week views from",
    clock: (time) => dateFormat({ timeStyle: "short" }).format(time),
    reminders: "Reminders",
    reminder: "Reminder for new events",
    allDayReminder: "Reminder for new all-day events",
  },

  notifications: {
    newMail: "Notify me of new messages in the inbox",
    newMailHint:
      "Only while the window is not in the foreground; four or more messages are combined into one notification.",
    reminders: "Remind me about events",
  },

  background: {
    sync: "Sync",
    syncInterval: "Check for new mail",
    syncIntervalHint:
      "This also sends pending messages and changes. Daylane syncs additional calendars and the contacts less often.",
    everyMinutes: (n) => plural(n, { one: "Every minute", other: `Every ${n} minutes` }),
    everyHour: "Every hour",
    closing: "Closing and quitting",
    keepRunning: "Keep running when the window is closed",
    keepRunningHint:
      "Daylane then keeps checking for mail and reminding you about events. Starting it again or clicking a notification brings the window back.",
    quitHint: "Quit completely, including in the background",
    quit: "Quit Daylane",
  },
};

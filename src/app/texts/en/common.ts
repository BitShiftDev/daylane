import type { CommonTexts } from "../de/common";
import { plural } from "../format";

export const common: CommonTexts = {
  back: "Back",
  cancel: "Cancel",
  close: "Close",
  closeDetails: "Close details",
  confirmDelete: "Confirm deletion",
  delete: "Delete",
  discard: "Discard",
  dismiss: "Dismiss message",
  edit: "Edit",
  loading: "Loading…",
  retry: "Try again",
  save: "Save",
  saving: "Saving…",
  signInAgain: "Sign in again",
  showMore: "Show more",
  undo: "Undo",

  sync: "Sync",
  syncing: "Syncing…",
  syncingChange: "Syncing with Microsoft…",

  allAccounts: "All accounts",
  account: (address) => `Account ${address}`,

  quoted: (name) => `“${name}”`,

  noSubject: "(no subject)",
  untitled: "(No title)",
  unnamed: "(No name)",

  bytes: (n) => plural(n, { one: "1 byte", other: `${n} bytes` }),

  dateField: "Date",
  timeField: "Time",
  today: "Today",
  tomorrow: "Tomorrow",
  moments: {
    today: (time) => `today at ${time}`,
    tomorrow: (time) => `tomorrow at ${time}`,
    day: (day, time) => `on ${day} at ${time}`,
  },

  reminder: {
    none: "None",
    atStart: "At the start",
    minutes: (n) => plural(n, { one: "1 minute before", other: `${n} minutes before` }),
    hours: (n) => plural(n, { one: "1 hour before", other: `${n} hours before` }),
    days: (n) => plural(n, { one: "1 day before", other: `${n} days before` }),
    weeks: (n) => plural(n, { one: "1 week before", other: `${n} weeks before` }),
  },

  unsaved: {
    title: "Discard your changes?",
    note: (what, several) => `${what} ${several ? "haven’t" : "hasn’t"} been saved yet.`,
    event: "The event",
    contact: "The contact",
    mail: "The message",
    rule: "The rule",
    autoReply: "The automatic reply",
    keep: "Keep editing",
  },

  errors: {
    signedOut: "Not signed in",
    reauthRequired: "Your sign-in has expired. Please sign in again.",
    network: (reason) => `No connection to Microsoft: ${reason}`,
  },
};

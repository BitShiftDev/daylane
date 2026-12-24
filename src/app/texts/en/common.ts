import type { CommonTexts } from "../de/common";
import { plural } from "../format";

export const common: CommonTexts = {
  cancel: "Cancel",
  close: "Close",
  discard: "Discard",
  dismiss: "Dismiss message",
  retry: "Try again",
  signInAgain: "Sign in again",
  undo: "Undo",

  allAccounts: "All accounts",
  account: (address) => `Account ${address}`,

  noSubject: "(no subject)",
  untitled: "(No title)",
  unnamed: "(No name)",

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
    note: (what) => `${what} hasn’t been saved yet.`,
    event: "The event",
    contact: "The contact",
    keep: "Keep editing",
  },

  errors: {
    signedOut: "Not signed in",
    reauthRequired: "Your sign-in has expired. Please sign in again.",
    network: (reason) => `No connection to Microsoft: ${reason}`,
  },
};

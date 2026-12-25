import type { AccountsTexts } from "../de/accounts";

export const accounts: AccountsTexts = {
  sharedMailbox: "Shared mailbox",

  problems: {
    reauthRequired: "Sign-in expired",
    consentRequired: "Consent missing",
    noAccess: "No longer accessible",
  },

  switcher: {
    label: "Switch account",
    showing: (address) => `Switch account, showing ${address}`,
    showingAll: "Switch account, showing all accounts",
    withNews: (label) => `${label}. There’s something new in another account`,
    unreadAfter: " unread",
    shown: "currently shown",
    manage: "Manage accounts",
  },

  ownRegistration: "Own app registration",
  addTitle: "Another account",
  addHint:
    "Personal, school or work, even from different organisations. Each account keeps its own messages, events, contacts and rules.",
  add: "Add account",

  signOut: {
    button: "Sign out",
    confirm: "Confirm signing out",
    removes: (address) =>
      `Signing out removes ${address ?? "the account"} and all of its messages, events and contacts stored on this computer, including unsent messages and changes, along with the account’s rules.`,
    removesMailboxes: "Its shared mailboxes and their rules will disappear from Daylane as well.",
    providerKeeps: "Everything stays in place with the provider.",
    keepsOthers: "The other accounts and the settings stay too.",
    keepsSettings: "The settings stay too.",
  },
  backUpRules: "Back up rules to a file first",

  mailboxes: {
    list: "Shared mailboxes",
    hint: "Other people can see what happens in a shared mailbox. That’s why Daylane makes no changes there and sends no notifications unless you turn them on.",
    notify: "Notify me of new messages",
    markRead: "Mark as read when opened",
    rules: "Apply rules",
    joint: "Include in “All accounts”",
    remove: "Remove",
    confirmRemove: "Confirm removal",
    removes: (address) =>
      `Removing deletes everything stored on this computer for ${address}, including unsent messages and changes and its rules. The mailbox itself stays as it is, and your account stays signed in.`,
  },

  addMailbox: {
    title: "Add shared mailbox",
    address: "Mailbox address",
    addressExample: "info@company.example",
    checking: "Checking…",
    submit: "Add",
    hint: "Your IT department grants access to the mailbox. The first time, Microsoft opens and asks whether Daylane may read shared mailboxes and send from them. Daylane only loads the mailbox’s messages, not its calendar or contacts, and changes nothing in it on its own.",
    addressMissing: "Please enter the mailbox address.",
    addressInvalid: "That is not a complete email address.",
    added: (address) => `${address} has been added and is now in the account switcher.`,
  },
};

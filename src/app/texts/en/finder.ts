import type { FinderTexts } from "../de/finder";

export const finder: FinderTexts = {
  label: "Search messages, folders, people and commands",
  placeholder: "Search",
  results: "Results",

  commands: "Commands",
  folders: "Folders",
  foldersIn: (account) => `Folders in ${account}`,
  labels: "Labels",
  labelsIn: (account) => `Labels in ${account}`,
  people: "People",
  mails: "Messages",
  unread: (n) => `${n} unread`,
  allMailsWith: (query) => `All messages with “${query}”`,

  newMail: { title: "New message", also: "write compose email mail" },
  newEvent: { title: "New event", also: "create add calendar appointment meeting" },
  newContact: { title: "New contact", also: "create add person" },
  syncMail: { title: "Refresh mail", also: "update synchronise synchronize messages" },
  newLabel: { title: "New label", also: "create add Gmail" },
  changeLabels: { title: "Change labels of the open message", also: "add remove tag Gmail" },
  day: { title: "Today in the calendar", also: "day view" },
  week: { title: "Week in the calendar", also: "week view" },
  month: { title: "Month in the calendar", also: "month view" },
  settings: { title: "Settings", also: "accounts options preferences" },
  absence: { title: "Automatic reply", also: "out of office holiday vacation absence away settings" },
  shortcuts: { title: "Keyboard shortcuts", also: "help overview keys" },
  showAccount: { title: (address) => `Show account ${address}`, also: "switch change" },
  showMailbox: { title: (address) => `Show mailbox ${address}`, also: "switch change shared account" },
  showAllAccounts: { title: "Show all accounts", also: "together combined switch change" },

  lane: {
    home: { title: "Go to “Arrived”", also: "mail inbox" },
    everyone: { title: "All people", also: "contacts directory" },
    otherLayout: { title: "Switch to the classic layout", also: "old view change" },
  },
  classic: {
    home: { title: "Go to Mail", also: "inbox folders" },
    everyone: { title: "All contacts", also: "people directory address book" },
    otherLayout: { title: "Switch to the timeline", also: "new layout view change" },
    mailsWith: (address) => `Messages with ${address}`,
    showMails: "Show messages",
  },
};

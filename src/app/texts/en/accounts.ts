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
  addMicrosoft: "Microsoft account",

  signOut: {
    button: "Sign out",
    confirm: "Confirm signing out",
    removes: (address, mailOnly) =>
      `Signing out removes ${address ?? "the account"} and all of its ${mailOnly ? "messages" : "messages, events and contacts"} stored on this computer, including unsent messages and changes, along with the account’s rules.`,
    removesMailboxes: "Its shared mailboxes and their rules will disappear from Daylane as well.",
    providerKeeps: "Everything stays in place with the provider.",
    losesLocalCalendar:
      "The events in the local calendar exist only here. They will be lost for good.",
    keepsOthers: "The other accounts and the settings stay too.",
    keepsSettings: "The settings stay too.",
  },
  localCalendar: {
    label: "Local calendar",
    hint: "Its events are stored only on this computer. Other devices don’t see them, and you can’t invite anyone. Turning it off only hides it.",
  },
  backUpRules: "Back up rules to a file first",

  mailSignIn: {
    open: "Other mail account",
    title: "Add mail account",
    address: "Email address",
    addressExample: "name@provider.example",
    addressHint:
      "For mailboxes that aren’t Microsoft accounts. Daylane only loads messages from them, no calendar and no contacts. You can turn on a local calendar afterwards under Settings → Accounts.",
    addressMissing: "Please enter the email address.",
    addressInvalid: "That is not a complete email address.",
    next: "Next",
    searching: "Looking for the server…",
    otherAddress: "Other address",

    microsoftTitle: "This mailbox is hosted by Microsoft",
    microsoftText: (address) =>
      `Sign in to ${address} with Microsoft in your browser. That includes the calendar and contacts.`,
    microsoftButton: "Sign in with Microsoft",

    hints: {
      enableImap: (provider) =>
        `${provider} only lets mail apps in once you turn this on in your mailbox settings.`,
      appPassword: (provider) =>
        `${provider} requires an app password here instead of your normal password. You create it in your account with the provider.`,
      mailPassword: (provider) =>
        `${provider} uses a separate password for mail apps. You set it in your account with the provider.`,
    },
    hintLink: "Open instructions in the browser",

    name: "Your name",
    nameHint: "Recipients see this as the sender. Without a name, they only see the address.",
    password: "Password",
    passwordMissing: "Please enter the password.",
    passwordHint:
      "The password is only sent to your mail provider. Daylane keeps it in your system’s keyring.",
    server: "Server",
    changeServer: "Change server",
    unknownServer:
      "Daylane couldn’t find the servers for this address. Your provider’s help pages list them under “IMAP” and “SMTP” or under “incoming mail server” and “outgoing mail server”. School and work accounts are often hosted by Microsoft; add those as a Microsoft account.",
    unknownOutgoing:
      "Daylane couldn’t find the server for sending. Your provider’s help pages list it under “SMTP” or “outgoing mail server”.",
    host: "IMAP server",
    hostExample: "imap.provider.example",
    hostMissing: "Please enter the server.",
    port: "Port",
    portInvalid: "The port is a number from 1 to 65535, usually 993.",
    user: "User name",
    userMissing: "Please enter the user name.",
    encrypted: "The connection is always encrypted with TLS.",
    sending: "Outgoing server",
    outgoingHost: "SMTP server",
    outgoingHostExample: "smtp.provider.example",
    outgoingHostMissing: "Please enter the outgoing server.",
    portForSending: "for sending",
    outgoingPortInvalid:
      "The port is a number from 1 to 65535, usually 465 or 587 for sending.",
    encryption: "Encryption",
    encryptions: { tls: "SSL/TLS", startTls: "STARTTLS" },
    outgoingUser: "User name for sending",
    outgoingUserHint: "Only needed if it differs from the user name above.",
    submit: "Sign in",
    connecting: "Signing in…",

    renewTitle: "Renew password",
    renewText: (address) =>
      `The mail server no longer accepts the stored password for ${address}. If you changed it, enter the new one here.`,
  },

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

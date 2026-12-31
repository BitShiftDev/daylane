import type { SignInTexts } from "../de/sign-in";

export const signIn: SignInTexts = {
  statusUnreadable: "Could not read the status.",
  footnote: "Daylane is open source under the GPL-3.0.",
  languageBlocked: "You can change the language again once sign-in is complete or cancelled.",

  hero: {
    claim: "Mail, calendar and contacts.",
    claimAccent: "All in one lane.",
    sub: "A fast desktop client for Microsoft accounts and mailboxes with other providers – cached locally and usable offline.",
    mail: "Mail",
    mailText: "Conversations, drafts and search",
    calendar: "Calendar",
    calendarText: "Events, series and reminders",
    people: "People",
    peopleText: "What’s open, what’s next, what’s been",
    contacts: "Contacts",
    contactsText: "Address book and birthdays",
  },

  setAside: {
    title: "Daylane is starting with an empty database",
    text: "The previous local database could not be opened: it doesn’t match the key in the keyring, or it is damaged. Daylane will download your messages, events and contacts again after you sign in. Unsent messages, your mail rules and events in local calendars exist only in the old file. It has not been deleted; you can find it here:",
  },

  setup: {
    eyebrow: "Setup",
    title: "Client ID missing",
    lead: "For Microsoft accounts, Daylane needs the client ID of an app registration in Microsoft Entra. Here’s how to set it up:",
    copyId: "Copy the client ID from the app registration in Microsoft Entra.",
    enterId: "Add it to this file:",
    restart: "Restart Daylane.",
    variables: { before: "Or use the environment variables ", between: " and ", after: "." },
    reason: (problem) => `Reason: ${problem}`,
  },

  eyebrow: "Welcome",
  title: "Sign in",
  lead: {
    microsoft: "Sign in with your Microsoft account to load your mail, calendar and contacts.",
    google: "Sign in with your Google account.",
    both: "Sign in with your Microsoft or Google account.",
  },
  button: { microsoft: "Sign in with Microsoft", google: "Sign in with Google" },
  inBrowser: {
    microsoft: "Signing in happens in your browser, directly with Microsoft.",
    google: "Signing in happens in your browser, directly with Google.",
    both: "Signing in happens in your browser, directly with Microsoft or Google.",
  },
  passwordSafe: {
    microsoft:
      "Daylane never sees your Microsoft password. Access keys are stored in your system’s keyring.",
    google:
      "Daylane never sees your Google password. Access keys are stored in your system’s keyring.",
    both: "Daylane never sees your password. Access keys are stored in your system’s keyring.",
  },
  googleProblem: (reason) => `Signing in with Google isn’t possible: ${reason}`,

  other: {
    title: {
      microsoft: "No Microsoft account?",
      google: "No Google account?",
      both: "Neither Microsoft nor Google?",
    },
    text: "Sign in to mailboxes with other providers using your address and password.",
  },

  waiting: {
    microsoft: {
      title: "Waiting for Microsoft…",
      text: "Microsoft’s sign-in page has opened in your browser. Once you’ve signed in, things continue here automatically.",
      adminHint:
        "If it asks for an administrator’s approval, return to the app or cancel here; Daylane will then show what your IT department needs to do.",
      stepSignIn: "Sign in with Microsoft and allow access",
    },
    google: {
      title: "Waiting for Google…",
      text: "Google’s sign-in page has opened in your browser. Once you’ve signed in, things continue here automatically.",
      adminHint:
        "If Google says there that your organisation blocks access, Daylane won’t hear about it. Cancel here in that case.",
      stepSignIn: "Sign in with Google and allow access to Gmail",
    },
    stepOpened: "Sign-in page opened in your browser",
    stepReturn: "Back to Daylane – this happens automatically",
  },

  ownRegistration: {
    summary: "Sign in with your own app registration",
    hint: "Only needed if your IT department registered Daylane itself. They can give you both values.",
    clientId: "Client ID",
    clientIdMissing: "Please enter the client ID.",
    clientIdInvalid: "A client ID looks like 00000000-0000-0000-0000-000000000000.",
    fixedTenant: { before: "This installation only allows accounts from ", after: "." },
    tenant: "Tenant",
    tenantExample: "company.example",
    tenantHint: "Your organisation’s tenant ID or domain.",
    tenantMissing: "Please enter a tenant ID or domain.",
    tenantInvalid: "That is not a tenant ID or a domain.",
    submit: "Sign in",
  },

  notice: {
    signingIn: {
      microsoft:
        "Waiting for Microsoft… Sign in using your browser, then things continue here automatically.",
      google:
        "Waiting for Google… Sign in using your browser, then things continue here automatically. If Google says there that your organisation blocks access, cancel here.",
    },
    allowing:
      "Waiting for Microsoft… Give your consent in the browser, then things continue here automatically.",
    adminConsentTitle: "Your organisation has to approve Daylane first",
    adminConsentQuestion: "Is Microsoft asking for an administrator’s approval?",
    otherAccount: (reason) => `${reason}. Nothing has changed.`,
    again: "Try again",
    addAccount: "Add as another account",
    tryAgain: "Try again",
    signInAgain: "Sign in again",
  },

  adminConsent: {
    sendLink: "Send this link to your IT department:",
    copyLink: "Copy link",
    copied: "Copied",
    linkCopied: "Link copied",
    approve:
      "Someone who can approve applications for everyone, such as a Cloud Application Administrator, signs in there and gives consent. It’s normal for the browser to say afterwards that it can’t find a page.",
    retry: "Try again here.",
    note: "Daylane will still only see what your account can open in Outlook. Some organisations require their own app registration instead of this approval; enter its client ID when you sign in.",
  },
};

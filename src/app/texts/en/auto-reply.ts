import type { AutoReplyTexts } from "../de/auto-reply";

export const autoReply: AutoReplyTexts = {
  title: "Automatic reply",

  consent: {
    title: "Give your consent at Microsoft once",
    text: "The automatic reply is part of your mailbox settings. So that Daylane may read and change it, Microsoft asks for your consent once in the browser.",
    hint: "In companies and schools, the IT department sometimes has to approve this. Everything else in Daylane keeps working without this consent.",
    waiting: "Waiting for your consent in the browser…",
    allow: "Give consent in the browser",
    adminRequired: "Your IT department has to approve the automatic reply first.",
    denied: (reason) => `Microsoft did not grant the consent: ${reason}`,
  },

  on: "Reply automatically",
  onHint: "Microsoft sends the replies, even when Daylane isn’t running.",
  scheduled: "Only during a set period",
  start: "Start",
  end: "End",

  reply: "Reply",
  message: "Reply text",
  audience: "Who outside your organisation gets a reply",
  audiences: { all: "Everyone", contacts: "Only my contacts", none: "No one" },
  ownExternal: "Different text for senders from outside",
  externalMessage: "Text for senders from outside",

  problems: {
    timesMissing: "Please enter a date and time for the start and end.",
    endBeforeStart: "The end must be after the start.",
    endPast: "The end has already passed.",
    messageMissing: "Please write a text for the reply.",
    externalMissing: "Please write a text for everyone else.",
  },

  status: {
    on: "Your automatic reply is on until you turn it off.",
    onUntil: (end) => `Your automatic reply is on. It ends ${end}.`,
    planned: (start, end) => `Your automatic reply starts ${start} and ends ${end}.`,
    off: "Your automatic reply is off.",
  },

  turnOff: "Turn off",
  change: "Change…",
};

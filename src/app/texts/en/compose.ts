import type { ComposeTexts } from "../de/compose";

export const compose: ComposeTexts = {
  replyPrefix: "RE: ",
  forwardPrefix: "FW: ",

  titles: {
    new: "New message",
    draft: "Draft",
    reply: "Reply",
    replyAll: "Reply all",
    forward: "Forward",
  },
  closeAsDraft: "Close and keep as draft",

  from: "From",
  sharedMailbox: (address) => `${address} (shared mailbox)`,
  to: "To",
  cc: "Cc",
  bcc: "Bcc",
  subject: "Subject",
  body: "Message text",
  invalidRecipients: (list) => `Not a valid email address: ${list}`,
  recipientMissing: "Please enter at least one recipient.",

  suggestions: "Suggested addresses",
  sources: {
    contact: "contact",
    recent: "from your messages",
    directory: "from the provider",
  },

  attachments: "Attachments",
  attach: "Attach file",
  attaching: "attaching…",
  removeAttachment: (name) => `Remove attachment ${name}`,
  dropHint: "Drop files here to attach them, or images in the text to insert them",
  tooLarge: (limit, files) => `Too large to attach (${limit} at most): ${files}`,
  tooLargeForGmail: (size, limit) =>
    `At ${size} MB, the message is too large. Gmail accepts ${limit} MB at most. Attachments grow by about a third when sent.`,
  attachFailed: (file, reason) => `“${file}” could not be attached: ${reason}`,
  insertFailed: (file, reason) => `“${file}” could not be inserted: ${reason}`,
  imageWithoutId: "The image was not given an ID.",
  pastedImage: "Image",

  willForward: (sender) =>
    `The message from ${sender ?? "the sender"} will be added below your text, including attachments.`,
  willQuote: (sender) =>
    `The message from ${sender ?? "the sender"} will be quoted below your text.`,
  remoteAttachments: "The files already attached to the draft will be sent too.",

  send: "Send",
  sendAndDone: "Send and mark as done",
  onlySend: "Just send",
  sendLater: "Send later",
  insertFreeTimes: "Insert free times",
  saved: "Draft saved",
  notSaved: "Draft not saved",
  saveFailed: "The draft could not be saved.",
  closeFailed: (reason) =>
    `The draft could not be saved: ${reason} The message stays open so that your text isn’t lost.`,

  later: {
    title: "When should the message be sent?",
    choose: "Send at this time",
    hint: "Daylane needs to be running at that time. Otherwise the message will be sent the next time it starts.",
    missing: "Please enter a date and time.",
    past: "This time has already passed.",
  },

  sendsSoon: (subject) => `${subject ? `“${subject}”` : "The message"} will be sent shortly`,
  sendsAt: (subject, when) => `${subject ? `“${subject}”` : "The message"} will be sent ${when}`,
  discarded: (subject) => (subject ? `“${subject}” discarded` : "Message discarded"),

  signature: {
    label: "Signature",
    chosen: "selected",
    manage: "Manage signatures…",
  },

  editor: {
    toolbar: (field) => `Formatting: ${field}`,
    bold: "Bold (Ctrl+B)",
    italic: "Italic (Ctrl+I)",
    underline: "Underline (Ctrl+U)",
    bulletList: "Bulleted list",
    orderedList: "Numbered list",
    blockquote: "Quote",
    image: "Insert image",
    undo: "Undo",
    undoHint: "Undo (Ctrl+Z)",
    redo: "Redo",
    redoHint: "Redo (Ctrl+Shift+Z)",
  },
};

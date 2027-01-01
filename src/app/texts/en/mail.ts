import type { MailTexts } from "../de/mail";
import { plural } from "../format";

function outcome(verb: string) {
  return {
    one: (subject: string) => `“${subject}” ${verb}`,
    many: (n: number) => `${n} messages ${verb}`,
  };
}

function folderWith(mails: number, subfolders: number): string {
  const counted = plural(mails, { one: "1 message", other: `${mails} messages` });
  const below = plural(subfolders, { one: "1 subfolder", other: `${subfolders} subfolders` });
  if (subfolders === 0) {
    return mails === 0 ? "The empty folder" : `The folder with ${counted}`;
  }
  return mails === 0
    ? `The folder with ${below} and no messages`
    : `The folder with ${counted} and ${below}`;
}

const RULES_STAY = "Until then, the messages stay in the inbox:";

export const mail: MailTexts = {
  title: "Mail",
  allInboxes: "All inboxes",
  unknownSender: "Unknown sender",
  newMail: "New message",
  noLongerThere: "This message no longer exists.",

  actions: {
    reply: "Reply",
    replyAll: "Reply all",
    forward: "Forward",
    archive: "Archive",
    delete: "Delete",
    deleteForever: "Delete permanently",
    flag: "Flag",
    unflag: "Remove flag",
    markRead: "Mark as read",
    markUnread: "Mark as unread",
    read: "Read",
    unread: "Unread",
    labels: "Labels…",
    move: "Move…",
    moveTo: "Move to",
    rule: "Rule from this message…",
    print: "Print",
    printDialog: "Print…",
    savePdf: "Save as PDF",
    pdf: "PDF",
    pdfLabel: "Save PDF",
    more: "More",
    moreActions: "More actions",
    forSelection: (n) =>
      plural(n, {
        one: "Actions for the selected message",
        other: `Actions for ${n} selected items`,
      }),
    forMail: "Actions for this message",
  },

  deleteForever: {
    label: "Confirm permanent deletion",
    message: "Delete this message permanently?",
    draft: "Delete this draft permanently?",
    conversation: (trash) => `Permanently delete this conversation’s messages in ${trash}?`,
    entries: (n) => `Permanently delete the ${n} selected items?`,
    mixed: (n, trash) =>
      `Of the ${n} selected items, those in ${trash} will be deleted permanently and the others moved there.`,
    irreversible: "This can’t be undone in Daylane.",
  },

  outcomes: {
    archived: outcome("archived"),
    deleted: outcome("deleted"),
    done: outcome("marked as done"),
    markedRead: outcome("marked as read"),
    markedUnread: outcome("marked as unread"),
    flagged: outcome("flagged"),
    unflagged: outcome("no longer flagged"),
    moved: outcome("moved"),
    movedTo: (folder) => outcome(`moved to “${folder}”`),
    labeled: (label) => outcome(`labeled “${label}”`),
    unlabeled: (label) => outcome(`removed from the label “${label}”`),
    relabeled: {
      one: (subject) => `Labels changed on “${subject}”`,
      many: (n) => `Labels changed on ${n} messages`,
    },
  },

  list: {
    search: "Search messages",
    clearSearch: "End search",
    searchTitle: (query) => `Search: “${query}”`,
    groupByConversation: "Group by conversation",
    sync: "Refresh",
    syncing: "Refreshing…",
    synced: (mails, folders) =>
      `${plural(mails, { one: "1 change", other: `${mails} changes` })} to messages, ${folders} to folders`,
    resume: "Continue writing the open message",
    unreadable: "The messages could not be read.",
    selected: (n) => plural(n, { one: "1 item selected", other: `${n} items selected` }),
    clearSelection: "Clear selection",
    dragged: (n) => plural(n, { one: "1 item", other: `${n} items` }),
    readOnly: "Daylane can only display drafts from Gmail so far.",
    trashEmptiesItself: "Gmail removes deleted messages by itself after 30 days.",
    olderMissing: "Older messages are still loading…",

    today: "Today",
    yesterday: "Yesterday",
    older: "Older",
    unreadBefore: "Unread:",
    mailsAfter: " messages",
    draft: "Draft",
    attachment: "Has attachment",
    flagged: "Flagged",
    categories: "Categories:",
    labels: (names: string) => `Labels: ${names}.`,
  },

  results: {
    title: "Search results",
    searching: "Local results; also searching with the provider…",
    found: (n) => plural(n, { one: "1 result in all folders", other: `${n} results in all folders` }),
    partlyLocal: (n, account, reason) =>
      `${plural(n, { one: "1 result", other: `${n} results` })}; ${account} was only searched locally: ${reason}`,
    onlyLocal: (reason) => `Only searched locally: ${reason}`,
  },

  drafts: {
    to: (recipients) => `To: ${recipients}`,
    noRecipients: "No recipients yet",
    notUploaded: (reason) => `Not saved with the provider: ${reason}`,
  },

  empty: {
    selection: "No message selected",
    selectionHint: "Choose a message on the left or press N to write a new one.",
    selectionHintReadOnly: "Choose a message on the left.",
    search: "No results",
    searchHint: "Try different words or fewer of them. Esc ends the search.",
    searching: "No results yet",
    loading: "Refreshing messages…",
    nothingYet: "No messages fetched yet",
    folder: "No messages in this folder",
    label: "No messages with this label",
    inbox: "No messages in the inbox",
    inboxHint: "New messages appear here automatically.",
    drafts: "No drafts",
    draftsHint: "Messages you’ve started are saved here, including those from other apps.",
    sent: "No sent messages",
    outbox: "The outbox is empty",
    archive: "The archive is empty",
    archiveHint: "Press E to put the selected message here.",
    junk: "No junk email",
    deleted: "No deleted messages",
  },

  reading: {
    pane: "Reading pane",
    count: (n) => plural(n, { one: "1 message in this conversation", other: `${n} messages in this conversation` }),
    inAccount: (account) => `In ${account}`,
    from: (sender, date) => `Message from ${sender}, ${date}`,
    to: "To",
    cc: "Cc",
    person: "What’s been, what’s open and what’s next",
    offline: "The text of this message isn’t available offline yet.",
    text: "Message text",
    showLight: "Show message text on a light background",
    imagesBlocked:
      "External images were blocked so that the sender doesn’t find out you’ve opened the message.",
    loadImages: "Load images",
  },

  attachments: {
    title: "Attachments",
    cloudLink: "Link to the cloud",
    offline: "Attachments aren’t available offline.",
    failed: (reason) => `The attachments could not be loaded: ${reason}`,
    open: "Open",
    showInFolder: "Show in folder",
  },

  print: {
    creatingPdf: "Creating PDF…",
    preparing: "Preparing to print…",
    saved: (file) => `“${file}” is in your Downloads folder.`,
    from: "From",
    to: "To",
    cc: "Cc",
    date: "Date",
    attachments: "Attachments",
    attachmentsUnknown: "included, names not loaded",
    fileName: "Message",
  },

  labels: {
    title: "Labels",
    open: (label) => `Open label ${label}`,
    remove: (label, conversation) =>
      conversation ? `Remove label ${label} from the conversation` : `Remove label ${label}`,
    choose: "Labels",
    search: "Find a label",
    noMatch: "No label has that name.",
    none: "No labels yet.",
    apply: "Apply",

    actionsFor: (label) => `Actions for label ${label}`,
    newLabel: "New label…",
    newSublabel: "New sublabel…",
    edit: "Edit…",
    hide: "Hide",
    show: "Show",
    delete: "Delete…",
    showAll: "All labels",
    showFewer: "Fewer labels",

    dialog: {
      createTitle: "New label",
      editTitle: (label) => `Edit label “${label}”`,
      deleteTitle: (label) => `Delete label “${label}”?`,
      inAccount: (account) => `In the account ${account}`,
      name: "Name",
      parent: "Nested under",
      topLevel: "No other label",
      color: "Color",
      colors: {
        none: "No color",
        own: "Current color",
        red: "Red",
        orange: "Orange",
        yellow: "Yellow",
        green: "Green",
        mint: "Mint",
        teal: "Teal",
        blue: "Blue",
        purple: "Purple",
        pink: "Pink",
        gray: "Gray",
        lightRed: "Light red",
        lightOrange: "Light orange",
        lightYellow: "Light yellow",
        lightGreen: "Light green",
        lightMint: "Light mint",
        lightTeal: "Light teal",
        lightBlue: "Light blue",
        lightPurple: "Light purple",
        lightPink: "Light pink",
        lightGray: "Light gray",
      },
      sidebar: "In the folder column",
      visibility: {
        show: "Show",
        showIfUnread: "Show only with unread messages",
        hide: "Hide",
      },
      inLists: "Show on messages in lists",
      create: "Create",
      save: "Save",
      counting: "Gmail is counting the messages…",
      mailsStay: (mails) =>
        mails === null
          ? "The messages with this label will be kept."
          : mails === 0
            ? "No message has this label."
            : plural(mails, {
                one: "1 message has this label. The message will be kept.",
                other: `${mails} messages have this label. The messages will be kept.`,
              }),
      belowToo: (n) =>
        plural(n, {
          one: "1 sublabel will be deleted as well.",
          other: `${n} sublabels will be deleted as well.`,
        }),
      irreversible: "This takes effect in Gmail right away and can’t be undone.",
    },
  },

  folders: {
    title: "Folders",
    perAccount: "Folders by account",
    showOnly: (address) => `Show only ${address}`,
    unreadAfter: "unread",
    collapse: (folder) => `Collapse: ${folder}`,
    expand: (folder) => `Expand: ${folder}`,
    width: "Width of the folder column",
    listWidth: "Width of the message list",
    deletedItems: "Deleted Items",

    actionsFor: (folder) => `Actions for ${folder}`,
    newFolder: "New folder…",
    newSubfolder: "New subfolder…",
    renameEntry: "Rename…",
    deleteEntry: "Delete…",
    restore: "Restore",
    deleteForeverEntry: "Delete permanently…",
    deleted: (folder) => `Folder “${folder}” deleted`,

    dialog: {
      createTitle: "New folder",
      createInTitle: (parent) => `New folder in “${parent}”`,
      renameTitle: (folder) => `Rename “${folder}”`,
      deleteTitle: (folder) => `Delete “${folder}”?`,
      deleteForeverTitle: (folder) => `Delete “${folder}” permanently?`,
      name: "Name",
      create: "Create",
      rename: "Rename",
      checkingRules: "Checking rules…",
      movesToTrash: (mails, subfolders, trash) =>
        `${folderWith(mails, subfolders)} will be moved to ${trash}. You can restore it from there.`,
      goesForever: (mails, subfolders) =>
        `${folderWith(mails, subfolders)} will disappear from the provider as well. This can’t be undone in Daylane.`,
      rulesPause: (n) =>
        plural(n, {
          one: `This rule moves messages here and will pause until you choose another folder or restore this one. ${RULES_STAY}`,
          other: `These rules move messages here and will pause until you choose another folder or restore this one. ${RULES_STAY}`,
        }),
      rulesPauseForever: (n) =>
        plural(n, {
          one: `This rule moves messages here and will pause until you choose another folder. ${RULES_STAY}`,
          other: `These rules move messages here and will pause until you choose another folder. ${RULES_STAY}`,
        }),
    },
  },

  outbox: {
    title: (n) => `Outbox (${n})`,
    to: (recipients) => `To: ${recipients}`,
    from: (address) => `From: ${address}`,
    rejected: (reason) => `Rejected: ${reason}`,
    scheduled: (when) => `Will be sent ${when}`,
    sending: "Sending…",
    waiting: "Waiting for a connection",
    limited: (when) =>
      `Gmail isn’t accepting any more emails right now. Daylane will continue sending ${when}.`,
    unclear:
      "It’s unclear whether this message was sent: the connection dropped before the mail server replied. If you send it again, it may arrive twice.",
    unclearAtGoogle:
      "It’s unclear whether this message has already been sent. Its draft may have been changed or sent in Gmail, or the connection dropped. Check “Sent” in Gmail. If you send it again, it may arrive twice.",
    sendAgain: "Send again",
    fileAsSent: "File as sent",
    copyWaits: "Sent. The copy in “Sent” is still missing.",
    sentWithoutCopy: (reason) => `Sent, but without a copy in “Sent”: ${reason}`,
    skipCopy: "Do without a copy",
    sendNow: "Send now",
    edit: "Edit",
  },

  notices: {
    allow: "Give consent",
    stranded: (subject) =>
      subject
        ? `Your message “${subject}” could not be saved as a draft.`
        : "Your message without a subject could not be saved as a draft.",
    reopen: "Open again",
    draftOffline: "This draft is only stored with the provider and can’t be opened offline.",
    draftGone: "This draft no longer exists.",
    notFetched: (account) =>
      `The mailbox ${account} hasn’t been fetched yet. Its messages will appear here on their own.`,
  },
};

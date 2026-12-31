import type { RulesTexts } from "../de/rules";
import { countOf, formatNumber, plural } from "../format";

const messages = (n: number) => countOf(n, { one: "message", other: "messages" });
const rulesOf = (n: number) => countOf(n, { one: "rule", other: "rules" });

function item(noun: string, lower: string) {
  return {
    name: noun,
    add: `Add ${lower}`,
    numbered: (number: string) => `${noun} ${number}`,
    remove: (number: string) => `Remove ${lower} ${number}`,
  };
}

/** `none` steht statt der Zahl, wenn sich nichts geändert hat; einen Rest gibt es dann auch nicht. */
function job(count: (n: number) => string, none: string, ing: string, ed: string, rest: string) {
  const changes = (n: number) => `${n === 0 ? none : count(n)} ${ed}`;
  const partly = (n: number) => (n === 0 ? `${changes(n)}.` : `${changes(n)}; ${rest}.`);
  return {
    started: (total: number) => `${ing} ${count(total)}.`,
    running: (done: string, total: number) => `${done} of ${count(total)} ${ed}…`,
    done: (changed: number) => `${changes(changed)}.`,
    cancelled: (changed: number) => `Cancelled. ${partly(changed)}`,
    failed: (changed: number) => `That didn’t quite work. ${partly(changed)}`,
  };
}
const messageTexts = (n: number) => countOf(n, { one: "message text", other: "message texts" });
const UNCHANGED = "the rest stayed as they were";

const missingText = (n: number) =>
  plural(n, {
    one: "The text of 1 message hasn’t been loaded yet, so it isn’t counted here.",
    other: `The text of ${messages(n)} hasn’t been loaded yet, so they aren’t counted here.`,
  });

export const rules: RulesTexts = {
  newRule: "New rule",
  mails: messages,
  unknownSender: "Unknown",
  allActive: "All active rules",
  pausedAfter: " (turned off)",
  then: (then) => `Then ${then}`,
  reason: (because) => `Reason: ${because}`,
  missingText,

  list: {
    running:
      "Rules apply to new messages in the inbox, from top to bottom, while Daylane is running. Once a rule has moved a message, the rules after it leave it there.",
    empty:
      "Rules sort new messages in the inbox automatically while Daylane is running. The next time you start it, they catch up on whatever has arrived in the meantime.",
    loading: "Loading rules…",
    unavailable: "Rules aren’t available for this account yet because Daylane can only display its messages so far.",
    earlier: (rule) => `Apply “${rule}” earlier`,
    later: (rule) => `Apply “${rule}” later`,
    moved: (rule, place, total) => `“${rule}” is now number ${place} of ${total}.`,
    apply: (rule) => `Apply “${rule}”`,
    delete: (rule) => `Delete “${rule}”`,
    deleteQuestion: (rule) =>
      `Delete the rule “${rule}”? Messages it has already sorted stay where they are and remain in the history.`,
    halted: (problem) => `Paused: ${problem}`,

    existing: "Tidying up and history",
    tidyHint: "Apply rules to messages you already have. You’ll see what would change first.",
    openTidy: "Tidy up…",
    historyHint: "What the rules have done and why, with “Undo”.",
    openHistory: "Show",

    more: "Suggestions and backup",
    suggest: "Suggest rules",
    suggestHint:
      "If you put away messages from the same sender in the same way several times, Daylane suggests a rule for it. What you put away is only remembered on this device and for no more than 90 days. Turning this off deletes it.",
    files: "Back up and load",
    filesHint:
      "Signing out deletes your rules; a file keeps them. It isn’t encrypted and contains addresses and folder names from your rules.",
    openImport: "Load from file…",
    loaded: (n) => `${rulesOf(n)} loaded.`,
  },

  resting: {
    label: "Rules are paused",
    text: "Rules are paused in this shared mailbox because everyone sees what they change. Once turned on, they apply to messages that arrive from then on.",
    turnOn: "Apply rules",
  },

  editor: {
    edit: "Edit rule",
    when: "If",
    except: "Unless",
    timing: "When",
    then: "Then",

    condition: item("Condition", "condition"),
    exception: item("Exception", "exception"),
    group: item("Group", "group"),
    groupHint: "Several conditions that are evaluated together",
    and: "and",
    or: "or",

    mode: "How many conditions must apply",
    modes: { all: "all conditions apply", any: "at least one condition applies" },
    subMode: "How many of these must apply",
    subModes: {
      all: "all of these apply",
      any: "at least one of these applies",
      none: "none of these apply",
    },
    field: "What to check",
    comparison: "Comparison",
    text: "Text",
    placeholders: {
      subject: "Text in the subject",
      body: "Text in the message",
      domain: "example.com",
      person: "Name or address",
    },
    senderHint: "Daylane can tell from the address, such as “noreply” or “newsletter”.",
    addValue: (link) => `${link}: add another entry`,
    removeValue: (value) => `Remove “${value}”`,

    fromThisMail: "From this message:",
    offers: {
      address: (address) => `Only ${address}`,
      domain: (domain) => `Everyone at ${domain}`,
      subject: (subject) => `Subject contains “${subject}”`,
      attachment: "Has attachment",
    },

    timingLabel: "When the rule applies",
    now: "as soon as a message arrives",
    later: "a few days later",
    after: "after",
    days: (n) => plural(n, { one: "day", other: "days" }),
    daysLabel: "Days after arrival",
    onlyRead: "Only if I’ve read the message by then",
    laterHint:
      "Applies to messages that arrive from now on. Flagged and scheduled ones stay where they are.",

    place: "Where to put the message",
    places: (trash) => ({
      move: "move to a folder",
      archive: "archive",
      trash: `move to ${trash}`,
      stay: "leave in the inbox",
    }),
    target: "Target folder",
    chooseFolder: "Choose folder…",
    categories: "Add categories",
    category: "Category",
    categoryName: "Name of the category",
    usedCategories: "Categories already in use",
    stop: "Apply no further rules after this one",
    name: "Name",
    namePlaceholder: "Name of the rule",

    problems: {
      noCondition: "Please add at least one condition.",
      noText: "One condition still needs its text.",
      onlyNone:
        "“None of these” isn’t enough on its own: the rule also needs a condition that must apply.",
      days: (max) => `Please choose between 1 and ${max} days.`,
      noFolder: "Please choose a target folder.",
      noAction: "Please choose what should happen to the messages.",
    },
  },

  saved: {
    title: "Rule saved",
    text: (resting) =>
      `${resting ? "It will then apply" : "From now on, it applies"} to new messages in the inbox. You can change it or turn it off in the settings under “Rules”.`,
    finish: "Finish",
    applyToExisting: "Apply to existing messages…",
  },

  preview: {
    title: "Preview",
    incomplete: "Once a condition is complete, the messages it applies to are listed here.",
    searching: "Searching the inbox…",
    empty: "The inbox is empty, so there’s nothing to compare.",
    none: (checked) =>
      plural(checked, {
        one: "Doesn’t apply to the only message in the inbox.",
        other: `Applies to none of the ${messages(checked)} in the inbox.`,
      }),
    some: (matched, checked) => {
      const applies = `Applies to ${formatNumber(matched)} of ${messages(checked)} in the inbox.`;
      return plural(matched, {
        one: `${applies} It stays where it is until you choose “Tidy up existing messages”.`,
        other: `${applies} They stay where they are until you choose “Tidy up existing messages”.`,
      });
    },
    missingText: (n) =>
      `${missingText(n)} You can load ${plural(n, { one: "it", other: "the texts" })} when tidying up.`,
    preempted: (rule) => `“${rule}” would apply first here.`,
    newest: (n) =>
      plural(n, { one: "Only the newest one is shown.", other: `Only the newest ${formatNumber(n)} are shown.` }),
  },

  tidy: {
    title: "Tidy up existing messages",
    rule: "Rule",
    folder: "Folder",
    searching: "Searching the folder…",
    empty: "The folder is empty.",
    none: (checked) => `${messages(checked)} checked. There’s nothing to tidy up here.`,
    some: (matched, _n, checked) => `${matched} of ${messages(checked)} would change.`,
    stale:
      "The folder could not be synced just now. Only messages Daylane already knows have been checked.",
    loadTexts: "Load and check texts",
    planned: (n) =>
      plural(n, {
        one: `${messages(n)} stays where it is because you’ve scheduled it.`,
        other: `${messages(n)} stay where they are because you’ve scheduled them.`,
      }),
    byRule: "Matches by rule",
    ofRule: (rule, n) => `${rule}: ${messages(n)}`,
    hits: "Messages that would change",
    submit: "Tidy up",
    submitCount: (n) => `Tidy up ${messages(n)}`,
    busy: "A run is already in progress. You can continue here once it has finished.",
  },

  jobs: {
    progress: "Progress",
    waiting:
      "The provider can’t be reached right now or is slowing things down. This continues automatically while Daylane is running.",
    sort: job(messages, "No messages", "Tidying up", "tidied up", UNCHANGED),
    undo: job(messages, "No messages", "Reverting", "reverted", UNCHANGED),
    load: job(messageTexts, "No message texts", "Loading", "loaded", "the rest are still missing"),
  },

  history: {
    title: "History",
    which: "Which rule",
    all: "All rules",
    hint: "Entries are kept for 90 days or until the message no longer exists. You can undo anything that no one has changed since.",
    loading: "Loading history…",
    empty: "No rule has sorted a message yet.",
    emptyForRule: "This rule hasn’t sorted any messages yet.",
    older: "Show older",

    step: (rule, done) => `“${rule}”: ${done}`,
    openMail: "Open message",
    reverted: "Reverted",
    revertedMail: (subject) => `“${subject}” reverted.`,
    changed: "Changed since",
    changedHint: "That’s why it can no longer be undone here.",

    runMails: "Show the messages of this run",
    tidied: (n) => `${messages(n)} tidied up`,
    inFolder: (folder) => `in “${folder}”`,
    rule: (rule) => `Rule “${rule}”`,
    revertedCount: (n) => `${messages(n)} reverted`,
    undoAll: "Undo all",
    undoCount: (n) => `Undo ${messages(n)}`,
    newest: (n) =>
      plural(n, {
        one: "Only the newest message is shown.",
        other: `Only the newest ${messages(n)} are shown.`,
      }),
  },

  note: {
    label: "Sorted by a rule",
    back: (folder) => `Reverted. The message is back in “${folder}”.`,
    asBefore: "Reverted. The message is as it was before the rule.",
  },

  suggestion: {
    label: "Suggestion for a rule",
    move: (sender, count, folder) =>
      `You moved ${last(count)} from ${sender}${folder ? ` to “${folder}”` : ""}. Should Daylane do this for you?`,
    archive: (sender, count) =>
      `You archived ${last(count)} from ${sender} without reading ${them(count)}. Should Daylane do this for you?`,
    trash: (sender, count) =>
      `You deleted ${last(count)} from ${sender} without reading ${them(count)}. Should Daylane do this for you?`,
    show: "View rule…",
    decline: "No, thanks",
    turnOff: "Stop suggesting rules",
    turnOffHint: "To turn this back on: Settings, Rules",
  },

  backup: {
    save: "Back up to a file",
    saved: (file) => `Backed up as “${file}” in your Downloads folder.`,
  },

  import: {
    title: "Load rules from a file",
    file: "Backup file",
    choose: "Choose file…",
    noFile: "A file that Daylane has backed up",
    tooLarge: "The file is too large to be a backup of rules.",
    empty: "There are no rules in the file.",
    summary: (n) => `The file contains ${rulesOf(n)}. Loaded rules are added to the end of the list.`,
    list: "Rules in the file",
    problem: (problem) => `Can’t be loaded: ${problem}`,
    known: "You already have this rule.",
    missingFolder: (path) => `The folder “${path}” doesn’t exist here.`,
    folderUnknown: "The target folder was already missing when the file was created.",
    otherFolder: "Choose folder…",
    unassigned: "Choose a folder for each ticked rule or untick it.",
    submit: "Load",
    submitCount: (n) => `Load ${rulesOf(n)}`,
  },
};

function last(count: number): string {
  return plural(count, { one: "the last message", other: `the last ${messages(count)}` });
}

function them(count: number): string {
  return plural(count, { one: "it", other: "them" });
}

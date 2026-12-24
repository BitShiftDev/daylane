import type { ChangesTexts } from "../de/changes";
import { plural } from "../format";

export const changes: ChangesTexts = {
  deferred: (n) =>
    plural(n, {
      one: "One change is waiting for a connection.",
      other: `${n} changes are waiting for a connection.`,
    }),
  unknownError: "unknown error",
  unknownFolder: "unknown folder",

  rejected: {
    create: (name, reason) => `Creating “${name}” was rejected: ${reason}`,
    update: (name, reason) => `The change to “${name}” was rejected: ${reason}`,
    respond: (name, reason) => `Your response to “${name}” was rejected: ${reason}`,
    delete: (name, reason) => `Deleting “${name}” was rejected: ${reason}`,
    deletePermanently: (name, reason) => `Permanently deleting “${name}” was rejected: ${reason}`,
    markRead: (name, reason) => `Marking “${name}” as read was rejected: ${reason}`,
    markUnread: (name, reason) => `Marking “${name}” as unread was rejected: ${reason}`,
    flag: (name, reason) => `Flagging “${name}” was rejected: ${reason}`,
    unflag: (name, reason) => `Removing the flag from “${name}” was rejected: ${reason}`,
    categorize: (name, reason) => `Changing the categories of “${name}” was rejected: ${reason}`,
    archive: (name, reason) => `Archiving “${name}” was rejected: ${reason}`,
    move: (name, folder, reason) => `Moving “${name}” to “${folder}” was rejected: ${reason}`,
  },
};

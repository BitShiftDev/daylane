import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";

function hint(label: string, id: ShortcutId) {
  return { title: withShortcut(label, id), keys: ariaShortcuts(id) };
}

/** Tooltip und Kürzel der Knöpfe über den Mails, in „Angekommen“ und in Ordnern gleich. */
export function mailHints() {
  const { newMail, list } = texts.mail;
  return {
    new: hint(newMail, "mailNew"),
    sync: hint(list.sync, "mailSync"),
    back: hint(texts.common.back, "mailClearSelection"),
    clear: hint(list.clearSelection, "mailClearSelection"),
  };
}

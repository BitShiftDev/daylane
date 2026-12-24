import {
  ShortcutId,
  ariaShortcuts,
  withShortcut,
} from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import type { Area } from "./workspace-store";

interface AreaDefinition {
  area: Area;
  icon: "mail" | "calendar" | "contacts" | "settings";
  shortcut: ShortcutId;
}

const DEFINITIONS: AreaDefinition[] = [
  { area: "mail", icon: "mail", shortcut: "areaMail" },
  { area: "calendar", icon: "calendar", shortcut: "areaCalendar" },
  { area: "contacts", icon: "contacts", shortcut: "areaContacts" },
  { area: "settings", icon: "settings", shortcut: "areaSettings" },
];

/** Bereiche mit Beschriftung und Kürzel, für die Leiste links und die Kopfzeile. */
export function areaItems() {
  return DEFINITIONS.map((item) => {
    const label = texts.workspace.areas[item.area];
    return {
      ...item,
      label,
      title: withShortcut(label, item.shortcut),
      keys: ariaShortcuts(item.shortcut),
    };
  });
}

export type AreaItem = ReturnType<typeof areaItems>[number];

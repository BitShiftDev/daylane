import {
  ShortcutId,
  ariaShortcuts,
  withShortcut,
} from "../../shared/shortcuts/shortcut-catalog";
import type { Area } from "./workspace-store";

interface AreaDefinition {
  area: Area;
  label: string;
  icon: "mail" | "calendar" | "contacts" | "settings";
  shortcut: ShortcutId;
}

const DEFINITIONS: AreaDefinition[] = [
  { area: "mail", label: "Mail", icon: "mail", shortcut: "areaMail" },
  { area: "calendar", label: "Kalender", icon: "calendar", shortcut: "areaCalendar" },
  { area: "contacts", label: "Kontakte", icon: "contacts", shortcut: "areaContacts" },
  { area: "settings", label: "Einstellungen", icon: "settings", shortcut: "areaSettings" },
];

/** Bereiche mit Beschriftung und Kürzel, für die Leiste links und die Kopfzeile. */
export const AREAS = DEFINITIONS.map((item) => ({
  ...item,
  title: withShortcut(item.label, item.shortcut),
  keys: ariaShortcuts(item.shortcut),
}));

export type AreaItem = (typeof AREAS)[number];

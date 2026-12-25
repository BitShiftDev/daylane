import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import type { CalendarView } from "./calendar-store";

function hint(id: ShortcutId) {
  return { title: withShortcut(texts.shortcuts.labels[id], id), keys: ariaShortcuts(id) };
}

/** Tooltip und Kürzel der Knöpfe über dem Kalender, in beiden Oberflächen gleich. */
export function calendarHints() {
  return {
    new: hint("calendarNew"),
    sync: hint("calendarSync"),
    today: hint("calendarToday"),
    previous: hint("calendarPrevious"),
    next: hint("calendarNext"),
  };
}

/** Knöpfe zum Umschalten der Ansicht. */
export function viewButtons(): { view: CalendarView; label: string; hint: ReturnType<typeof hint> }[] {
  const { views } = texts.calendar;
  return [
    { view: "timeGridDay", label: views.day, hint: hint("calendarDay") },
    { view: "timeGridWeek", label: views.week, hint: hint("calendarWeek") },
    { view: "dayGridMonth", label: views.month, hint: hint("calendarMonth") },
  ];
}

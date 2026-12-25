import { Service, computed, inject } from "@angular/core";

import { Clock } from "../../shared/clock";
import { dateFormat } from "../../texts/format";
import { texts } from "../../texts/texts";
import { eventTitle } from "../calendar/calendar-format";
import { CalendarStore, VisibleEvent } from "../calendar/calendar-store";
import { takesTime } from "../calendar/own-busy";
import { SettingsStore } from "../settings/settings-store";
import {
  LaneSlip,
  STEP_MINUTES,
  atMinute,
  clockLabel,
  dayKey,
  layoutDay,
  minuteOfDay,
  shiftDays,
  startOfDay,
} from "./lane-layout";
import { PlanStore } from "./plan-store";

/** So viele Tage ab heute lädt „Angekommen“, damit Lücken auch nach einem vollen Tag zu finden sind. */
export const SLOT_DAYS = 8;

/** Vorgeschlagen wird zwischen 8 und 18 Uhr; beginnt der Tag laut Einstellung später, erst dann. */
export const FIRST_HOUR = 8;
export const LAST_HOUR = 18;
const FIRST_MINUTE = FIRST_HOUR * 60;
const LAST_MINUTE = LAST_HOUR * 60;
const SUGGESTIONS = 4;
/** Ein Vorschlag bleibt für einen anderen Tag, damit man auch „nicht heute“ sagen kann. */
const SUGGESTIONS_TODAY = 3;
/** Zeiten für andere: zwei, mindestens so lang und mit so viel Vorlauf. */
const OFFERED = 2;
const OFFER_MINUTES = 30;
const OFFER_LEAD = 60;

/** Eine Lücke im Kalender. */
export interface FreeSlot {
  /** Tag, 0 Uhr. */
  day: Date;
  /** Minuten seit Mitternacht. */
  start: number;
  end: number;
  /** Woran sie anschließt, etwa „nach „Kundentermin““. */
  context: string;
}

export interface SlotDay {
  date: Date;
  events: readonly VisibleEvent[];
  slips: readonly LaneSlip[];
}

export interface SlotRules {
  /** Heute, 0 Uhr. */
  today: Date;
  /** Frühester Beginn heute, in Minuten. */
  earliest: number;
  dayStart: number;
  minMinutes: number;
  limit: number;
  limitToday: number;
}

interface Busy {
  start: number;
  end: number;
  after: string;
}

/**
 * Freie Lücken der Reihe nach: erst heute, dann an den folgenden Werktagen.
 * Eingeplante Mails belegen eine Viertelstunde.
 */
export function findSlots(days: readonly SlotDay[], rules: SlotRules): FreeSlot[] {
  const found: FreeSlot[] = [];
  const todayKey = dayKey(rules.today);
  for (const day of days) {
    const isToday = dayKey(day.date) === todayKey;
    const weekend = day.date.getDay() === 0 || day.date.getDay() === 6;
    if (!isToday && weekend) {
      continue;
    }
    const from = Math.max(FIRST_MINUTE, rules.dayStart, isToday ? roundUp(rules.earliest) : 0);
    const slots = freeOn(day, from, isToday, rules.minMinutes);
    const limit = isToday ? Math.min(rules.limitToday, rules.limit) : rules.limit;
    found.push(...slots.slice(0, limit - (isToday ? 0 : found.length)));
    if (found.length >= rules.limit) {
      break;
    }
  }
  return found;
}

function freeOn(day: SlotDay, from: number, isToday: boolean, minMinutes: number): FreeSlot[] {
  const busy = busyOn(day);
  if (busy === null) {
    return [];
  }
  const slots: FreeSlot[] = [];
  let cursor = from;
  const t = texts.lane.slots;
  let context = isToday ? t.now : busy.length > 0 ? t.beforeFirst : t.wholeDay;
  for (const b of [...busy, { start: LAST_MINUTE, end: LAST_MINUTE, after: "" }]) {
    const end = Math.min(b.start, LAST_MINUTE);
    if (end - cursor >= minMinutes) {
      slots.push({ day: day.date, start: cursor, end, context });
    }
    // Was vor dem Fenster endet, ist für „danach“ zu lange her.
    if (roundUp(b.end) > cursor) {
      cursor = roundUp(b.end);
      context = b.after;
    }
  }
  return slots;
}

/** Belegte Zeiten nach Beginn; `null`, wenn der ganze Tag belegt ist. */
function busyOn({ date, events, slips }: SlotDay): Busy[] | null {
  const day = layoutDay(date, events.filter(({ event }) => takesTime(event)));
  if (day.allDay.length > 0) {
    return null;
  }
  const t = texts.lane.slots;
  return [
    ...day.timed.map((e) => ({
      start: e.start,
      end: e.end,
      // Was gerade nicht zu sehen ist, steht auch hier nicht mit seinem Titel.
      after: e.elsewhere ? t.afterElsewhere(e.elsewhere) : t.after(eventTitle(e.event)),
    })),
    ...slips.map((s) => ({
      start: s.minute,
      end: s.minute + STEP_MINUTES,
      after: t.afterMail(s.from),
    })),
  ].sort((a, b) => a.start - b.start);
}

function roundUp(minute: number): number {
  return Math.ceil(minute / STEP_MINUTES) * STEP_MINUTES;
}

/** Satz für die Antwort; nennt das Datum, weil „morgen“ beim Lesen nicht mehr stimmen muss. */
export function offerText(slots: readonly FreeSlot[]): string | null {
  if (slots.length === 0) {
    return null;
  }
  const day = dateFormat({ weekday: "long", day: "numeric", month: "long" });
  return texts.lane.freeTimes(
    slots.map((s) => ({ day: day.format(s.day), time: clockLabel(s.start) })),
  );
}

/**
 * Lücken aus den eingeblendeten Kalendern aller eigenen Konten, für „Wann kümmerst du dich
 * darum?“ und „Freie Zeiten einfügen“. Die Termine lädt `LaneToday`.
 */
@Service()
export class FreeSlots {
  private readonly calendar = inject(CalendarStore);
  private readonly plans = inject(PlanStore);
  private readonly settings = inject(SettingsStore).settings;
  private readonly clock = inject(Clock);

  /** Die Termine aller betrachteten Tage sind da; vorher wäre „frei“ geraten. */
  readonly ready = computed(() => {
    const range = this.calendar.range();
    const today = startOfDay(this.clock.now());
    return (
      range !== null &&
      range.start <= today &&
      range.end >= shiftDays(today, SLOT_DAYS) &&
      this.calendar.events.hasValue() &&
      this.calendar.calendars.hasValue() &&
      (this.calendar.unseen.status() === "idle" || this.calendar.unseen.hasValue())
    );
  });
  /** Der Kalender ließ sich nicht lesen. */
  readonly failed = computed(
    () => !!(
        this.calendar.events.error() ??
        this.calendar.calendars.error() ??
        this.calendar.unseen.error()
      ),
  );

  /** Vorschläge für eine Mail; ihr eigener Platz zählt nicht als belegt. */
  suggestionsFor(messageId: string): FreeSlot[] {
    return this.find(
      {
        lead: 0,
        minMinutes: STEP_MINUTES,
        limit: SUGGESTIONS,
        limitToday: SUGGESTIONS_TODAY,
      },
      messageId,
    );
  }

  /** Zwei freie Zeiten als Satz für eine Antwort; `null`, wenn keine zu finden sind. */
  readonly offer = computed(() =>
    offerText(
      this.find({
        lead: OFFER_LEAD,
        minMinutes: OFFER_MINUTES,
        limit: OFFERED,
        limitToday: OFFERED,
      }),
    ),
  );

  private find(
    want: { lead: number; minMinutes: number; limit: number; limitToday: number },
    ignoredId?: string,
  ): FreeSlot[] {
    if (!this.ready()) {
      return [];
    }
    const now = this.clock.now();
    const today = startOfDay(now);
    const events = this.calendar.occupying();
    const days = Array.from({ length: SLOT_DAYS }, (_, i) => {
      const date = shiftDays(today, i);
      const slips = this.plans.onDay(dayKey(date)).filter((s) => s.id !== ignoredId);
      return { date, events, slips };
    });
    return findSlots(days, {
      ...want,
      today,
      earliest: minuteOfDay(now) + want.lead,
      dayStart: this.settings().calendar.dayStartMinutes,
    });
  }
}

/** Zeitpunkt, an dem die Lücke beginnt. */
export function slotStart(slot: FreeSlot): Date {
  return atMinute(slot.day, slot.start);
}

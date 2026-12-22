import type { EventSummary } from "../calendar/calendar-api";
import type { VisibleEvent } from "../calendar/calendar-store";
import type { MessageSummary } from "../mail/mail-api";
import { dayKey } from "./lane-layout";
import type { PersonHistory } from "./people-api";
import type { MailPlan } from "./plan-api";

/** Eine Konversation mit der Person. */
export interface PersonMail {
  kind: "mail";
  key: string;
  /** Die Mail, die sich beim Anklicken öffnet. */
  message: MessageSummary;
  /** Mails mit der Person in dieser Konversation. */
  count: number;
  /** UTC-Zeit der neuesten Mail. */
  at: string;
  plan: MailPlan | null;
}

/** Ein gemeinsamer Termin. */
export interface PersonEvent extends VisibleEvent {
  kind: "event";
  key: string;
  at: string;
}

export interface PersonSections {
  /** Liegt noch in „Angekommen“ oder auf der Zeitspur. */
  open: PersonMail[];
  /** Kommende Termine, früheste zuerst. */
  upcoming: PersonEvent[];
  /** Übrige Mails und vergangene Termine, neueste zuerst. */
  past: (PersonMail | PersonEvent)[];
}

export interface PersonContext {
  now: Date;
  inboxId: string | null;
  /** Ab wann Mails als angekommen gelten; `null`, solange das nicht bekannt ist. */
  since: number | null;
  plans: ReadonlyMap<string, MailPlan>;
  /** Farbe je sichtbarem Kalender; Termine aus anderen fehlen. */
  colors: ReadonlyMap<string, string>;
}

/** Teilt den Verlauf mit einer Person in „Offen“, „Kommt“ und „Bisher“. */
export function personSections(history: PersonHistory, context: PersonContext): PersonSections {
  const conversations = new Map<string, MessageSummary[]>();
  for (const message of history.messages) {
    const key = message.conversationId ?? `#${message.id}`;
    conversations.set(key, [...(conversations.get(key) ?? []), message]);
  }
  const open: PersonMail[] = [];
  const past: PersonSections["past"] = [];
  for (const [key, messages] of conversations) {
    const mail = { kind: "mail" as const, key, count: messages.length, at: messages[0].receivedAt ?? "" };
    const waiting = openMessage(messages, context);
    if (waiting) {
      open.push({ ...mail, message: waiting, plan: context.plans.get(waiting.id) ?? null });
    } else {
      past.push({ ...mail, message: messages[0], plan: null });
    }
  }
  const upcoming: PersonEvent[] = [];
  for (const event of history.events) {
    const color = context.colors.get(event.calendarId);
    if (color) {
      const item = { kind: "event" as const, key: event.id, event, color, at: event.start };
      (isOver(event, context.now) ? past : upcoming).push(item);
    }
  }
  return { open, upcoming, past: past.sort((a, b) => b.at.localeCompare(a.at)) };
}

/** Die Mail einer Konversation, um die sich noch niemand gekümmert hat; eine eingeplante zuerst. */
function openMessage(messages: MessageSummary[], context: PersonContext): MessageSummary | null {
  const { inboxId, since, plans } = context;
  const inbox = messages.filter((m) => m.folderId === inboxId);
  const arrived = (m: MessageSummary) =>
    since !== null && (!m.receivedAt || Date.parse(m.receivedAt) >= since);
  return inbox.find((m) => plans.has(m.id)) ?? inbox.find(arrived) ?? null;
}

/** Ganztägige Termine enden mit ihrem Tag, nicht um Mitternacht in UTC. */
function isOver(event: EventSummary, now: Date): boolean {
  return event.isAllDay ? event.end.slice(0, 10) <= dayKey(now) : new Date(event.end) <= now;
}

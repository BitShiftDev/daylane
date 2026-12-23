import { splitWall, toCoreUtc, wallToUtc } from "../calendar/calendar-time";
import { nextFullHour } from "../calendar/event-form-model";
import { planLabel } from "../lane/plan-format";
import type { AutoReply, AutoReplyAudience } from "./auto-reply-api";

/** Eingaben im Formular für die Abwesenheitsnotiz. */
export interface AutoReplyForm {
  on: boolean;
  scheduled: boolean;
  startDate: string;
  startTime: string;
  endDate: string;
  endTime: string;
  message: string;
  audience: AutoReplyAudience;
  /** Absender von außerhalb bekommen einen anderen Text. */
  ownExternal: boolean;
  externalMessage: string;
}

/** Vorgeschlagenes Ende: eine Woche später, morgens. */
const DEFAULT_DAYS = 7;
const DEFAULT_END_HOUR = 8;

export function toForm(reply: AutoReply, now: Date): AutoReplyForm {
  const hasSchedule = reply.mode === "scheduled" && reply.start && reply.end;
  const start = splitWall(hasSchedule ? new Date(reply.start!) : nextFullHour(now));
  const end = splitWall(hasSchedule ? new Date(reply.end!) : defaultEnd(now));
  const internal = hasText(reply.internalMessage) ? reply.internalMessage : "";
  const external = hasText(reply.externalMessage) ? reply.externalMessage : "";
  return {
    on: reply.mode !== "off",
    // Wer die Notiz neu einschaltet, weiß meist, wann er zurück ist.
    scheduled: reply.mode !== "always",
    startDate: start.date,
    startTime: start.time,
    endDate: end.date,
    endTime: end.time,
    message: internal || external,
    audience: reply.externalAudience,
    ownExternal: internal !== "" && external !== "" && internal.trim() !== external.trim(),
    externalMessage: external,
  };
}

/** Setzt voraus, dass `formProblem` nichts findet. */
export function toReply(form: AutoReplyForm): AutoReply {
  const scheduled = form.on && form.scheduled;
  return {
    mode: form.on ? (form.scheduled ? "scheduled" : "always") : "off",
    start: scheduled ? toCoreUtc(startOf(form)!) : null,
    end: scheduled ? toCoreUtc(endOf(form)!) : null,
    internalMessage: form.message,
    externalMessage: form.ownExternal ? form.externalMessage : form.message,
    externalAudience: form.audience,
  };
}

/** Was dem Einschalten im Weg steht; `null`, wenn alles passt. */
export function formProblem(form: AutoReplyForm, now: Date): string | null {
  if (!form.on) {
    return null;
  }
  if (form.scheduled) {
    const start = startOf(form);
    const end = endOf(form);
    if (!start || !end) {
      return "Bitte Tag und Uhrzeit für Beginn und Ende angeben.";
    }
    if (end <= start) {
      return "Das Ende muss nach dem Beginn liegen.";
    }
    if (end <= now) {
      return "Das Ende ist schon vorbei.";
    }
  }
  if (!hasText(form.message)) {
    return "Bitte einen Text für die Antwort schreiben.";
  }
  if (form.audience !== "none" && form.ownExternal && !hasText(form.externalMessage)) {
    return "Bitte einen Text für alle anderen schreiben.";
  }
  return null;
}

/** Gerade gehen Antworten hinaus. */
export function isActive(reply: AutoReply, now: Date): boolean {
  switch (reply.mode) {
    case "off":
      return false;
    case "always":
      return true;
    case "scheduled":
      return !!reply.start && !!reply.end && new Date(reply.start) <= now && now < new Date(reply.end);
  }
}

/** Stand in einem Satz, etwa „Die Abwesenheitsnotiz ist an, bis 4. Januar um 08:00.“ */
export function describeReply(reply: AutoReply, now: Date): string {
  const until = reply.end ? planLabel(new Date(reply.end), now) : null;
  if (isActive(reply, now)) {
    return reply.mode === "always"
      ? "Deine Abwesenheitsnotiz ist an, bis du sie ausschaltest."
      : `Deine Abwesenheitsnotiz ist an. Sie endet ${until}.`;
  }
  return reply.mode === "scheduled" && reply.start && new Date(reply.start) > now
    ? `Deine Abwesenheitsnotiz beginnt ${planLabel(new Date(reply.start), now)} und endet ${until}.`
    : "Deine Abwesenheitsnotiz ist aus.";
}

/** Outlook speichert auch einen leeren Text als ganzes HTML-Dokument. */
function hasText(html: string): boolean {
  const { body } = new DOMParser().parseFromString(html, "text/html");
  return body.textContent.trim() !== "" || body.querySelector("img") !== null;
}

function startOf(form: AutoReplyForm): Date | null {
  return wallToUtc(form.startDate, form.startTime);
}

function endOf(form: AutoReplyForm): Date | null {
  return wallToUtc(form.endDate, form.endTime);
}

function defaultEnd(now: Date): Date {
  const end = new Date(now);
  end.setDate(end.getDate() + DEFAULT_DAYS);
  end.setHours(DEFAULT_END_HOUR, 0, 0, 0);
  return end;
}

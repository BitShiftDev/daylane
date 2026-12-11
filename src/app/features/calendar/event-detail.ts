import { Component, computed, input, output } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { MailBody } from "../mail/mail-body";
import { Attendee, CalendarSummary, EventDetail, EventSummary } from "./calendar-api";
import {
  calendarColor,
  describeReminder,
  describeWhen,
  isPendingInvitation,
  responseLabel,
} from "./calendar-format";

/** Anfangsbuchstaben für das Kürzel neben einem Namen. */
export function initials(name: string | null, address: string | null): string {
  const source = (name || address || "?").trim();
  const words = source.split(/[\s.@_-]+/).filter(Boolean);
  const letters = words.length > 1 ? words[0][0] + words[1][0] : source.slice(0, 2);
  return letters.toUpperCase();
}

/** Details eines Termins im rechten Bereich der Kalenderansicht. */
@Component({
  selector: "app-event-detail",
  imports: [Icon, MailBody],
  templateUrl: "./event-detail.html",
  styleUrl: "./event-detail.css",
})
export class EventDetailPanel {
  readonly event = input.required<EventSummary>();
  readonly calendar = input<CalendarSummary | null>(null);
  readonly detail = input<EventDetail | null>(null);
  readonly detailError = input<CommandError | null>(null);
  readonly closed = output<void>();
  readonly linkOpened = output<string>();

  protected readonly describeError = describeError;
  protected readonly responseLabel = responseLabel;
  protected readonly initials = initials;

  protected readonly when = computed(() => describeWhen(this.event()));

  protected readonly color = computed(() => {
    const calendar = this.calendar();
    return calendar ? calendarColor(calendar) : null;
  });

  /** Hinweis über dem Titel: Absage, offene Einladung oder eigene Antwort. */
  protected readonly status = computed(() => {
    const event = this.event();
    if (event.isCancelled) {
      return { text: "Abgesagt", tone: "cancelled" };
    }
    if (isPendingInvitation(event)) {
      return { text: "Einladung · Antwort ausstehend", tone: "pending" };
    }
    if (!event.isOrganizer && event.responseStatus && event.responseStatus !== "none") {
      return { text: responseLabel(event.responseStatus), tone: "answered" };
    }
    return null;
  });

  /** Organisator zuerst, dann Teilnehmende ohne Räume und Geräte. */
  protected readonly people = computed(() => {
    const detail = this.detail();
    if (!detail) {
      return [];
    }
    const organizer = detail.organizer;
    const organizerAddress = organizer?.address?.toLowerCase();
    const attendees: Attendee[] = detail.attendees.filter(
      (a) => a.kind !== "resource" && a.address?.toLowerCase() !== organizerAddress,
    );
    const list: { name: string | null; address: string | null; label: string }[] = [];
    if (organizer && (organizer.name || organizer.address) && attendees.length > 0) {
      list.push({ name: organizer.name, address: organizer.address, label: "Organisiert" });
    }
    for (const a of attendees) {
      const response = responseLabel(a.response);
      const label = a.kind === "optional" ? `${response} · optional` : response;
      list.push({ name: a.name, address: a.address, label });
    }
    return list;
  });

  /** Gebuchte Räume und Geräte, durch Kommas getrennt; `null` ohne. */
  protected readonly rooms = computed(() => {
    const names = (this.detail()?.attendees ?? [])
      .filter((a) => a.kind === "resource")
      .map((a) => a.name || a.address)
      .filter(Boolean);
    return names.length > 0 ? names.join(", ") : null;
  });

  /** Erinnerung in Worten; `null` ohne Erinnerung. */
  protected readonly reminder = computed(() => {
    const minutes = this.detail()?.reminderMinutes;
    return minutes === null || minutes === undefined ? null : describeReminder(minutes);
  });
}

import { Component, computed, input, linkedSignal, output, signal } from "@angular/core";

import { CommandError, describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { MailBody } from "../mail/mail-body";
import {
  Attendee,
  CalendarSummary,
  EditScope,
  EventDetail,
  EventResponse,
  EventSummary,
} from "./calendar-api";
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

/** Antwort auf eine Einladung, wie der Detailbereich sie meldet. */
export interface ResponseRequest {
  scope: EditScope;
  response: EventResponse;
  comment: string | null;
  sendResponse: boolean;
}

/** Laufender Schritt einer Aktion im Detailbereich. */
type Step = { kind: "edit" } | { kind: "delete" } | { kind: "respond"; response: EventResponse };

/** Antworten auf eine Einladung; `label` nennt den Text in `calendar.detail`. */
const RESPONSES: {
  response: EventResponse;
  status: string;
  label: "accept" | "tentative" | "decline";
  icon: "check" | "question" | "close";
}[] = [
  { response: "accept", status: "accepted", label: "accept", icon: "check" },
  { response: "tentativelyAccept", status: "tentativelyAccepted", label: "tentative", icon: "question" },
  { response: "decline", status: "declined", label: "decline", icon: "close" },
];

/**
 * Details eines Termins im rechten Bereich der Kalenderansicht, mit
 * Bearbeiten und Löschen für eigene Termine und den Antworten auf Einladungen.
 * Bei Serien fragt jede Aktion, ob sie für diesen Termin oder die ganze Serie gilt.
 */
@Component({
  selector: "app-event-detail",
  imports: [Icon, MailBody, StepFocus],
  templateUrl: "./event-detail.html",
  styleUrl: "./event-detail.css",
})
export class EventDetailPanel {
  protected readonly t = texts.calendar.detail;
  protected readonly scope = texts.calendar.scope;
  protected readonly common = texts.common;

  readonly event = input.required<EventSummary>();
  readonly calendar = input<CalendarSummary | null>(null);
  /** Adresse des Kontos, dem der Kalender gehört; `null`, solange nur eines zu sehen ist. */
  readonly account = input<string | null>(null);
  readonly detail = input<EventDetail | null>(null);
  readonly detailError = input<CommandError | null>(null);
  /** Der Termin lässt sich bearbeiten und löschen (eigener Termin, Kalender beschreibbar). */
  readonly canEdit = input(false);
  /** Auf die Einladung lässt sich antworten. */
  readonly canRespond = input(false);
  /** Fehler der letzten Aktion (löschen, antworten). */
  readonly actionError = input<CommandError | null>(null);
  readonly closed = output<void>();
  readonly linkOpened = output<string>();
  readonly edit = output<EditScope>();
  readonly remove = output<EditScope>();
  readonly respond = output<ResponseRequest>();

  protected readonly responses = RESPONSES;

  /** Begonnene Aktion; ein anderer Termin bricht sie ab. */
  protected readonly step = linkedSignal<string, Step | null>({
    source: () => this.event().id,
    computation: () => null,
  });
  protected readonly comment = signal("");
  protected readonly sendResponse = signal(true);
  protected readonly respondScope = signal<EditScope>("occurrence");

  /** Organisator für „Antwort an … senden“; `null` ohne Namen. */
  protected readonly organizerName = computed(() => {
    const organizer = this.detail()?.organizer;
    return organizer?.name || organizer?.address || null;
  });

  /** Absage an Teilnehmende beim Löschen einer eigenen Besprechung. */
  protected readonly deleteNote = computed(() =>
    this.event().isOrganizer && this.people().length > 0
      ? this.t.deleteNotifies
      : null,
  );

  protected readonly pendingResponse = computed(() => {
    const step = this.step();
    return step?.kind === "respond" ? RESPONSES.find((r) => r.response === step.response)! : null;
  });

  protected beginEdit(): void {
    if (this.event().isRecurring) {
      this.step.set({ kind: "edit" });
    } else {
      this.edit.emit("occurrence");
    }
  }

  protected beginDelete(): void {
    this.step.set({ kind: "delete" });
  }

  protected beginRespond(response: EventResponse): void {
    this.comment.set("");
    this.sendResponse.set(this.detail()?.responseRequested ?? true);
    this.respondScope.set("occurrence");
    this.step.set({ kind: "respond", response });
  }

  protected cancel(): void {
    this.step.set(null);
  }

  protected chooseEdit(scope: EditScope): void {
    this.step.set(null);
    this.edit.emit(scope);
  }

  protected confirmDelete(scope: EditScope): void {
    this.step.set(null);
    this.remove.emit(scope);
  }

  protected sendRespond(event: Event): void {
    event.preventDefault();
    const step = this.step();
    if (step?.kind !== "respond") {
      return;
    }
    this.step.set(null);
    this.respond.emit({
      scope: this.event().isRecurring ? this.respondScope() : "occurrence",
      response: step.response,
      comment: this.comment().trim() || null,
      sendResponse: this.sendResponse(),
    });
  }

  protected commentInput(event: Event): void {
    this.comment.set((event.target as HTMLTextAreaElement).value);
  }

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
      return { text: this.t.cancelled, tone: "cancelled" };
    }
    if (isPendingInvitation(event)) {
      return { text: this.t.pending, tone: "pending" };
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
      list.push({ name: organizer.name, address: organizer.address, label: responseLabel("organizer") });
    }
    for (const a of attendees) {
      const response = responseLabel(a.response);
      const label = a.kind === "optional" ? texts.calendar.optional(response) : response;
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

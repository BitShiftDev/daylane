import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  input,
  output,
  signal,
} from "@angular/core";

import { Clock } from "../../shared/clock";
import { clockLabel, dayKey, minuteOfDay } from "../lane/lane-layout";
import { sendTimes } from "./send-times";

/**
 * „Später senden“ unter dem Formular: Vorschläge und jede andere Zeit. Datum
 * und Uhrzeit sind getrennt, weil WebKitGTK `datetime-local` nur als Textfeld zeigt.
 */
@Component({
  selector: "app-send-later",
  template: `
    <p id="send-later-title">Wann soll die Mail hinausgehen?</p>
    <div class="times">
      @for (time of times(); track time.label) {
        <button type="button" [disabled]="busy()" (click)="picked.emit(time.at)">{{ time.label }}</button>
      }
    </div>
    <div class="other">
      <input
        #date
        type="date"
        aria-label="Tag"
        [value]="other().date"
        [min]="today()"
        (keydown.enter)="choose($event, date.value, time.value)"
      />
      <input
        #time
        type="time"
        aria-label="Uhrzeit"
        [value]="other().time"
        (keydown.enter)="choose($event, date.value, time.value)"
      />
      <button type="button" [disabled]="busy()" (click)="choose($event, date.value, time.value)">
        Zu dieser Zeit senden
      </button>
      <button type="button" class="quiet" (click)="cancelled.emit()">Abbrechen</button>
    </div>
    @if (problem(); as problem) {
      <p class="problem" role="alert">{{ problem }}</p>
    }
    <p class="hint">
      Dafür muss Daylane dann laufen. Sonst geht die Mail beim nächsten Start hinaus.
    </p>
  `,
  styleUrl: "./send-later.css",
  host: { role: "group", "aria-labelledby": "send-later-title" },
})
export class SendLater {
  private readonly clock = inject(Clock);

  /** Die Mail wird gerade abgelegt. */
  readonly busy = input(false);

  readonly picked = output<Date>();
  readonly cancelled = output<void>();

  protected readonly problem = signal<string | null>(null);
  protected readonly today = computed(() => dayKey(this.clock.now()));
  protected readonly times = computed(() => sendTimes(this.clock.now()));

  /** Vorgabe für eine andere Zeit: der erste Vorschlag beim Öffnen. */
  protected readonly other = signal(fields(sendTimes(new Date())[0].at)).asReadonly();

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    // In der Zeitspur steht das Ende eines langen Formulars unter dem Rand.
    afterNextRender(() => host.scrollIntoView?.({ block: "nearest" }));
  }

  protected choose(event: Event, date: string, time: string): void {
    // Enter gälte sonst dem Formular und sendete sofort.
    event.preventDefault();
    const at = new Date(`${date}T${time}`);
    if (Number.isNaN(at.getTime())) {
      this.problem.set("Bitte Tag und Uhrzeit angeben.");
    } else if (at <= new Date()) {
      this.problem.set("Dieser Zeitpunkt ist schon vorbei.");
    } else {
      this.problem.set(null);
      this.picked.emit(at);
    }
  }
}

function fields(at: Date): { date: string; time: string } {
  return { date: dayKey(at), time: clockLabel(minuteOfDay(at)) };
}

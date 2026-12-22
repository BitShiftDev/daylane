import { DestroyRef, Service, inject, signal } from "@angular/core";

const MINUTE_MS = 60_000;

/**
 * Aktuelle Zeit als Signal, das zu jeder vollen Minute weiterrückt. So stimmen
 * Datum und Jetzt-Linie auch, wenn die App über Mitternacht offen bleibt.
 */
@Service()
export class Clock {
  private readonly nowState = signal(new Date());
  readonly now = this.nowState.asReadonly();

  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    this.schedule();
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }

  /** Jedes Mal neu bis zur nächsten Minute, damit sich keine Abweichung aufsummiert. */
  private schedule(): void {
    this.timer = setTimeout(() => {
      this.nowState.set(new Date());
      this.schedule();
    }, MINUTE_MS - (Date.now() % MINUTE_MS));
  }
}

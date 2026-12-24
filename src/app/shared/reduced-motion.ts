import { Service, signal } from "@angular/core";

/** Ob das System um wenig Bewegung bittet. Ein SVG im `<img>` erreicht die Einstellung nicht sicher. */
@Service()
export class ReducedMotion {
  private readonly state = signal(false);
  readonly active = this.state.asReadonly();

  constructor() {
    // jsdom (Tests) kennt kein `matchMedia`.
    const query = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");
    this.state.set(query?.matches ?? false);
    query?.addEventListener("change", (event) => this.state.set(event.matches));
  }
}

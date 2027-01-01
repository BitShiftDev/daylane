import { Signal, linkedSignal } from "@angular/core";

/** Zeilen der Ordnerleiste, auf die sich Mails ziehen lassen. */
export class DropRows {
  /** Zeile unter den gezogenen Mails. */
  readonly over = linkedSignal<unknown, string | null>({
    source: () => this.targets(),
    computation: () => null,
  });

  /** `targets` sind die möglichen Ziele; `null`, solange nichts gezogen wird. */
  constructor(
    private readonly targets: Signal<ReadonlySet<string> | null>,
    private readonly dropped: (id: string) => void,
  ) {}

  /** Gerade wird etwas gezogen, das hier nicht hin kann. */
  refuses(id: string): boolean {
    const targets = this.targets();
    return targets !== null && !targets.has(id);
  }

  dragOver(event: DragEvent, id: string): void {
    if (this.targets()?.has(id)) {
      event.preventDefault();
      this.over.set(id);
    }
  }

  leave(id: string): void {
    if (this.over() === id) {
      this.over.set(null);
    }
  }

  drop(event: DragEvent, id: string): void {
    if (this.targets()?.has(id)) {
      event.preventDefault();
      this.dropped(id);
    }
  }
}

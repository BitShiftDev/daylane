import { Signal, computed, linkedSignal, signal } from "@angular/core";

import type { MailListEntry } from "../mail/mail-store";

/**
 * Mehrfachauswahl und aktive Zeile einer Mailliste der neuen Oberfläche.
 * `order` sind die sichtbaren Zeilen in der Reihenfolge der Tastatur; was
 * daraus verschwindet, ist auch nicht mehr ausgewählt.
 */
export class RowSelection {
  private readonly activeState = signal<string | null>(null);
  /** Zeile, in der man zuletzt war; dorthin kehrt der Fokus zurück. */
  readonly active = this.activeState.asReadonly();

  private readonly keys: ReturnType<typeof linkedSignal<ReadonlySet<string>>>;
  readonly checked: Signal<ReadonlySet<string>>;
  readonly entries: Signal<MailListEntry[]>;
  /** Ausgangszeile für Umschalt+Klick und Umschalt+Pfeil. */
  private anchor: string | null = null;

  constructor(readonly order: Signal<MailListEntry[]>) {
    this.keys = linkedSignal<MailListEntry[], ReadonlySet<string>>({
      source: order,
      computation: (rows, previous) => {
        const before = previous?.value ?? new Set<string>();
        return new Set(rows.filter((e) => before.has(e.key)).map((e) => e.key));
      },
    });
    this.checked = this.keys.asReadonly();
    this.entries = computed(() => order().filter((e) => this.keys().has(e.key)));
  }

  setActive(key: string | null): void {
    this.activeState.set(key);
  }

  toggle(key: string): void {
    this.anchor = key;
    this.keys.update((keys) => {
      const next = new Set(keys);
      if (!next.delete(key)) {
        next.add(key);
      }
      return next;
    });
  }

  /** Wählt von der Ausgangszeile bis `key`. */
  extendTo(key: string): void {
    const keys = this.order().map((e) => e.key);
    this.anchor = this.anchor && keys.includes(this.anchor) ? this.anchor : (this.active() ?? key);
    const to = keys.indexOf(key);
    const start = keys.indexOf(this.anchor);
    const from = start === -1 ? to : start;
    this.keys.set(new Set(keys.slice(Math.min(from, to), Math.max(from, to) + 1)));
  }

  selectAll(): void {
    this.keys.set(new Set(this.order().map((e) => e.key)));
  }

  clear(): void {
    this.anchor = null;
    this.keys.set(new Set());
  }

  /** Merkt vor dem Wegräumen von `keys` die Zeile vor, die danach den Fokus bekommt. */
  passOn(keys: ReadonlySet<string>): void {
    const order = this.order();
    const first = order.findIndex((e) => keys.has(e.key));
    const remains = (e: MailListEntry) => !keys.has(e.key);
    // Eingeplante stehen nicht in der Liste; dann gibt es keine nächste Zeile.
    const next =
      first === -1
        ? undefined
        : (order.slice(first).find(remains) ?? order.slice(0, first).reverse().find(remains));
    this.activeState.set(next?.key ?? null);
  }

  /** Nächste oder vorige Zeile nach `key`; ohne `key` in der Liste die erste bzw. letzte. */
  adjacent(key: string | null, offset: 1 | -1): MailListEntry | undefined {
    const order = this.order();
    const index = order.findIndex((e) => e.key === key);
    return index === -1 ? order.at(offset > 0 ? 0 : -1) : order[index + offset];
  }
}

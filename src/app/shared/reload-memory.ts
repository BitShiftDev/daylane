import { DestroyRef, Service, inject } from "@angular/core";

const KEY = "daylane.keptOverReload";

/** Liest, was vor dem Neuladen da war, und vergisst es; es gilt nur für das eine Mal. */
function takeKept(): Map<string, unknown> {
  try {
    const text = sessionStorage.getItem(KEY);
    sessionStorage.removeItem(KEY);
    return new Map(Object.entries(JSON.parse(text ?? "{}") as Record<string, unknown>));
  } catch {
    return new Map();
  }
}

/**
 * Trägt über ein Neuladen der Oberfläche, was sonst verloren ginge, ohne dass
 * jemand danach gefragt werden müsste. Wer etwas zu behalten hat, meldet sich mit
 * `keepOverReload`; `save` gehört unmittelbar vor das Neuladen.
 */
@Service()
export class ReloadMemory {
  private readonly kept = takeKept();
  private readonly sources = new Set<{ name: string; value: () => unknown }>();

  /** Meldet eine Quelle an; der Rückgabewert meldet sie wieder ab. */
  add(name: string, value: () => unknown): () => void {
    const source = { name, value };
    this.sources.add(source);
    return () => this.sources.delete(source);
  }

  take(name: string): unknown {
    const value = this.kept.get(name) ?? null;
    this.kept.delete(name);
    return value;
  }

  save(): void {
    const values = [...this.sources].map(({ name, value }) => [name, value()] as const);
    try {
      sessionStorage.setItem(KEY, JSON.stringify(Object.fromEntries(values)));
    } catch {
      // Dann beginnt die Oberfläche von vorn wie bei jedem Start.
    }
  }
}

/**
 * Behält `value` über das nächste Neuladen und liefert, was davor da war; `null`,
 * wenn es nichts gab. Der Wert muss sich als JSON schreiben lassen. Aufruf im
 * Store oder in der Komponente beim Anlegen.
 */
export function keepOverReload<T>(name: string, value: () => T | null): T | null {
  const memory = inject(ReloadMemory);
  inject(DestroyRef).onDestroy(memory.add(name, value));
  return memory.take(name) as T | null;
}

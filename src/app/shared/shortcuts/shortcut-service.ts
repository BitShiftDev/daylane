import { DOCUMENT, DestroyRef, Service, inject, signal } from "@angular/core";

import { isTypingTarget, matchesChord, worksWhileTyping } from "./key-chord";
import { SHORTCUTS, ShortcutDefinition, ShortcutId } from "./shortcut-catalog";

/**
 * Führt ein Kürzel aus. `false` heißt „gerade nicht zuständig“: Dann darf ein
 * älterer Eintrag es versuchen, sonst bleibt die Taste beim Browser.
 */
export type ShortcutHandler = (event: KeyboardEvent) => boolean | void;

export type ShortcutHandlers = Partial<Record<ShortcutId, ShortcutHandler>>;

const DEFINITIONS = Object.entries(SHORTCUTS) as [ShortcutId, ShortcutDefinition][];

/**
 * Tastenkürzel der ganzen App. Ein Listener am Dokument (und an jedem
 * Mail-iframe) sucht das passende Kürzel im Register und gibt es an die
 * zuletzt angemeldeten Handler weiter; so gewinnt die Werkzeugleiste der
 * gewählten Mail vor der Mailansicht. Ohne Strg wirkt nichts in
 * Eingabefeldern oder im Editor, und was ein Feld selbst schon behandelt hat
 * (`defaultPrevented`), bleibt dort.
 */
@Service()
export class ShortcutService {
  private readonly document = inject(DOCUMENT);
  private registrations: ShortcutHandlers[] = [];

  private readonly helpState = signal(false);
  /** Die Übersicht der Kürzel ist offen; dann wirkt nur „?“ zum Schließen. */
  readonly helpOpen = this.helpState.asReadonly();

  constructor() {
    const listener = (event: KeyboardEvent) => this.dispatch(event);
    this.document.addEventListener("keydown", listener);
    inject(DestroyRef).onDestroy(() => this.document.removeEventListener("keydown", listener));
  }

  /** Meldet Handler an; die Rückgabe meldet sie wieder ab. */
  register(handlers: ShortcutHandlers): () => void {
    this.registrations = [...this.registrations, handlers];
    return () => {
      this.registrations = this.registrations.filter((h) => h !== handlers);
    };
  }

  /**
   * Hört auch auf Tasten in einem weiteren Dokument, etwa dem eines
   * Mail-iframes; dorthin geht der Fokus, wenn man in den Mailtext klickt.
   * Der Listener vergeht mit dem Dokument.
   */
  listenTo(doc: Document): void {
    doc.addEventListener("keydown", (event) => this.dispatch(event));
  }

  setHelpOpen(open: boolean): void {
    this.helpState.set(open);
  }

  /** Sucht und führt das Kürzel aus; `true`, wenn eins gegriffen hat. */
  dispatch(event: KeyboardEvent): boolean {
    if (event.defaultPrevented || event.isComposing) {
      return false;
    }
    const typing = isTypingTarget(event.target);
    for (const [id, definition] of DEFINITIONS) {
      const chord = definition.keys.find((k) => matchesChord(event, k));
      if (!chord || (typing && !worksWhileTyping(chord))) {
        continue;
      }
      if ((event.repeat && !definition.repeat) || (this.helpState() && id !== "help")) {
        continue;
      }
      if (this.run(id, event)) {
        event.preventDefault();
        return true;
      }
    }
    return false;
  }

  /** Tut, was ein Kürzel gerade täte, etwa für einen Befehl aus der Suche. */
  trigger(id: ShortcutId): boolean {
    return this.run(id, new KeyboardEvent("keydown"));
  }

  private run(id: ShortcutId, event: KeyboardEvent): boolean {
    for (let i = this.registrations.length - 1; i >= 0; i--) {
      const handler = this.registrations[i][id];
      if (handler && handler(event) !== false) {
        return true;
      }
    }
    return false;
  }
}

/**
 * Meldet Handler für die Lebensdauer der Komponente an, die das aufruft
 * (nur im Injection Context, etwa als Feld oder im Konstruktor).
 */
export function registerShortcuts(handlers: ShortcutHandlers): void {
  const stop = inject(ShortcutService).register(handlers);
  inject(DestroyRef).onDestroy(stop);
}

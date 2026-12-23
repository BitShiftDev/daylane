import { Signal, computed, signal } from "@angular/core";

/**
 * Eingaben in einem offenen Formular, die noch nicht gespeichert sind. Der
 * Store hält sie, damit sie einen Wechsel des Bereichs überstehen: Das
 * Formular verschwindet dabei und entsteht danach neu.
 */
export class FormDraft<Editor extends object, Model> {
  private readonly state = signal<{ editor: Editor; model: Model } | null>(null);

  /** Für das offene Formular gibt es ungespeicherte Eingaben. */
  readonly unsaved: Signal<boolean>;

  /** `open` ist das gerade offene Formular; Eingaben eines früheren zählen nicht. */
  constructor(open: Signal<Editor | null>) {
    this.unsaved = computed(() => {
      const editor = open();
      return editor !== null && this.state()?.editor === editor;
    });
  }

  /** Eingaben zu `editor`; `null`, wenn es keine gibt. */
  read(editor: Editor): Model | null {
    const draft = this.state();
    return draft?.editor === editor ? draft.model : null;
  }

  /** Dasselbe Formular heißt jetzt `to`; seine Eingaben gehen mit. */
  move(from: Editor, to: Editor): void {
    this.state.update((draft) => (draft?.editor === from ? { ...draft, editor: to } : draft));
  }

  /** Merkt sich `model`, sofern es vom Ausgangsstand `initial` abweicht. */
  update(editor: Editor, model: Model, initial: Model): void {
    const changed = JSON.stringify(model) !== JSON.stringify(initial);
    this.state.set(changed ? { editor, model } : null);
  }
}

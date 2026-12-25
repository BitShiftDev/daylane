import { Signal, WritableSignal, computed, signal } from "@angular/core";

/**
 * Eingaben in Formularen, die noch nicht gespeichert sind. Der Store hält sie,
 * damit sie einen Wechsel des Bereichs oder Kontos überstehen: Das Formular
 * verschwindet dabei und entsteht danach neu.
 */
export class FormDraft<Editor extends object, Model> {
  /** Je Formular; was zu einem geschlossenen gehört, verschwindet mit ihm. */
  private readonly drafts = new WeakMap<Editor, WritableSignal<Model | null>>();

  /** Für das offene Formular gibt es ungespeicherte Eingaben. */
  readonly unsaved: Signal<boolean>;

  /** `open` ist das gerade offene Formular; Eingaben eines früheren zählen nicht. */
  constructor(open: Signal<Editor | null>) {
    this.unsaved = computed(() => this.isUnsaved(open()));
  }

  /** Ob es zu `editor` ungespeicherte Eingaben gibt; auch zu einem, das gerade nicht zu sehen ist. */
  isUnsaved(editor: Editor | null): boolean {
    return editor !== null && this.of(editor)() !== null;
  }

  /** Eingaben zu `editor`; `null`, wenn es keine gibt. */
  read(editor: Editor): Model | null {
    return this.of(editor)();
  }

  /** Dasselbe Formular heißt jetzt `to`; seine Eingaben gehen mit. */
  move(from: Editor, to: Editor): void {
    this.of(to).set(this.read(from));
  }

  /** Merkt sich `model`, sofern es vom Ausgangsstand `initial` abweicht. */
  update(editor: Editor, model: Model, initial: Model): void {
    const changed = JSON.stringify(model) !== JSON.stringify(initial);
    this.of(editor).set(changed ? model : null);
  }

  private of(editor: Editor): WritableSignal<Model | null> {
    let draft = this.drafts.get(editor);
    if (!draft) {
      draft = signal(null);
      this.drafts.set(editor, draft);
    }
    return draft;
  }
}

import { Component, ElementRef, Service, effect, inject, signal, viewChild } from "@angular/core";

import { texts } from "../texts/texts";

/** Offene Rückfrage, bevor Eingaben verloren gehen. */
interface Question {
  /** Was noch nicht gespeichert ist, etwa „Der Termin“ (`texts.common.unsaved`). */
  what: string;
  proceed: () => void;
}

/** Fragt nach, bevor ein Formular mit ungespeicherten Eingaben verschwindet. */
@Service()
export class UnsavedQuestion {
  private readonly state = signal<Question | null>(null);
  readonly question = this.state.asReadonly();

  /** Führt `proceed` sofort aus oder, sind Eingaben `unsaved`, erst nach „Verwerfen“. */
  ask(unsaved: boolean, what: string, proceed: () => void): void {
    if (unsaved) {
      this.state.set({ what, proceed });
    } else {
      proceed();
    }
  }

  discard(): void {
    const question = this.state();
    this.state.set(null);
    question?.proceed();
  }

  keep(): void {
    this.state.set(null);
  }
}

/** Fenster zu `UnsavedQuestion`; Esc arbeitet weiter am Formular. */
@Component({
  selector: "app-unsaved-question",
  template: `
    @if (unsaved.question(); as question) {
      <dialog
        #dialog
        aria-labelledby="unsaved-title"
        aria-describedby="unsaved-note"
        (cancel)="keep($event)"
        (keydown)="$event.stopPropagation()"
      >
        <h2 id="unsaved-title">{{ t.title }}</h2>
        <p id="unsaved-note">{{ t.note(question.what) }}</p>
        <div class="buttons">
          <button type="button" class="primary" (click)="keep($event)">{{ t.keep }}</button>
          <button type="button" (click)="discard()">{{ discardLabel }}</button>
        </div>
      </dialog>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    dialog {
      width: min(26rem, calc(100vw - 2rem));
      padding: 1.3rem 1.5rem;
      border: 1px solid var(--line);
      border-radius: 14px;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 12px 40px color-mix(in srgb, var(--shadow) 25%, transparent);
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 20%, transparent);
    }
    h2,
    p {
      margin: 0;
    }
    h2 {
      font-size: 1.25rem;
    }
    p {
      margin-top: 0.5rem;
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
      margin-top: 1.2rem;
    }
  `,
})
export class UnsavedQuestionDialog {
  protected readonly t = texts.common.unsaved;
  protected readonly discardLabel = texts.common.discard;
  protected readonly unsaved = inject(UnsavedQuestion);
  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");

  constructor() {
    effect(() => {
      const dialog = this.dialog()?.nativeElement;
      if (!dialog || dialog.open) {
        return;
      }
      // jsdom kennt `showModal` nicht; dort genügt das Attribut.
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
    });
  }

  protected keep(event: Event): void {
    event.preventDefault();
    this.close();
    this.unsaved.keep();
  }

  protected discard(): void {
    this.close();
    this.unsaved.discard();
  }

  /** Schließen gibt den Fokus dorthin zurück, wo er vorher war; Entfernen allein nicht. */
  private close(): void {
    const dialog = this.dialog()?.nativeElement;
    if (typeof dialog?.close === "function") {
      dialog.close();
    }
  }
}

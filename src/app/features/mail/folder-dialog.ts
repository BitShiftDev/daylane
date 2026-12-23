import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  linkedSignal,
  viewChild,
} from "@angular/core";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { FolderChanges, FolderLoss } from "./folder-changes";

/** Längster Name, den der Rust-Kern annimmt. */
const MAX_NAME_LENGTH = 255;

/** Fenster zu `FolderChanges`: Name eines Ordners oder die Rückfrage vor dem Löschen. */
@Component({
  selector: "app-folder-dialog",
  template: `
    @if (changes.task(); as task) {
      <dialog
        #dialog
        aria-labelledby="folder-dialog-title"
        (cancel)="cancel($event)"
        (keydown)="$event.stopPropagation()"
      >
        <form (submit)="submit($event)">
          <h2 id="folder-dialog-title">{{ title() }}</h2>
          @if (task.kind === "delete") {
            <p>{{ consequence() }}</p>
            @if (changes.loss(); as loss) {
              @if (loss.rules.length > 0) {
                <div class="rules">
                  <p>{{ rulesText(loss, task.forever) }}</p>
                  <ul>
                    @for (rule of loss.rules; track $index) {
                      <li>{{ rule }}</li>
                    }
                  </ul>
                </div>
              }
            }
          } @else {
            <label for="folder-name">Name</label>
            <input
              #name
              id="folder-name"
              type="text"
              autocomplete="off"
              [maxLength]="maxLength"
              [value]="initialName()"
              [attr.aria-invalid]="error() ? 'true' : null"
              [attr.aria-describedby]="error() ? 'folder-error' : null"
            />
          }
          @if (error(); as error) {
            <p id="folder-error" class="error" role="alert">{{ describeError(error) }}</p>
          }
          <div class="buttons">
            @if (task.kind === "delete") {
              <button
                type="submit"
                class="danger"
                [disabled]="busy() || changes.loss() === null"
              >
                {{ task.forever ? "Endgültig löschen" : "Löschen" }}
              </button>
            } @else {
              <button type="submit" class="primary" [disabled]="busy()">
                {{ task.kind === "create" ? "Anlegen" : "Umbenennen" }}
              </button>
            }
            <button #cancelButton type="button" (click)="cancel($event)">Abbrechen</button>
          </div>
        </form>
      </dialog>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    dialog {
      width: min(28rem, calc(100vw - 2rem));
      max-height: calc(100vh - 2rem);
      padding: 1.3rem 1.5rem;
      overflow-y: auto;
      border: 1px solid var(--line);
      border-radius: 14px;
      background: var(--bg);
      color: var(--text);
      box-shadow: 0 12px 40px color-mix(in srgb, var(--shadow) 25%, transparent);
    }
    dialog::backdrop {
      background: color-mix(in srgb, var(--scrim) 20%, transparent);
    }
    form {
      display: grid;
      gap: 0.7rem;
    }
    h2,
    p,
    ul {
      margin: 0;
    }
    h2 {
      font-size: 1.25rem;
      overflow-wrap: anywhere;
    }
    p,
    li {
      line-height: 1.45;
      overflow-wrap: anywhere;
    }
    label {
      font-weight: 600;
    }
    input {
      min-width: 0;
      padding: 0.45rem 0.6rem;
      border: 1px solid var(--line);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
      font: inherit;
    }
    input:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 1px;
    }
    input[aria-invalid="true"] {
      border-color: var(--error-fg);
    }
    .rules {
      display: grid;
      gap: 0.4rem;
    }
    ul {
      padding-left: 1.2rem;
    }
    li {
      font-weight: 600;
    }
    .error {
      padding: 0.5rem 0.75rem;
      border-radius: 6px;
      background: var(--error-bg);
      color: var(--error-fg);
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
      margin-top: 0.5rem;
    }
    .danger {
      border-color: var(--error-fg);
      background: var(--error-bg);
      color: var(--error-fg);
    }
    :host-context([data-layout="lane"]) .buttons button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class FolderDialog {
  protected readonly changes = inject(FolderChanges);

  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");
  private readonly name = viewChild<ElementRef<HTMLInputElement>>("name");
  private readonly cancelButton = viewChild<ElementRef<HTMLButtonElement>>("cancelButton");

  protected readonly maxLength = MAX_NAME_LENGTH;
  protected readonly describeError = describeError;

  protected readonly busy = linkedSignal<unknown, boolean>({
    source: this.changes.task,
    computation: () => false,
  });
  protected readonly error = linkedSignal<unknown, CommandError | null>({
    source: this.changes.task,
    computation: () => null,
  });

  protected readonly title = computed(() => {
    const task = this.changes.task();
    switch (task?.kind) {
      case "create":
        return task.parent ? `Neuer Ordner in „${task.parent.name}“` : "Neuer Ordner";
      case "rename":
        return `„${task.folder.name}“ umbenennen`;
      case "delete":
        return task.forever
          ? `„${task.folder.name}“ endgültig löschen?`
          : `„${task.folder.name}“ löschen?`;
      default:
        return "";
    }
  });

  protected readonly initialName = computed(() => {
    const task = this.changes.task();
    return task?.kind === "rename" ? task.folder.name : "";
  });

  protected readonly consequence = computed(() => {
    const task = this.changes.task();
    const loss = this.changes.loss();
    if (task?.kind !== "delete" || !loss) {
      return "Regeln werden geprüft …";
    }
    const what = `Der Ordner ${contents(loss)}`;
    return task.forever
      ? `${what} verschwindet auch aus Outlook. Das lässt sich in Daylane nicht rückgängig machen.`
      : `${what} kommt in „Gelöschte Elemente“. Von dort lässt er sich zurückholen.`;
  });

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
      const name = this.name()?.nativeElement;
      name?.select();
      (name ?? this.cancelButton()?.nativeElement)?.focus();
    });
  }

  protected rulesText({ rules }: FolderLoss, forever: boolean): string {
    const which =
      rules.length === 1
        ? "Diese Regel verschiebt Mails hierher und hält danach an"
        : "Diese Regeln verschieben Mails hierher und halten danach an";
    return forever
      ? `${which}, bis du einen anderen Ordner wählst. Die Mails bleiben so lange im Posteingang:`
      : `${which}, bis du einen anderen Ordner wählst oder diesen zurückholst. Die Mails bleiben so lange im Posteingang:`;
  }

  protected async submit(event: Event): Promise<void> {
    event.preventDefault();
    if (this.busy()) {
      return;
    }
    const task = this.changes.task();
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.changes.finish(this.name()?.nativeElement.value ?? "");
      if (task === this.changes.task()) {
        this.close();
      }
    } catch (error) {
      if (task === this.changes.task()) {
        this.error.set(toCommandError(error));
        this.busy.set(false);
        this.name()?.nativeElement.focus();
      }
    }
  }

  protected cancel(event: Event): void {
    event.preventDefault();
    this.close();
  }

  private close(): void {
    // Vor dem Entfernen: So gibt der Browser den Fokus dorthin zurück, wo er war.
    this.dialog()?.nativeElement.close?.();
    this.changes.close();
  }
}

/** Etwa „mit 12 Mails und 2 Unterordnern“. */
function contents({ mails, subfolders }: FolderLoss): string {
  const parts = [
    mails === 0 ? "ohne Mails" : `mit ${mails === 1 ? "1 Mail" : `${mails} Mails`}`,
    ...(subfolders === 0
      ? []
      : [`${mails === 0 ? "mit " : ""}${subfolders === 1 ? "1 Unterordner" : `${subfolders} Unterordnern`}`]),
  ];
  return parts.join(" und ");
}

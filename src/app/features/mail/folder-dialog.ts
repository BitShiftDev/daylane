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
import { texts } from "../../texts/texts";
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
            <label for="folder-name">{{ t.name }}</label>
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
                {{ task.forever ? actions.deleteForever : actions.delete }}
              </button>
            } @else {
              <button type="submit" class="primary" [disabled]="busy()">
                {{ task.kind === "create" ? t.create : t.rename }}
              </button>
            }
            <button #cancelButton type="button" (click)="cancel($event)">{{ cancelLabel }}</button>
          </div>
        </form>
      </dialog>
    }
  `,
  styleUrl: "./mail-dialog.css",
})
export class FolderDialog {
  protected readonly t = texts.mail.folders.dialog;
  protected readonly actions = texts.mail.actions;
  protected readonly cancelLabel = texts.common.cancel;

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
        return task.parent ? this.t.createInTitle(task.parent.name) : this.t.createTitle;
      case "rename":
        return this.t.renameTitle(task.folder.name);
      case "delete":
        return task.forever
          ? this.t.deleteForeverTitle(task.folder.name)
          : this.t.deleteTitle(task.folder.name);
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
      return this.t.checkingRules;
    }
    return task.forever
      ? this.t.goesForever(loss.mails, loss.subfolders)
      : this.t.movesToTrash(loss.mails, loss.subfolders, this.changes.trash());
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
    return forever ? this.t.rulesPauseForever(rules.length) : this.t.rulesPause(rules.length);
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

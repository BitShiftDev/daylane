import { Component, inject, input, signal } from "@angular/core";

import { type CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { MailApi, type SavedFile } from "../mail/mail-api";
import { RulesApi } from "./rules-api";

/** Knopf „Als Datei sichern“ mit dem Ergebnis daneben. */
@Component({
  selector: "app-rule-backup",
  imports: [Icon],
  template: `
    <button type="button" class="save" [attr.aria-disabled]="saving()" (click)="save()">
      <dl-icon name="download" [size]="16" />
      {{ label() }}
    </button>
    <span class="result" role="status">
      @if (file(); as saved) {
        {{ t.saved(saved.name) }}
      }
    </span>
    @if (file(); as saved) {
      <button type="button" class="quiet" (click)="reveal(saved)">{{ showInFolder }}</button>
    }
    @if (error(); as error) {
      <span class="error" role="alert">{{ describeError(error) }}</span>
    }
  `,
  styles: `
    :host {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.4rem 0.6rem;
    }
    .save {
      display: inline-flex;
      align-items: center;
      gap: 0.45rem;
    }
    /* Nicht ausgeblendet, sonst sagen Screenreader den Text nicht an. */
    .result:empty {
      position: absolute;
    }
    .result {
      overflow-wrap: anywhere;
    }
    .error {
      color: var(--error-fg);
    }
    :host-context([data-layout="lane"]) button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class RuleBackup {
  protected readonly t = texts.rules.backup;
  protected readonly showInFolder = texts.mail.attachments.showInFolder;

  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly mailApi = inject(MailApi);

  readonly label = input(texts.rules.backup.save);
  /** Konto, dessen Regeln in die Datei kommen; ohne Angabe das gezeigte. */
  readonly accountId = input<string>();

  protected readonly saving = signal(false);
  protected readonly file = signal<SavedFile | null>(null);
  protected readonly error = signal<CommandError | null>(null);
  protected readonly describeError = describeError;

  protected async save(): Promise<void> {
    if (this.saving()) {
      return;
    }
    this.saving.set(true);
    this.file.set(null);
    await this.attempt(async () =>
      this.file.set(
        await this.api.exportRules(this.accountId() ?? this.session.requireAccountId()),
      ),
    );
    this.saving.set(false);
  }

  protected reveal(file: SavedFile): Promise<void> {
    return this.attempt(() => this.mailApi.openSavedFile(file.path, true));
  }

  private async attempt(action: () => Promise<void>): Promise<void> {
    this.error.set(null);
    try {
      await action();
    } catch (error) {
      this.error.set(toCommandError(error));
    }
  }
}

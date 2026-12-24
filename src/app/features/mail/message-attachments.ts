import { Component, computed, inject, input, resource, signal } from "@angular/core";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { formatSize } from "./file-size";
import { MailApi, RemoteAttachment, SavedFile } from "./mail-api";
import { resourceError } from "./mail-store";

/** Zustand eines Anhangs nach „Speichern“. */
type SaveResult =
  | { state: "saving" }
  | { state: "saved"; file: SavedFile }
  | { state: "failed"; error: CommandError };

/**
 * Anhänge einer empfangenen Mail. Die Liste kommt beim Anbieter; „Speichern“
 * legt die Datei im Download-Ordner ab, danach lässt sie sich öffnen oder im
 * Dateimanager zeigen.
 */
@Component({
  selector: "app-message-attachments",
  imports: [Icon],
  template: `
    @if (list.hasValue()) {
      @if (list.value().length > 0) {
        <ul [attr.aria-label]="t.title">
          @for (a of list.value(); track a.id) {
            @let result = results()[a.id];
            <li>
              <dl-icon name="attachment" [size]="14" />
              <span class="name" [title]="a.name">{{ a.name }}</span>
              @if (a.kind === "reference") {
                <span class="muted">{{ t.cloudLink }}</span>
              } @else {
                <span class="muted">{{ formatSize(a.size) }}</span>
                @switch (result?.state) {
                  @case ("saving") {
                    <span class="muted" aria-busy="true">{{ common.saving }}</span>
                  }
                  @case ("saved") {
                    @if (savedFile(a.id); as file) {
                      @if (file.canOpen) {
                        <button type="button" class="quiet" (click)="open(file, false)">
                          {{ t.open }}
                        </button>
                      }
                      <button type="button" class="quiet" (click)="open(file, true)">
                        <dl-icon name="folder" [size]="14" />
                        {{ t.showInFolder }}
                      </button>
                    }
                  }
                  @default {
                    <button type="button" class="quiet" (click)="save(a)">
                      <dl-icon name="download" [size]="14" />
                      {{ common.save }}
                      <span class="visually-hidden">{{ a.name }}</span>
                    </button>
                  }
                }
              }
            </li>
          }
        </ul>
      }
    } @else if (problem(); as p) {
      <p class="muted problem">{{ p }}</p>
    }
    @if (message(); as m) {
      <p class="notice" role="status">{{ m }}</p>
    }
  `,
  styleUrl: "./message-attachments.css",
})
export class MessageAttachments {
  protected readonly t = texts.mail.attachments;
  protected readonly common = texts.common;

  readonly accountId = input.required<string>();
  readonly messageId = input.required<string>();
  /**
   * Der Anbieter meldet Anhänge. Dateien, die nur als eingebettet markiert
   * sind, meldet er nicht; die Liste fragt deshalb immer nach, sagt aber nur
   * dann, dass sie fehlt, wenn etwas zu erwarten war.
   */
  readonly announced = input(true);

  private readonly api = inject(MailApi);

  protected readonly list = resource({
    params: () => ({ accountId: this.accountId(), messageId: this.messageId() }),
    loader: ({ params }) => this.api.messageAttachments(params.accountId, params.messageId),
  });

  protected readonly results = signal<Record<string, SaveResult>>({});
  protected readonly formatSize = formatSize;

  protected readonly problem = computed(() => {
    const error = resourceError(this.list.error());
    if (!error || !this.announced()) {
      return null;
    }
    return error.kind === "network"
      ? this.t.offline
      : this.t.failed(describeError(error));
  });

  /** Letzte Meldung zu Speichern oder Öffnen. */
  protected readonly message = computed(() => {
    for (const result of Object.values(this.results())) {
      if (result.state === "failed") {
        return describeError(result.error);
      }
    }
    return null;
  });

  protected savedFile(id: string): SavedFile | null {
    const result = this.results()[id];
    return result?.state === "saved" ? result.file : null;
  }

  protected async save(attachment: RemoteAttachment): Promise<void> {
    this.setResult(attachment.id, { state: "saving" });
    try {
      const file = await this.api.saveAttachment(
        this.accountId(),
        this.messageId(),
        attachment,
      );
      this.setResult(attachment.id, { state: "saved", file });
    } catch (error) {
      this.setResult(attachment.id, { state: "failed", error: toCommandError(error) });
    }
  }

  protected async open(file: SavedFile, reveal: boolean): Promise<void> {
    try {
      await this.api.openSavedFile(file.path, reveal);
    } catch (error) {
      this.results.update((r) => ({
        ...r,
        [`open:${file.path}`]: { state: "failed", error: toCommandError(error) },
      }));
    }
  }

  private setResult(id: string, result: SaveResult): void {
    this.results.update((r) => ({ ...r, [id]: result }));
  }
}

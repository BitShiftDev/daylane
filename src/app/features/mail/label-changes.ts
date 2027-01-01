import { Service, computed, inject, linkedSignal, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { LabelForm, editOf, formOf, newForm, toNewLabel } from "./label-form";
import { LabelLoss, MailApi } from "./mail-api";
import { MailActionsStore } from "./mail-actions-store";
import { MailLabel, MailLabelStore } from "./mail-label-store";
import { MailStore } from "./mail-store";

/** Was das Fenster zu Labels gerade fragt. */
export type LabelTask = { accountId: string } & (
  | {
      kind: "create";
      parentId: string | null;
      /** Vorgabe für den Namen. */
      name: string;
      /** Bekommt die ID, sobald das Label angelegt und das Fenster zu ist. */
      created?: (id: string) => void;
    }
  | { kind: "edit"; label: MailLabel }
  | { kind: "delete"; label: MailLabel }
);

/**
 * Labels anlegen, ändern, ausblenden und löschen. Das geht direkt an Gmail und nur mit
 * Verbindung; die Fragen dazu stellt `LabelDialog`.
 */
@Service()
export class LabelChanges {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly labels = inject(MailLabelStore);
  private readonly session = inject(SessionStore);

  /** Das gezeigte Konto hat Labels. */
  readonly possible = computed(() => this.session.placesByLabel(this.session.account()?.id ?? ""));

  private readonly taskState = linkedSignal<unknown, LabelTask | null>({
    source: () => this.session.view(),
    computation: () => null,
  });
  readonly task = this.taskState.asReadonly();

  private readonly errorState = linkedSignal<unknown, CommandError | null>({
    source: this.taskState,
    computation: () => null,
  });
  /** Warum die offene Aufgabe scheiterte. */
  readonly error = this.errorState.asReadonly();

  private readonly lossState = linkedSignal<unknown, LabelLoss | null>({
    source: this.taskState,
    computation: () => null,
  });
  /** Was ein Löschen träfe; `null`, bis Gmail es gezählt hat. */
  readonly loss = this.lossState.asReadonly();

  private readonly filledState = signal<{ id: string } | null>(null);
  /** Label, unter dem zuletzt eines dazukam; jedes Mal ein neues Objekt. */
  readonly filled = this.filledState.asReadonly();

  /** Öffnet das Fenster für `task`. */
  start(task: LabelTask): void {
    if (!this.session.placesByLabel(task.accountId)) {
      return;
    }
    this.taskState.set(task);
    if (task.kind === "delete") {
      void this.count(task);
    }
  }

  close(): void {
    this.taskState.set(null);
  }

  /** Was im Fenster zu Beginn steht. */
  initialForm(task: LabelTask): LabelForm {
    return task.kind === "create"
      ? newForm(task.name, task.parentId)
      : formOf(task.label, this.labels.of(task.accountId));
  }

  /**
   * Führt die offene Aufgabe aus und ruft dann `close`; beim Ändern geht nur hinaus, was nicht
   * mehr `before` ist. Scheitert es, bleibt das Fenster offen, und `error` nennt den Grund.
   */
  async finish(before: LabelForm, after: LabelForm, close: () => void): Promise<void> {
    const task = this.taskState();
    if (!task) {
      return;
    }
    this.errorState.set(null);
    let createdId: string | null;
    try {
      createdId = await this.run(task, before, after);
    } catch (error) {
      if (task === this.taskState()) {
        this.errorState.set(toCommandError(error));
        if (task.kind === "delete") {
          void this.count(task);
        }
      }
      return;
    } finally {
      // Auch nach einem Fehler: Ein Teil kann schon geschehen sein.
      this.mail.refresh();
    }
    if (task === this.taskState()) {
      close();
    }
    if (task.kind === "create" && createdId !== null) {
      task.created?.(createdId);
    }
  }

  /** Gibt die ID eines neuen Labels zurück. */
  private async run(task: LabelTask, before: LabelForm, after: LabelForm): Promise<string | null> {
    const { accountId } = task;
    switch (task.kind) {
      case "create": {
        const id = await this.api.createLabel(accountId, toNewLabel(after));
        // Wer es gleich vergibt, braucht schon seinen Namen. Angelegt ist es auch ohne.
        await this.labels.reread(accountId).catch(() => {});
        this.filledState.set(after.parentId === null ? null : { id: after.parentId });
        return id;
      }
      case "edit": {
        const edit = editOf(before, after, task.label.name);
        if (edit) {
          await this.api.changeLabel(accountId, task.label.id, edit);
        }
        return null;
      }
      case "delete":
        await this.api.deleteLabel(accountId, task.label.id, this.lossState()?.below ?? []);
        return null;
    }
  }

  /** Stellt ein, ob ein Label in der Leiste steht. Ein Fehler steht danach bei denen der Mail-Aktionen. */
  async setShown(accountId: string, { id }: MailLabel, shown: boolean): Promise<void> {
    const sidebar = shown ? "show" : "hide";
    await this.actions.change(() => this.api.changeLabel(accountId, id, { sidebar }), accountId);
  }

  private async count(task: LabelTask & { kind: "delete" }): Promise<void> {
    this.lossState.set(null);
    try {
      const loss = await this.api.labelLoss(task.accountId, task.label.id);
      if (task === this.taskState()) {
        this.lossState.set(loss);
      }
    } catch (error) {
      if (task === this.taskState()) {
        // Was vorher schiefging, sagt mehr als ein zweiter Fehler beim Zählen.
        this.errorState.update((before) => before ?? toCommandError(error));
      }
    }
  }
}

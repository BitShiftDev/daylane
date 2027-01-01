import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  linkedSignal,
  untracked,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { LabelChanges } from "./label-changes";
import { LABEL_COLORS, LabelColorName } from "./label-colors";
import { LabelForm, newForm, parentChoices, sameColor } from "./label-form";
import type { LabelColor } from "./mail-api";
import { MailLabelStore } from "./mail-label-store";

/** Längster Name, den Gmail annimmt, mit allen Ebenen. */
const MAX_NAME_LENGTH = 225;

const COLORS = Object.entries(LABEL_COLORS) as [LabelColorName, LabelColor][];
const VISIBILITIES = ["show", "showIfUnread", "hide"] as const;

interface ColorChoice {
  name: LabelColorName | "none" | "own";
  /** Wie Gmail sie kennt; `null` ohne Farbe. */
  value: LabelColor | null;
  background: string;
  color: string;
}

/**
 * Fenster zu `LabelChanges`: Name, Platz, Farbe und Sichtbarkeit eines Labels oder die
 * Rückfrage vor dem Löschen.
 */
@Component({
  selector: "app-label-dialog",
  imports: [Icon],
  templateUrl: "./label-dialog.html",
  styleUrls: ["./mail-dialog.css", "./label-dialog.css"],
})
export class LabelDialog {
  protected readonly t = texts.mail.labels.dialog;
  protected readonly cancelLabel = texts.common.cancel;
  protected readonly deleteLabel = texts.mail.actions.delete;
  protected readonly maxLength = MAX_NAME_LENGTH;
  protected readonly visibilities = VISIBILITIES;
  protected readonly describeError = describeError;
  protected readonly sameColor = sameColor;

  protected readonly changes = inject(LabelChanges);
  private readonly labels = inject(MailLabelStore);
  private readonly session = inject(SessionStore);

  private readonly dialog = viewChild<ElementRef<HTMLDialogElement>>("dialog");
  private readonly name = viewChild<ElementRef<HTMLInputElement>>("name");
  private readonly cancelButton = viewChild<ElementRef<HTMLButtonElement>>("cancelButton");

  /** Womit das Fenster aufging. Was ein Abruf danach ändert, überschreibt keine Eingabe. */
  private readonly before = computed(() => {
    const task = this.changes.task();
    return task ? untracked(() => this.changes.initialForm(task)) : newForm("", null);
  });
  protected readonly form = linkedSignal<LabelForm>(() => this.before());
  protected readonly busy = linkedSignal<unknown, boolean>({
    source: this.changes.task,
    computation: () => false,
  });

  protected readonly title = computed(() => {
    const task = this.changes.task();
    switch (task?.kind) {
      case "create":
        return this.t.createTitle;
      case "edit":
        return this.t.editTitle(task.label.name);
      case "delete":
        return this.t.deleteTitle(task.label.name);
      default:
        return "";
    }
  });
  /** Nur unter „Alle Konten“. */
  protected readonly account = computed(() => {
    const task = this.changes.task();
    return task && this.session.shownName(task.accountId);
  });

  protected readonly parents = computed(() => {
    const task = this.changes.task();
    return task
      ? parentChoices(
          this.labels.of(task.accountId),
          task.kind === "create" ? null : task.label.id,
        )
      : [];
  });

  /** „Ohne Farbe“, dann eine, die nur im Browser zur Auswahl steht, dann die übrigen. */
  protected readonly colors = computed<ColorChoice[]>(() => {
    const task = this.changes.task();
    const own = this.before().color;
    return [
      { name: "none", value: null, background: "var(--label-bg)", color: "var(--label-fg)" },
      ...(task?.kind === "edit" && own && !COLORS.some(([, color]) => sameColor(color, own))
        ? [
            {
              name: "own" as const,
              value: own,
              background: task.label.background,
              color: task.label.color,
            },
          ]
        : []),
      ...COLORS.map(([name, value]) => ({
        name,
        value,
        background: value.backgroundColor,
        color: value.textColor,
      })),
    ];
  });

  protected readonly consequence = computed(() => {
    const loss = this.changes.loss();
    if (!loss) {
      return this.changes.error() ? null : this.t.counting;
    }
    const { mails, below } = loss;
    return [
      this.t.mailsStay(mails),
      ...(below.length > 0 ? [this.t.belowToo(below.length)] : []),
      this.t.irreversible,
    ].join(" ");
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

  protected isNamed({ name }: ColorChoice): boolean {
    return name === "none" || name === "own";
  }

  protected set(change: Partial<LabelForm>): void {
    this.form.update((form) => ({ ...form, ...change }));
  }

  protected async submit(event: Event): Promise<void> {
    event.preventDefault();
    const task = this.changes.task();
    if (this.busy() || (task?.kind === "delete" && !this.changes.loss())) {
      return;
    }
    this.busy.set(true);
    await this.changes.finish(this.before(), this.form(), () => this.close());
    if (task !== null && task === this.changes.task()) {
      this.busy.set(false);
      this.name()?.nativeElement.focus();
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

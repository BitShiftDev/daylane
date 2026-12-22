import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  signal,
} from "@angular/core";

import { describeError, toCommandError } from "../../shared/command-error";
import { moveTargets } from "../mail/folder-tree";
import type { FolderSummary } from "../mail/mail-api";
import { Place, RuleDraft, draftProblem, toDefinition } from "./rule-draft";
import { RulePreview } from "./rule-preview";
import { RuleTests } from "./rule-tests";
import { Choice, automaticName } from "./rule-text";
import { RulesStore } from "./rules-store";

const PLACES: readonly Choice<Place>[] = [
  { value: "move", label: "in einen Ordner verschieben" },
  { value: "archive", label: "archivieren" },
  { value: "trash", label: "in den Papierkorb" },
  { value: "stay", label: "im Posteingang lassen" },
];

/**
 * Formular für eine Regel, gelesen wie ein Satz: Wenn, Außer, Dann. Darunter
 * steht, welche vorhandenen Mails sie träfe.
 */
@Component({
  selector: "app-rule-editor",
  imports: [RulePreview, RuleTests],
  templateUrl: "./rule-editor.html",
  styleUrl: "./rule-editor.css",
})
export class RuleEditor {
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly store = inject(RulesStore);

  readonly initial = input.required<RuleDraft>();
  readonly folders = input.required<readonly FolderSummary[]>();
  /** ID der gespeicherten Regel, `null` nach „Abbrechen“. */
  readonly closed = output<string | null>();

  protected readonly draft = linkedSignal(() => this.initial());
  /** Es wurde schon versucht zu speichern; erst dann wird Fehlendes angemahnt. */
  protected readonly attempted = signal(false);
  protected readonly saving = signal(false);
  private readonly failure = signal<string | null>(null);

  protected readonly definition = computed(() => toDefinition(this.draft()));
  protected readonly automaticName = computed(() => automaticName(this.definition()));
  protected readonly message = computed(
    () => (this.attempted() ? this.missing() : null) ?? this.failure(),
  );

  /** Was noch fehlt; ein verschwundener Zielordner zählt als nicht gewählt. */
  private readonly missing = computed(() =>
    draftProblem({ ...this.draft(), folderId: this.folderId() }),
  );

  /** Ohne Archivordner gibt es „archivieren“ nur, wenn die Regel es schon will. */
  protected readonly places = computed(() =>
    this.draft().place === "archive" || this.folders().some((f) => f.role === "archive")
      ? PLACES
      : PLACES.filter((p) => p.value !== "archive"),
  );

  protected readonly targets = computed(() => {
    const inbox = this.folders().find((f) => f.role === "inbox");
    return moveTargets(this.folders(), inbox?.id ?? null);
  });

  /** Gewählter Ordner, sofern es ihn noch gibt. */
  protected readonly folderId = computed(
    () => this.targets().find((t) => t.id === this.draft().folderId)?.id ?? null,
  );

  constructor() {
    afterNextRender(() => {
      this.host.querySelector<HTMLElement>("select")?.focus({ preventScroll: true });
      this.host.scrollIntoView?.({ block: "nearest" });
    });
  }

  protected patch(change: Partial<RuleDraft>): void {
    this.failure.set(null);
    this.draft.update((draft) => ({ ...draft, ...change }));
  }

  protected setPlace(value: string): void {
    const place = PLACES.find((p) => p.value === value)?.value;
    if (place) {
      this.patch({ place });
    }
  }

  protected async save(): Promise<void> {
    this.attempted.set(true);
    this.failure.set(null);
    const draft = this.draft();
    const definition = this.definition();
    if (this.saving() || !definition || this.missing()) {
      return;
    }
    this.saving.set(true);
    try {
      const name = draft.name.trim() || this.automaticName();
      this.closed.emit(await this.store.save(draft.id, name, definition));
    } catch (error) {
      this.failure.set(describeError(toCommandError(error)));
    } finally {
      this.saving.set(false);
    }
  }
}

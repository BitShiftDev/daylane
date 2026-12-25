import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
} from "@angular/core";

import { describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { noteUnsaved } from "../../shared/unsaved-question";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { avatarHue } from "../contacts/contact-format";
import { trashName } from "../mail/folder-names";
import { moveTargets } from "../mail/folder-tree";
import type { FolderSummary } from "../mail/mail-api";
import { RuleConditions } from "./rule-conditions";
import { MAX_WAIT_DAYS, Place, RuleDraft, draftProblem, hasValidDays, toDefinition } from "./rule-draft";
import { type RuleOffer, hasOffer, takeOffer } from "./rule-from-mail";
import { RulePreview } from "./rule-preview";
import { automaticName, labelled } from "./rule-text";
import { RulesApi } from "./rules-api";
import { RulesStore } from "./rules-store";
import { TextValues } from "./text-values";

const PLACES: readonly Place[] = ["move", "archive", "trash", "stay"];

/** So viele schon benutzte Kategorien stehen zur Auswahl. */
const MAX_SUGGESTIONS = 8;

function sameDraft(a: RuleDraft, b: RuleDraft): boolean {
  return a === b || JSON.stringify(a) === JSON.stringify(b);
}

/**
 * Formular für eine Regel, gelesen wie ein Satz: Wenn, Außer, Wann, Dann. Darunter
 * steht, welche vorhandenen Mails sie träfe.
 */
@Component({
  selector: "app-rule-editor",
  imports: [Icon, RuleConditions, RulePreview, TextValues],
  templateUrl: "./rule-editor.html",
  styleUrl: "./rule-editor.css",
})
export class RuleEditor {
  protected readonly t = texts.rules.editor;
  protected readonly newRule = texts.rules.newRule;
  protected readonly actions = texts.mail.actions;
  protected readonly common = texts.common;

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  private readonly store = inject(RulesStore);
  private readonly api = inject(RulesApi);
  private readonly session = inject(SessionStore);
  private readonly injector = inject(Injector);

  readonly initial = input.required<RuleDraft>();
  readonly folders = input.required<readonly FolderSummary[]>();
  /** Weitere Bedingungen aus der Mail, aus der die Regel entsteht. */
  readonly offers = input<readonly RuleOffer[]>([]);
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

  /** Was davon noch nicht dasteht. */
  protected readonly openOffers = computed(() =>
    this.offers().filter((offer) => !hasOffer(this.draft().conditions, offer)),
  );

  /** Was noch fehlt; ein verschwundener Zielordner zählt als nicht gewählt. */
  private readonly missing = computed(() =>
    draftProblem({ ...this.draft(), folderId: this.folderId() }),
  );

  /** Ohne Archivordner gibt es „archivieren“ nur, wenn die Regel es schon will. */
  protected readonly places = computed(() => {
    const archives =
      this.draft().place === "archive" || this.folders().some((f) => f.role === "archive");
    return labelled(
      PLACES.filter((p) => archives || p !== "archive"),
      this.t.places(trashName(this.folders())),
    );
  });

  protected readonly targets = computed(() => {
    const inbox = this.folders().find((f) => f.role === "inbox");
    return moveTargets(this.folders(), inbox?.id ?? null);
  });

  /** Gewählter Ordner, sofern es ihn noch gibt. */
  protected readonly folderId = computed(
    () => this.targets().find((t) => t.id === this.draft().folderId)?.id ?? null,
  );

  protected readonly validDays = computed(() => hasValidDays(this.draft()));

  protected readonly MAX_WAIT_DAYS = MAX_WAIT_DAYS;
  protected readonly hue = avatarHue;

  /** Beim Tippen gibt das Feld selbst den Wert vor, sonst nähme es Zwischenstände zurück. */
  protected readonly initialDays = computed(() => this.initial().days);

  /** Nicht jedes Konto kennt Kategorien; was die Regel schon hat, bleibt zu sehen. */
  protected readonly categorizes = computed(
    () =>
      this.session.account()?.capabilities.categories !== false ||
      this.initial().categories.length > 0,
  );

  /** Ohne sie lässt sich eine Kategorie immer noch tippen. */
  private readonly usedCategories = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.usedCategories(accountId),
  });

  /** Passend zum Getippten und noch nicht vergeben. */
  protected readonly suggestions = computed(() => {
    const used = this.usedCategories.hasValue() ? this.usedCategories.value() : [];
    const { categories, pendingCategory } = this.draft();
    const chosen = new Set(categories.map((c) => c.toLowerCase()));
    const typed = pendingCategory.trim().toLowerCase();
    return used
      .filter((c) => !chosen.has(c.toLowerCase()) && c.toLowerCase().includes(typed))
      .slice(0, MAX_SUGGESTIONS);
  });

  constructor() {
    noteUnsaved(texts.common.unsaved.rule, () => !sameDraft(this.draft(), this.initial()));
    afterNextRender(() => {
      this.host.querySelector<HTMLElement>("select")?.focus({ preventScroll: true });
      this.host.scrollIntoView?.({ block: "nearest" });
    });
  }

  protected patch(change: Partial<RuleDraft>): void {
    this.failure.set(null);
    this.draft.update((draft) => ({ ...draft, ...change }));
  }

  protected take(offer: RuleOffer): void {
    this.patch({ conditions: takeOffer(this.draft().conditions, offer) });
    // Der Knopf ist mit dem Fokus verschwunden.
    this.focusAfterRender(".offers button, select");
  }

  /** Ein Vorschlag ersetzt, was schon getippt ist. */
  protected addCategory(name: string): void {
    this.patch({ categories: [...this.draft().categories, name], pendingCategory: "" });
    // Der Vorschlag ist mit dem Fokus verschwunden.
    this.focusAfterRender(".categories input");
  }

  protected setPlace(value: string): void {
    const place = PLACES.find((p) => p === value);
    if (place) {
      this.patch({ place });
    }
  }

  protected async save(): Promise<void> {
    this.attempted.set(true);
    this.failure.set(null);
    const draft = this.draft();
    const definition = this.definition();
    if (this.saving()) {
      return;
    }
    if (!definition || this.missing()) {
      // Zur ersten Lücke; ohne eine einzige Bedingung zum Knopf dafür.
      this.focusAfterRender(
        draft.conditions.items.length === 0 ? ".add" : "[aria-invalid='true']",
      );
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

  private focusAfterRender(selector: string): void {
    afterNextRender(() => this.host.querySelector<HTMLElement>(selector)?.focus(), {
      injector: this.injector,
    });
  }
}

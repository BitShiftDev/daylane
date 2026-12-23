import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  input,
  linkedSignal,
  model,
  output,
  resource,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { Combobox, ComboboxPopup, ComboboxWidget } from "@angular/aria/combobox";
import { Listbox, Option } from "@angular/aria/listbox";
import { FormValueControl } from "@angular/forms/signals";

import { Icon } from "../../shared/icons/icon";
import { IconName } from "../../shared/icons/icons";
import { pause } from "../../shared/pause";
import { SessionStore } from "../account/session-store";
import { insertRecipient, otherAddresses, recipientSegment } from "./recipients";
import {
  RecipientSuggestion,
  SuggestionSource,
  SuggestionsApi,
  mergeSuggestions,
} from "./suggestions-api";

/** Pause nach dem letzten Tastendruck, bevor lokal gesucht wird. */
export const SUGGEST_DELAY_MS = 120;
/** Beim Anbieter wird erst nach einer längeren Pause gefragt. */
export const PEOPLE_DELAY_MS = 350;
/** So viele Vorschläge zeigt die Liste höchstens. */
export const SUGGESTION_LIMIT = 8;
/** Beim Anbieter erst ab so vielen Zeichen fragen. */
const PEOPLE_MIN_LENGTH = 2;

const SOURCE_ICONS: Record<SuggestionSource, IconName> = {
  contact: "contacts",
  recent: "clock",
  directory: "building",
};

const SOURCE_LABELS: Record<SuggestionSource, string> = {
  contact: "Kontakt",
  recent: "aus deinen Mails",
  directory: "vom Anbieter",
};

/**
 * Empfängerzeile (An, Cc, Bcc) mit Adressvorschlägen. Der Wert bleibt die
 * Zeile, wie man sie tippt (`Anna Berger <anna@example.org>, ben@…`); zum
 * Empfänger am Cursor schlägt die Liste Kontakte und Korrespondenten vor,
 * auf Wunsch auch Personen vom Anbieter. Pfeiltasten wählen, Enter oder ein
 * Klick übernimmt, Escape schließt die Liste. Enter allein sendet nie.
 */
@Component({
  selector: "app-recipient-field",
  imports: [Combobox, ComboboxPopup, ComboboxWidget, Listbox, Option, Icon],
  templateUrl: "./recipient-field.html",
  styleUrl: "./recipient-field.css",
})
export class RecipientField implements FormValueControl<string> {
  private readonly api = inject(SuggestionsApi);
  private readonly session = inject(SessionStore);
  private readonly injector = inject(Injector);

  readonly value = model("");
  readonly touched = input(false);
  readonly invalid = input(false);
  /** `id` des Eingabefelds, damit ein `<label for>` es benennt. */
  readonly inputId = input.required<string>();
  /** `id` der Fehlermeldung zum Feld. */
  readonly describedBy = input<string | null>(null);
  readonly placeholder = input("");
  /** Konto, aus dem die Vorschläge kommen; ohne Angabe das gezeigte. */
  readonly accountId = input<string>();
  readonly touch = output<void>();

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>("field");
  private readonly listbox = viewChild(Listbox);

  private readonly focused = signal(false);
  /** Cursorposition; `null` heißt am Ende. */
  private readonly caret = signal<number | null>(null);
  /** Wert der Liste; nach jeder Übernahme wieder leer. */
  protected readonly selection = signal<string[]>([]);

  private readonly segment = computed(() =>
    recipientSegment(this.value(), this.caret() ?? this.value().length),
  );

  /** Getippter Text des Empfängers am Cursor, solange er Vorschläge braucht. */
  private readonly query = computed(() => {
    const text = this.segment().text;
    return text && !text.includes("<") ? text : undefined;
  });

  /** Wonach in welchem Konto zu suchen ist. */
  private readonly lookup = computed(
    () => {
      const accountId = this.accountId() ?? this.session.account()?.id;
      const query = this.query();
      return accountId && query ? { accountId, query } : undefined;
    },
    { equal: (a, b) => a?.accountId === b?.accountId && a?.query === b?.query },
  );

  private readonly local = resource({
    params: () => this.lookup(),
    loader: async ({ params: { accountId, query }, abortSignal }) => {
      await pause(SUGGEST_DELAY_MS, abortSignal);
      return this.api.suggestRecipients(accountId, query, SUGGESTION_LIMIT);
    },
  });

  private readonly directory = resource({
    params: () => {
      const lookup = this.lookup();
      return lookup && lookup.query.length >= PEOPLE_MIN_LENGTH ? lookup : undefined;
    },
    loader: async ({ params: { accountId, query }, abortSignal }) => {
      await pause(PEOPLE_DELAY_MS, abortSignal);
      try {
        return await this.api.suggestPeople(accountId, query, SUGGESTION_LIMIT);
      } catch {
        // Offline oder ohne Berechtigung: Die lokalen Vorschläge genügen.
        return [];
      }
    },
  });

  /** Vorschläge für den Empfänger am Cursor; beim Tippen bleiben die letzten stehen. */
  protected readonly options = linkedSignal<
    { query: string | undefined; list: RecipientSuggestion[] | undefined },
    RecipientSuggestion[]
  >({
    source: () => {
      const query = this.query();
      if (!query || !this.local.hasValue()) {
        return { query, list: undefined };
      }
      const directory = this.directory.hasValue() ? this.directory.value() : [];
      const exclude = otherAddresses(this.value(), this.segment());
      return {
        query,
        list: mergeSuggestions(this.local.value(), directory, exclude, SUGGESTION_LIMIT),
      };
    },
    computation: (next, previous) => {
      if (!next.query) {
        return [];
      }
      return next.list ?? previous?.value ?? [];
    },
  });

  /** Liste offen: von selbst, sobald es Vorschläge gibt und das Feld den Fokus hat. */
  protected readonly expanded = linkedSignal(() => this.focused() && this.options().length > 0);

  protected readonly sourceIcons = SOURCE_ICONS;

  constructor() {
    // Die Combobox öffnet bei jeder Eingabe, auch ohne Vorschläge; eine leere
    // Liste soll aber weder zu sehen sein noch als offen gelten.
    afterRenderEffect({
      write: () => {
        if (this.expanded() && this.options().length === 0) {
          this.expanded.set(false);
        }
      },
    });
    // Neue Vorschläge: Der erste ist wieder der, den Enter übernimmt.
    afterRenderEffect(() => {
      const listbox = this.listbox();
      if (listbox && this.options().length > 0) {
        // `gotoFirst` liest den Zustand der Liste; der soll nicht mitlaufen.
        untracked(() => listbox.gotoFirst());
      }
    });
  }

  /** Name der Option für Screenreader: Name, Adresse und Herkunft. */
  protected optionLabel(s: RecipientSuggestion): string {
    return [s.name, s.address, SOURCE_LABELS[s.source]].filter(Boolean).join(", ");
  }

  /** Setzt den Fokus in das Feld, etwa beim Öffnen einer neuen Mail. */
  focus(): void {
    this.field().nativeElement.focus();
  }

  protected trackCaret(): void {
    const element = this.field().nativeElement;
    const at = element.selectionStart;
    this.caret.set(at === null || at === element.value.length ? null : at);
  }

  protected entered(): void {
    this.focused.set(true);
    this.trackCaret();
  }

  protected left(): void {
    this.focused.set(false);
    this.touch.emit();
  }

  /** Enter ohne offene Liste schickt das Formular nicht ab; dafür gibt es Strg+Enter. */
  protected keepForm(event: Event): void {
    if (!this.expanded()) {
      event.preventDefault();
    }
  }

  /** Übernimmt den gewählten Vorschlag in die Zeile. */
  protected pick(values: readonly string[]): void {
    const suggestion = this.options().find((o) => o.address === values[0]);
    this.selection.set([]);
    if (!suggestion) {
      return;
    }
    const { line, caret } = insertRecipient(this.value(), this.segment(), suggestion);
    this.value.set(line);
    this.caret.set(caret === line.length ? null : caret);
    const element = this.field().nativeElement;
    element.focus();
    afterNextRender(() => element.setSelectionRange(caret, caret), { injector: this.injector });
  }
}

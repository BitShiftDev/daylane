import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { FormField, FormRoot, form, submit, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { chordLabel } from "../../shared/shortcuts/key-chord";
import { texts } from "../../texts/texts";
import { ownedFolderName } from "./contact-format";
import {
  ContactEditor,
  ContactFormModel,
  automaticDisplayName,
  emailError,
  initialModel,
  toContactInput,
} from "./contact-form-model";
import { SessionStore } from "../account/session-store";
import { ContactsStore } from "./contacts-store";

/**
 * Formular für einen neuen Kontakt oder die Änderung eines vorhandenen:
 * Name, bis zu drei Mailadressen, Telefonnummern, Arbeit, Webseite, zwei
 * Anschriften, Geburtstag und Notizen. Was es nicht kennt (Spitzname,
 * Kategorien usw.), bleibt beim Anbieter unverändert. Speichern legt die
 * Änderung in die allgemeine Outbox; der Kontakt steht sofort in der Liste.
 */
@Component({
  selector: "app-contact-form",
  imports: [FormField, FormRoot, Icon],
  templateUrl: "./contact-form.html",
  styleUrl: "./contact-form.css",
})
export class ContactForm {
  protected readonly t = texts.contacts.form;
  protected readonly fields = texts.contacts.fields;
  protected readonly kinds = texts.contacts.kinds;
  protected readonly common = texts.common;
  protected readonly saveKeys = chordLabel("Ctrl+Enter").join("+");

  private readonly store = inject(ContactsStore);
  private readonly session = inject(SessionStore);

  readonly editor = input.required<ContactEditor>();

  private readonly firstField = viewChild<ElementRef<HTMLInputElement>>("firstField");

  protected readonly describeError = describeError;

  private readonly initial = computed(() => initialModel(this.editor()));
  protected readonly model = linkedSignal<ContactFormModel>(() => {
    const editor = this.editor();
    return untracked(() => this.store.formDraft.read(editor)) ?? this.initial();
  });

  protected readonly isCreate = computed(() => this.editor().mode === "create");
  protected readonly heading = computed(() => (this.isCreate() ? texts.contacts.newContact : this.t.editTitle));
  protected readonly folders = computed(() =>
    (this.store.folders.hasValue() ? this.store.folders.value() : []).map((folder) => {
      const account = this.session.shownName(folder.accountId);
      return {
        id: folder.id,
        // Unter „Alle Konten“ gibt es mehrere Standardordner; dort zählt, welcher.
        value: folder.isDefault && !account ? "" : folder.id,
        label: ownedFolderName(folder, account),
      };
    }),
  );

  /** Vorschlag im leeren Feld „Anzeigename“. */
  protected readonly automaticName = computed(() => automaticDisplayName(this.model()));

  /** Weitere Mailadressen und Nummern erscheinen, sobald die vorige da ist. */
  protected readonly showEmail2 = computed(() => !!(this.model().email1 || this.model().email2));
  protected readonly showEmail3 = computed(() => !!(this.model().email2 || this.model().email3));
  protected readonly showBusiness2 = computed(
    () => !!(this.model().businessPhone1 || this.model().businessPhone2),
  );
  protected readonly showHome2 = computed(() => !!(this.model().homePhone1 || this.model().homePhone2));

  protected readonly addressKinds = ["business", "home"] as const;

  protected readonly saveError = signal<CommandError | null>(null);

  protected readonly f = form(
    this.model,
    (p) => {
      for (const field of [p.email1, p.email2, p.email3]) {
        validate(field, ({ value }) => {
          const message = emailError(value());
          return message ? { kind: "email", message } : undefined;
        });
      }
      validate(p.displayName, ({ value }) =>
        value().trim() || this.automaticName()
          ? undefined
          : { kind: "name", message: this.t.nameMissing },
      );
    },
    { submission: { action: async () => this.save() } },
  );

  constructor() {
    afterNextRender(() => this.firstField()?.nativeElement.focus());
    effect(() => {
      const [editor, model, initial] = [this.editor(), this.model(), this.initial()];
      untracked(() => this.store.formDraft.update(editor, model, initial));
    });
  }

  /** Strg+Enter speichert. */
  protected saveNow(event: Event): void {
    event.preventDefault();
    void submit(this.f);
  }

  protected close(): void {
    this.store.closeEditor();
  }

  private async save(): Promise<undefined> {
    this.saveError.set(null);
    const editor = this.editor();
    const input = toContactInput(this.model(), editor.mode);
    try {
      if (editor.mode === "create") {
        await this.store.createContact(input);
      } else {
        await this.store.updateContact(editor.contact.id, input);
      }
    } catch (error) {
      this.saveError.set(toCommandError(error));
    }
    return undefined;
  }
}

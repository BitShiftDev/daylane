import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { FormDraft } from "../../shared/form-draft";
import { UnsavedQuestion } from "../../shared/unsaved-question";
import { onAccountEvent } from "../account/account-events";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
import { ContactEditor, ContactFormModel, ContactPrefill } from "./contact-form-model";
import {
  ContactChange,
  ContactChangesSummary,
  ContactInput,
  ContactSummary,
  ContactsApi,
  ContactsSyncSummary,
} from "./contacts-api";

/** Ereignisse des Abgleichs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands/contacts.rs`. */
export const CONTACTS_SYNCED_EVENT = "contacts-synced";
export const CONTACTS_SYNC_FAILED_EVENT = "contacts-sync-failed";
/** Eigene Änderungen an Kontakten wurden angenommen, verschoben oder abgelehnt. */
export const CONTACT_CHANGES_EVENT = "contact-changes";

/** Pause nach der letzten Eingabe, bevor gesucht wird. */
export const CONTACT_SEARCH_DELAY_MS = 200;
/** So viele Kontakte prüft die Suche nach einer Adresse höchstens genauer. */
const CONTACT_CANDIDATES = 5;

/**
 * Kontaktordner, Liste (je Ordner oder alle, auf Wunsch gefiltert), der
 * gewählte Kontakt, das Formular und der Abgleich für den Kontaktbereich.
 * Alles kommt aus der lokalen Datenbank und geht deshalb auch offline;
 * eigene Änderungen wirken sofort und warten in der allgemeinen Outbox.
 */
@Service()
export class ContactsStore {
  private readonly api = inject(ContactsApi);
  private readonly session = inject(SessionStore);
  private readonly unsaved = inject(UnsavedQuestion);

  readonly folders = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.contactFolders(accountId),
  });

  /** Gewählter Ordner; `null` zeigt alle Kontakte. Ein Kontowechsel setzt ihn zurück. */
  readonly selectedFolderId = linkedSignal<string | undefined, string | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  readonly selectedFolder = computed(() => {
    const id = this.selectedFolderId();
    return id && this.folders.hasValue()
      ? (this.folders.value().find((f) => f.id === id) ?? null)
      : null;
  });

  /** Ordner der Liste: Ist der gewählte beim Abgleich verschwunden, gelten alle. */
  private readonly listFolderId = computed(() => {
    const id = this.selectedFolderId();
    return id && this.folders.hasValue() && !this.selectedFolder() ? null : id;
  });

  /** Kontakte in allen Ordnern zusammen. */
  readonly totalCount = computed(() =>
    this.folders.hasValue() ? this.folders.value().reduce((n, f) => n + f.contactCount, 0) : 0,
  );

  private readonly searchInput = signal("");
  /** Eingabe im Suchfeld, sofort. */
  readonly searchText = this.searchInput.asReadonly();
  private readonly searchQuery = signal("");
  /** Suchbegriff nach kurzer Pause; leer, solange nicht gesucht wird. */
  readonly query = this.searchQuery.asReadonly();
  readonly searching = computed(() => this.searchQuery().length > 0);
  private searchTimer: ReturnType<typeof setTimeout> | undefined;

  readonly contacts = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      return accountId
        ? { accountId, folderId: this.listFolderId(), query: this.searchQuery() || null }
        : undefined;
    },
    loader: ({ params }) => this.api.contacts(params.accountId, params.folderId, params.query),
  });

  /** Letzte geladene Liste; beim Tippen bleibt sie stehen, bis die neue da ist. */
  readonly list = linkedSignal<ContactSummary[] | undefined, ContactSummary[] | null>({
    source: () => (this.contacts.hasValue() ? this.contacts.value() : undefined),
    computation: (current, previous) => current ?? previous?.value ?? null,
  });

  readonly listError = computed(() => resourceError(this.contacts.error()));

  /** Gewählter Kontakt; ein Kontowechsel hebt die Wahl auf. */
  readonly selectedId = linkedSignal<string | undefined, string | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  readonly detail = resource({
    params: () => {
      const accountId = this.session.account()?.id;
      const contactId = this.selectedId();
      return accountId && contactId ? { accountId, contactId } : undefined;
    },
    loader: ({ params }) => this.api.contactDetail(params.accountId, params.contactId),
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

  /** Eigene Änderungen, die noch nicht beim Anbieter sind. */
  readonly changes = resource({
    params: () => this.session.account()?.id,
    loader: ({ params: accountId }) => this.api.contactChanges(accountId),
  });

  /** Vom Anbieter abgelehnte Änderungen; sie warten auf „Erneut versuchen“ oder „Verwerfen“. */
  readonly failedChanges = computed<ContactChange[]>(() =>
    this.changes.hasValue() ? this.changes.value().filter((c) => c.status === "failed") : [],
  );

  /** Zahl der Änderungen, die schon vergeblich versucht wurden und auf die Verbindung warten. */
  readonly deferredChanges = computed(() =>
    this.changes.hasValue()
      ? this.changes.value().filter((c) => c.status === "queued" && c.attempts > 0).length
      : 0,
  );

  private readonly editorState = linkedSignal<unknown, ContactEditor | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editorState.asReadonly();
  /** Ungespeicherte Eingaben im offenen Formular. */
  readonly formDraft = new FormDraft<ContactEditor, ContactFormModel>(this.editor);

  private readonly actionErrorState = signal<CommandError | null>(null);
  /** Fehler der letzten Aktion (löschen, erneut versuchen, verwerfen). */
  readonly actionError = this.actionErrorState.asReadonly();

  private readonly pending = signal(0);
  readonly syncing = computed(() => this.pending() > 0);

  private readonly errorState = signal<CommandError | null>(null);
  readonly error = this.errorState.asReadonly();

  /** Ergebnis des letzten Abgleichs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, ContactsSyncSummary | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  constructor() {
    onAccountEvent<ContactsSyncSummary>(CONTACTS_SYNCED_EVENT, (summary) =>
      this.onBackgroundSync(summary),
    );
    onAccountEvent<ContactChangesSummary>(CONTACT_CHANGES_EVENT, (summary) =>
      this.onChangesApplied(summary),
    );
    onAccountEvent<CommandError>(CONTACTS_SYNC_FAILED_EVENT, (error) => {
      // Netzfehler im Hintergrund bleiben still; nur eine abgelaufene Anmeldung zählt.
      if (error.kind === "reauthRequired") {
        this.errorState.set(error);
      }
    });
  }

  /** Kontaktordner und Kontakte sofort abgleichen. */
  async syncAll(): Promise<void> {
    this.pending.update((n) => n + 1);
    this.errorState.set(null);
    try {
      const accountId = this.session.requireAccountId();
      const summary = await this.api.syncContacts(accountId);
      if (!this.session.shows(accountId)) {
        return;
      }
      this.lastSync.set(summary);
      this.reload();
    } catch (error) {
      this.errorState.set(toCommandError(error));
    } finally {
      this.pending.update((n) => n - 1);
    }
  }

  /** Zeigt die Kontakte eines Ordners, mit `null` alle. */
  selectFolder(folderId: string | null): void {
    this.selectedFolderId.set(folderId);
  }

  /** Wählt einen Kontakt; ein offenes Formular schließt sich, mit Eingaben erst nach Rückfrage. */
  select(contactId: string | null): void {
    this.leaveEditor(() => {
      this.selectedId.set(contactId);
      this.actionErrorState.set(null);
    });
  }

  /** Öffnet das Formular für einen neuen Kontakt im gewählten Ordner, auf Wunsch vorbelegt. */
  startCreate(prefill?: ContactPrefill): void {
    const folder = this.selectedFolder();
    const folderId = folder && !folder.isDefault ? folder.id : null;
    this.leaveEditor(() => {
      this.selectedId.set(null);
      this.actionErrorState.set(null);
      this.editorState.set({ mode: "create", folderId, prefill });
    });
  }

  /** Öffnet das Formular für den gewählten Kontakt. */
  startEdit(): void {
    if (this.detail.hasValue()) {
      this.editorState.set({ mode: "edit", contact: this.detail.value() });
    }
  }

  /** Schließt das Formular; sind Eingaben noch nicht gespeichert, erst nach Rückfrage. */
  closeEditor(): void {
    this.leaveEditor(() => undefined);
  }

  /** Schließt das Formular und führt danach `then` aus; mit Eingaben beides erst nach Rückfrage. */
  leaveEditor(then: () => void): void {
    this.unsaved.ask(this.formDraft.unsaved(), "Der Kontakt", () => {
      this.editorState.set(null);
      then();
    });
  }

  /** Legt einen Kontakt an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createContact(input: ContactInput): Promise<void> {
    const id = await this.api.createContact(this.session.requireAccountId(), input);
    this.editorState.set(null);
    this.selectedId.set(id);
    this.afterChange();
  }

  /** Ändert einen Kontakt. Wirft den Fehler des Kerns. */
  async updateContact(contactId: string, input: ContactInput): Promise<void> {
    await this.api.updateContact(this.session.requireAccountId(), contactId, input);
    this.editorState.set(null);
    this.afterChange();
  }

  /** Löscht einen Kontakt; Fehler stehen in `actionError`. */
  async deleteContact(contactId: string): Promise<boolean> {
    return this.act(async () => {
      await this.api.deleteContact(this.session.requireAccountId(), contactId);
      if (this.selectedId() === contactId) {
        this.selectedId.set(null);
      }
    });
  }

  async retryChange(id: string): Promise<void> {
    await this.act(() => this.api.retryContactChange(this.session.requireAccountId(), id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discardChange(id: string): Promise<void> {
    await this.act(() => this.api.discardContactChange(this.session.requireAccountId(), id));
  }

  dismissActionError(): void {
    this.actionErrorState.set(null);
  }

  search(text: string): void {
    this.searchInput.set(text);
    clearTimeout(this.searchTimer);
    const query = text.trim();
    if (!query) {
      this.searchQuery.set("");
      return;
    }
    this.searchTimer = setTimeout(() => this.searchQuery.set(query), CONTACT_SEARCH_DELAY_MS);
  }

  clearSearch(): void {
    this.search("");
  }

  /** ID des Kontakts mit dieser Mailadresse; `null`, wenn es keinen gibt oder das Lesen scheitert. */
  async findByAddress(address: string): Promise<string | null> {
    const wanted = address.toLowerCase();
    try {
      const accountId = this.session.requireAccountId();
      const found = await this.api.contacts(accountId, null, address);
      const exact = found.find((c) => c.email?.toLowerCase() === wanted);
      if (exact) {
        return exact.id;
      }
      // Die Liste nennt nur die erste Adresse; die Person kann über eine weitere schreiben.
      const details = await Promise.all(
        found.slice(0, CONTACT_CANDIDATES).map((c) => this.api.contactDetail(accountId, c.id)),
      );
      const match = details.find((d) =>
        d.emailAddresses.some((e) => e.address?.toLowerCase() === wanted),
      );
      return match?.id ?? null;
    } catch {
      return null;
    }
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private onBackgroundSync(summary: ContactsSyncSummary): void {
    this.lastSync.set(summary);
    if (summary.foldersChanged > 0 || summary.contactsChanged > 0) {
      this.reload();
    }
  }

  /**
   * Nach angenommenen Änderungen: Neue Kontakte heißen jetzt wie beim
   * Anbieter, Auswahl und Formular folgen ihnen.
   */
  private onChangesApplied(summary: ContactChangesSummary | null): void {
    for (const { localId, id } of summary?.created ?? []) {
      if (this.selectedId() === localId) {
        this.selectedId.set(id);
      }
      const editor = this.editorState();
      if (editor?.mode === "edit" && editor.contact.id === localId) {
        const renamed: ContactEditor = { mode: "edit", contact: { ...editor.contact, id } };
        this.formDraft.move(editor, renamed);
        this.editorState.set(renamed);
      }
    }
    this.afterChange();
  }

  private async act(action: () => Promise<void>): Promise<boolean> {
    this.actionErrorState.set(null);
    try {
      await action();
      return true;
    } catch (error) {
      this.actionErrorState.set(toCommandError(error));
      return false;
    } finally {
      this.afterChange();
    }
  }

  private afterChange(): void {
    this.reload();
    this.changes.reload();
  }

  private reload(): void {
    this.folders.reload();
    this.contacts.reload();
    this.detail.reload();
  }
}

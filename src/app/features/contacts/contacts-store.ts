import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { FormDraft } from "../../shared/form-draft";
import { UnsavedQuestion } from "../../shared/unsaved-question";
import { onAccountEvent, onAnyAccountEvent } from "../account/account-events";
import { OwnAccount } from "../account/own-account";
import { AccountErrors, PerAccount } from "../account/per-account";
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
  private readonly session = inject(OwnAccount);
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

  /** Ein Kontowechsel beendet die Suche. */
  private readonly searchInput = linkedSignal({
    source: () => this.session.account()?.id,
    computation: () => "",
  });
  /** Eingabe im Suchfeld, sofort. */
  readonly searchText = this.searchInput.asReadonly();
  private readonly searchQuery = linkedSignal({
    source: () => this.session.account()?.id,
    computation: () => "",
  });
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
  readonly list = linkedSignal<
    { accountId: string | undefined; contacts: ContactSummary[] | null },
    ContactSummary[] | null
  >({
    source: () => ({
      accountId: this.session.account()?.id,
      contacts: this.contacts.hasValue() ? this.contacts.value() : null,
    }),
    computation: ({ accountId, contacts }, previous) =>
      contacts ?? (previous && previous.source.accountId === accountId ? previous.value : null),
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

  private readonly editors = new PerAccount<ContactEditor | null>(null, this.session);
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editors.shown;
  /** Ungespeicherte Eingaben im offenen Formular. */
  readonly formDraft = new FormDraft<ContactEditor, ContactFormModel>(this.editor);

  private readonly actionErrors = new AccountErrors(this.session);
  /** Fehler der letzten Aktion (löschen, erneut versuchen, verwerfen). */
  readonly actionError = this.actionErrors.shown;

  private readonly pending = new PerAccount(0, this.session);
  readonly syncing = computed(() => this.pending.shown() > 0);

  private readonly errors = new AccountErrors(this.session);
  readonly error = this.errors.shown;

  /** Ergebnis des letzten Abgleichs; ein Kontowechsel setzt es zurück. */
  readonly lastSync = linkedSignal<string | undefined, ContactsSyncSummary | null>({
    source: () => this.session.account()?.id,
    computation: () => null,
  });

  constructor() {
    onAccountEvent<ContactsSyncSummary>(CONTACTS_SYNCED_EVENT, (summary) => this.onBackgroundSync(summary), this.session);
    onAnyAccountEvent<ContactChangesSummary>(CONTACT_CHANGES_EVENT, (summary, accountId) =>
      this.onChangesApplied(summary, accountId),
    );
    onAnyAccountEvent<CommandError>(CONTACTS_SYNC_FAILED_EVENT, (error, accountId) =>
      this.errors.noteSyncFailed(accountId, error),
    );
  }

  /** Kontaktordner und Kontakte sofort abgleichen. */
  async syncAll(): Promise<void> {
    const shown = this.session.account()?.id;
    this.pending.update(shown, (n) => n + 1);
    await this.errors.attempt(async (accountId) => {
      const summary = await this.api.syncContacts(accountId);
      if (this.session.shows(accountId)) {
        this.lastSync.set(summary);
        this.reload();
      }
    });
    this.pending.update(shown, (n) => n - 1);
  }

  /** Zeigt die Kontakte eines Ordners, mit `null` alle. */
  selectFolder(folderId: string | null): void {
    this.selectedFolderId.set(folderId);
  }

  /** Wählt einen Kontakt; ein offenes Formular schließt sich, mit Eingaben erst nach Rückfrage. */
  select(contactId: string | null): void {
    this.leaveEditor(() => {
      this.selectedId.set(contactId);
      this.actionErrors.setShown();
    });
  }

  /** Öffnet das Formular für einen neuen Kontakt im gewählten Ordner, auf Wunsch vorbelegt. */
  startCreate(prefill?: ContactPrefill): void {
    const folder = this.selectedFolder();
    const folderId = folder && !folder.isDefault ? folder.id : null;
    this.leaveEditor(() => {
      this.selectedId.set(null);
      this.actionErrors.setShown();
      this.editors.setShown({ mode: "create", folderId, prefill });
    });
  }

  /** Öffnet das Formular für den gewählten Kontakt. */
  startEdit(): void {
    if (this.detail.hasValue()) {
      this.editors.setShown({ mode: "edit", contact: this.detail.value() });
    }
  }

  /** Schließt das Formular; sind Eingaben noch nicht gespeichert, erst nach Rückfrage. */
  closeEditor(): void {
    this.leaveEditor(() => undefined);
  }

  /** Schließt das Formular und führt danach `then` aus; mit Eingaben beides erst nach Rückfrage. */
  leaveEditor(then: () => void): void {
    const accountId = this.session.account()?.id;
    this.unsaved.ask(this.formDraft.unsaved(), "Der Kontakt", () => {
      this.editors.set(accountId, null);
      then();
    });
  }

  /** Legt einen Kontakt an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createContact(input: ContactInput): Promise<void> {
    const accountId = this.session.requireAccountId();
    const id = await this.api.createContact(accountId, input);
    this.editors.set(accountId, null);
    if (this.session.shows(accountId)) {
      this.selectedId.set(id);
    }
    this.afterChange();
  }

  /** Ändert einen Kontakt. Wirft den Fehler des Kerns. */
  async updateContact(contactId: string, input: ContactInput): Promise<void> {
    const accountId = this.session.requireAccountId();
    await this.api.updateContact(accountId, contactId, input);
    this.editors.set(accountId, null);
    this.afterChange();
  }

  /** Löscht einen Kontakt; Fehler stehen in `actionError`. */
  async deleteContact(contactId: string): Promise<boolean> {
    return this.act(async (accountId) => {
      await this.api.deleteContact(accountId, contactId);
      if (this.selectedId() === contactId) {
        this.selectedId.set(null);
      }
    });
  }

  async retryChange(id: string): Promise<void> {
    await this.act((accountId) => this.api.retryContactChange(accountId, id));
  }

  /** Verwirft eine Änderung; danach gilt wieder der Stand des Anbieters. */
  async discardChange(id: string): Promise<void> {
    await this.act((accountId) => this.api.discardContactChange(accountId, id));
  }

  dismissActionError(): void {
    this.actionErrors.setShown();
  }

  search(text: string): void {
    this.searchInput.set(text);
    clearTimeout(this.searchTimer);
    const query = text.trim();
    if (!query) {
      this.searchQuery.set("");
      return;
    }
    const accountId = this.session.account()?.id;
    this.searchTimer = setTimeout(() => {
      if (accountId === this.session.account()?.id) {
        this.searchQuery.set(query);
      }
    }, CONTACT_SEARCH_DELAY_MS);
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
    this.errors.setShown();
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
  private onChangesApplied(summary: ContactChangesSummary, accountId: string): void {
    const shown = this.session.shows(accountId);
    for (const { localId, id } of summary.created ?? []) {
      if (shown && this.selectedId() === localId) {
        this.selectedId.set(id);
      }
      const editor = this.editors.of(accountId);
      if (editor?.mode === "edit" && editor.contact.id === localId) {
        const renamed: ContactEditor = { mode: "edit", contact: { ...editor.contact, id } };
        this.formDraft.move(editor, renamed);
        this.editors.set(accountId, renamed);
      }
    }
    if (shown) {
      this.afterChange();
    }
  }

  private async act(action: (accountId: string) => Promise<void>): Promise<boolean> {
    const done = await this.actionErrors.attempt(action);
    this.afterChange();
    return done;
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

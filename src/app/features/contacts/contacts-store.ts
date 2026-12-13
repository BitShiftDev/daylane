import {
  DestroyRef,
  Service,
  computed,
  inject,
  linkedSignal,
  resource,
  signal,
} from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { resourceError } from "../mail/mail-store";
import { ContactSummary, ContactsApi, ContactsSyncSummary } from "./contacts-api";

/** Ereignisse des Abgleichs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/commands/contacts.rs`. */
export const CONTACTS_SYNCED_EVENT = "contacts-synced";
export const CONTACTS_SYNC_FAILED_EVENT = "contacts-sync-failed";

/** Pause nach der letzten Eingabe, bevor gesucht wird. */
export const CONTACT_SEARCH_DELAY_MS = 200;

/**
 * Kontaktordner, Liste (je Ordner oder alle, auf Wunsch gefiltert), der
 * gewählte Kontakt und der Abgleich für den Kontaktbereich. Alles kommt aus
 * der lokalen Datenbank und geht deshalb auch offline.
 */
@Service()
export class ContactsStore {
  private readonly api = inject(ContactsApi);
  private readonly session = inject(SessionStore);

  readonly folders = resource({
    params: () => this.session.account()?.id,
    loader: () => this.api.contactFolders(),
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
    params: () =>
      this.session.account()
        ? { folderId: this.listFolderId(), query: this.searchQuery() || null }
        : undefined,
    loader: ({ params }) => this.api.contacts(params.folderId, params.query),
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
    params: () => (this.session.account() ? (this.selectedId() ?? undefined) : undefined),
    loader: ({ params }) => this.api.contactDetail(params),
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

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
    const listeners = [
      listen<ContactsSyncSummary>(CONTACTS_SYNCED_EVENT, (event) =>
        this.onBackgroundSync(event.payload),
      ),
      listen<CommandError>(CONTACTS_SYNC_FAILED_EVENT, (event) => {
        // Netzfehler im Hintergrund bleiben still; nur eine abgelaufene Anmeldung zählt.
        if (event.payload.kind === "reauthRequired") {
          this.errorState.set(event.payload);
        }
      }),
    ];
    inject(DestroyRef).onDestroy(() => {
      for (const listener of listeners) {
        void listener.then((unlisten) => unlisten()).catch(() => undefined);
      }
    });
  }

  /** Kontaktordner und Kontakte sofort abgleichen. */
  async syncAll(): Promise<void> {
    this.pending.update((n) => n + 1);
    this.errorState.set(null);
    try {
      const summary = await this.api.syncContacts();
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

  select(contactId: string | null): void {
    this.selectedId.set(contactId);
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

  dismissError(): void {
    this.errorState.set(null);
  }

  private onBackgroundSync(summary: ContactsSyncSummary): void {
    this.lastSync.set(summary);
    if (summary.foldersChanged > 0 || summary.contactsChanged > 0) {
      this.reload();
    }
  }

  private reload(): void {
    this.folders.reload();
    this.contacts.reload();
    this.detail.reload();
  }
}

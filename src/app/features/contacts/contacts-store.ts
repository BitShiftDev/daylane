import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { FormDraft } from "../../shared/form-draft";
import { UnsavedQuestion, noteUnsaved } from "../../shared/unsaved-question";
import { collator } from "../../texts/format";
import { texts } from "../../texts/texts";
import { onAnyAccountEvent } from "../account/account-events";
import { ContactsAccount } from "../account/own-account";
import { Owned, loadOwned, ownedKey } from "../account/owned";
import { PerView } from "../account/per-account";
import { JOINT_VIEW } from "../account/session-store";
import { AreaSync } from "../areas/area-sync";
import { PendingChanges } from "../areas/pending-changes";
import { resourceError } from "../mail/mail-store";
import { ContactEditor, ContactFormModel, ContactPrefill } from "./contact-form-model";
import {
  ContactChangesSummary,
  ContactDetail,
  ContactFolderSummary,
  ContactInput,
  ContactSummary,
  ContactsApi,
  ContactsSyncSummary,
} from "./contacts-api";

/** Ereignisse des Abgleichs im Hintergrund, Spiegel der Konstanten in `src-tauri/src/background/contacts.rs`. */
export const CONTACTS_SYNCED_EVENT = "contacts-synced";
export const CONTACTS_SYNC_FAILED_EVENT = "contacts-sync-failed";
/** Eigene Änderungen an Kontakten wurden angenommen, verschoben oder abgelehnt. */
export const CONTACT_CHANGES_EVENT = "contact-changes";

/** Pause nach der letzten Eingabe, bevor gesucht wird. */
export const CONTACT_SEARCH_DELAY_MS = 200;
/** So viele Kontakte prüft die Suche nach einer Adresse höchstens genauer. */
const CONTACT_CANDIDATES = 5;
const BY_NAME = collator({ sensitivity: "base" });

/** Ein Kontaktordner bzw. Kontakt und das Konto, dem er gehört. */
export type OwnedContactFolder = ContactFolderSummary & Owned;
export type OwnedContact = ContactSummary & Owned;

/**
 * Kontaktordner, Liste (je Ordner oder alle, auf Wunsch gefiltert), der
 * gewählte Kontakt, das Formular und der Abgleich für den Kontaktbereich.
 * Alles kommt aus der lokalen Datenbank und geht deshalb auch offline;
 * eigene Änderungen wirken sofort und warten in der allgemeinen Outbox.
 *
 * Die IDs von Ordnern und Kontakten sind hier wie in `CalendarStore` Schlüssel
 * aus `ContactsAccount.keyOf`.
 */
@Service()
export class ContactsStore {
  private readonly api = inject(ContactsApi);
  private readonly session = inject(ContactsAccount);
  private readonly unsaved = inject(UnsavedQuestion);

  readonly folders = resource({
    params: () => this.shownIds(),
    loader: async ({ params: ids }): Promise<OwnedContactFolder[]> =>
      (await loadOwned(ids, (id) => this.api.contactFolders(id))).map((folder) => ({
        ...folder,
        id: this.session.keyOf(folder.accountId, folder.id),
      })),
  });

  /** Gewählter Ordner; `null` zeigt alle Kontakte. Ein Kontowechsel setzt ihn zurück. */
  readonly selectedFolderId = linkedSignal<string | undefined, string | null>({
    source: () => this.session.view(),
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
    source: () => this.session.view(),
    computation: () => "",
  });
  /** Eingabe im Suchfeld, sofort. */
  readonly searchText = this.searchInput.asReadonly();
  private readonly searchQuery = linkedSignal({
    source: () => this.session.view(),
    computation: () => "",
  });
  /** Suchbegriff nach kurzer Pause; leer, solange nicht gesucht wird. */
  readonly query = this.searchQuery.asReadonly();
  readonly searching = computed(() => this.searchQuery().length > 0);
  private searchTimer: ReturnType<typeof setTimeout> | undefined;

  readonly contacts = resource({
    params: () => {
      const ids = this.shownIds();
      return ids && { ids, folderKey: this.listFolderId(), query: this.searchQuery() || null };
    },
    loader: ({ params: { ids, folderKey, query } }) => this.loadContacts(ids, folderKey, query),
  });

  /** Letzte geladene Liste; beim Tippen bleibt sie stehen, bis die neue da ist. */
  readonly list = linkedSignal<
    { view: string | undefined; contacts: OwnedContact[] | null },
    OwnedContact[] | null
  >({
    source: () => ({
      view: this.session.view(),
      contacts: this.contacts.hasValue() ? this.contacts.value() : null,
    }),
    computation: ({ view, contacts }, previous) =>
      contacts ?? (previous && previous.source.view === view ? previous.value : null),
  });

  readonly listError = computed(() => resourceError(this.contacts.error()));

  /** Gewählter Kontakt; ein Kontowechsel hebt die Wahl auf. */
  readonly selectedId = linkedSignal<string | undefined, string | null>({
    source: () => this.session.view(),
    computation: () => null,
  });

  readonly detail = resource({
    params: () => {
      const key = this.selectedId();
      return key && this.session.view() ? this.session.resolve(key) : undefined;
    },
    loader: async ({ params: { accountId, id } }): Promise<ContactDetail> => {
      const contact = await this.api.contactDetail(accountId, id);
      return { ...contact, ...this.keysOf(accountId, contact) };
    },
  });

  readonly detailError = computed(() => resourceError(this.detail.error()));

  /** Eigene Änderungen, die noch nicht beim Anbieter sind; ihre Fehler nennen auch, warum Löschen scheiterte. */
  readonly changes = new PendingChanges("contacts", () => this.reload(), this.session);

  private readonly editors = new PerView<ContactEditor | null>(null, this.session);
  /** Offenes Formular; solange es offen ist, ersetzt es die Details. */
  readonly editor = this.editors.shown;
  /** Ungespeicherte Eingaben im offenen Formular. */
  readonly formDraft = new FormDraft<ContactEditor, ContactFormModel>(this.editor);

  /** Abgleich der Kontaktordner und Kontakte. */
  readonly sync = new AreaSync<ContactsSyncSummary>(
    {
      run: (accountId) => this.api.syncContacts(accountId),
      reload: () => this.reload(),
      reloadChanged: ({ foldersChanged, contactsChanged }) => {
        if (foldersChanged > 0 || contactsChanged > 0) {
          this.reload();
        }
      },
      syncedEvent: CONTACTS_SYNCED_EVENT,
      failedEvent: CONTACTS_SYNC_FAILED_EVENT,
    },
    this.session,
  );

  constructor() {
    noteUnsaved(texts.common.unsaved.contact, () =>
      this.editors.all().some((editor) => this.formDraft.isUnsaved(editor)),
    );
    onAnyAccountEvent<ContactChangesSummary>(CONTACT_CHANGES_EVENT, (summary, accountId) =>
      this.onChangesApplied(summary, accountId),
    );
  }

  /** Zeigt die Kontakte eines Ordners, mit `null` alle. */
  selectFolder(folderId: string | null): void {
    this.selectedFolderId.set(folderId);
  }

  /** Wählt einen Kontakt; ein offenes Formular schließt sich, mit Eingaben erst nach Rückfrage. */
  select(contactId: string | null): void {
    this.leaveEditor(() => {
      this.selectedId.set(contactId);
      this.changes.errors.setShown();
    });
  }

  /** Öffnet das Formular für einen neuen Kontakt im gewählten Ordner, auf Wunsch vorbelegt. */
  startCreate(prefill?: ContactPrefill): void {
    const folderId = this.targetFolderId();
    this.leaveEditor(() => {
      this.selectedId.set(null);
      this.changes.errors.setShown();
      this.editors.setShown({ mode: "create", folderId, prefill });
    });
  }

  /**
   * Ordner für einen neuen Kontakt, `null` für den Standardordner. Unter „Alle
   * Konten“ hat jedes Konto einen; dort ist es immer ein bestimmter.
   */
  private targetFolderId(): string | null {
    const folder = this.selectedFolder();
    if (folder && (!folder.isDefault || this.session.joint())) {
      return folder.id;
    }
    if (!this.session.joint() || !this.folders.hasValue()) {
      return null;
    }
    const defaults = this.folders.value().filter((f) => f.isDefault);
    const accountId = this.session.account()?.id;
    return (defaults.find((f) => f.accountId === accountId) ?? defaults[0])?.id ?? null;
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
    const view = this.session.view();
    this.unsaved.ask(this.formDraft.unsaved(), texts.common.unsaved.contact, () => {
      this.editors.set(view, null);
      then();
    });
  }

  /** Legt einen Kontakt im Konto seines Ordners an und wählt ihn aus. Wirft den Fehler des Kerns. */
  async createContact(input: ContactInput): Promise<void> {
    const view = this.session.view();
    const folder = input.folderId ? this.session.resolve(input.folderId) : null;
    const accountId = folder?.accountId ?? this.session.requireAccountId();
    const isDefault =
      this.folders.hasValue() &&
      this.folders.value().some((f) => f.id === input.folderId && f.isDefault);
    const id = await this.api.createContact(accountId, {
      ...input,
      folderId: folder && !isDefault ? folder.id : null,
    });
    this.editors.set(view, null);
    if (this.session.view() === view) {
      this.selectedId.set(this.session.keyOf(accountId, id));
    }
    this.afterChange();
  }

  /** Ändert einen Kontakt. Wirft den Fehler des Kerns. */
  async updateContact(contactId: string, input: ContactInput): Promise<void> {
    const view = this.session.view();
    const { accountId, id } = this.session.resolve(contactId);
    await this.api.updateContact(accountId, id, input);
    this.editors.set(view, null);
    this.afterChange();
  }

  /** Löscht einen Kontakt; Fehler stehen in `changes.errors`. */
  async deleteContact(contactId: string): Promise<boolean> {
    const { accountId, id } = this.session.resolve(contactId);
    const done = await this.changes.errors.attempt(async () => {
      await this.api.deleteContact(accountId, id);
      if (this.selectedId() === contactId) {
        this.selectedId.set(null);
      }
    }, accountId);
    this.afterChange();
    return done;
  }

  search(text: string): void {
    this.searchInput.set(text);
    clearTimeout(this.searchTimer);
    const query = text.trim();
    if (!query) {
      this.searchQuery.set("");
      return;
    }
    const view = this.session.view();
    this.searchTimer = setTimeout(() => {
      if (view === this.session.view()) {
        this.searchQuery.set(query);
      }
    }, CONTACT_SEARCH_DELAY_MS);
  }

  clearSearch(): void {
    this.search("");
  }

  /** Kontakt mit dieser Mailadresse; `null`, wenn es keinen gibt oder das Lesen scheitert. */
  async findByAddress(address: string): Promise<string | null> {
    const ids = this.session.shownIds();
    const found = await Promise.all(ids.map((id) => this.findIn(id, address)));
    const index = found.findIndex((id) => id !== null);
    return index < 0 ? null : this.session.keyOf(ids[index], found[index]!);
  }

  private async findIn(accountId: string, address: string): Promise<string | null> {
    const wanted = address.toLowerCase();
    try {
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

  /**
   * Nach angenommenen Änderungen: Neue Kontakte heißen jetzt wie beim
   * Anbieter, Auswahl und Formular folgen ihnen.
   */
  private onChangesApplied(summary: ContactChangesSummary, accountId: string): void {
    const shown = this.session.shows(accountId);
    for (const { localId, id } of summary.created ?? []) {
      if (shown && this.selectedId() === this.session.keyOf(accountId, localId)) {
        this.selectedId.set(this.session.keyOf(accountId, id));
      }
      // Ein Formular kann beim Konto offen sein und ein anderes unter „Alle Konten“.
      for (const [view, was, now] of [
        [accountId, localId, id],
        [JOINT_VIEW, ownedKey(accountId, localId), ownedKey(accountId, id)],
      ]) {
        const editor = this.editors.of(view);
        if (editor?.mode === "edit" && editor.contact.id === was) {
          const renamed: ContactEditor = { mode: "edit", contact: { ...editor.contact, id: now } };
          this.formDraft.move(editor, renamed);
          this.editors.set(view, renamed);
        }
      }
    }
    if (shown) {
      this.afterChange();
    }
  }

  private async loadContacts(
    ids: readonly string[],
    folderKey: string | null,
    query: string | null,
  ): Promise<OwnedContact[]> {
    const folder = folderKey === null ? null : this.session.resolve(folderKey);
    const contacts = await loadOwned(folder ? [folder.accountId] : ids, (id) =>
      this.api.contacts(id, folder?.id ?? null, query),
    );
    const named = contacts.map((c) => ({ ...c, ...this.keysOf(c.accountId, c) }));
    // Jedes Konto kommt schon sortiert an.
    return ids.length > 1
      ? named.sort((a, b) => BY_NAME.compare(a.name ?? "", b.name ?? ""))
      : named;
  }

  private keysOf(accountId: string, { id, folderId }: { id: string; folderId: string }) {
    return {
      id: this.session.keyOf(accountId, id),
      folderId: this.session.keyOf(accountId, folderId),
    };
  }

  /** `undefined` ohne Konto. */
  private shownIds(): readonly string[] | undefined {
    const ids = this.session.shownIds();
    return ids.length > 0 ? ids : undefined;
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

import {
  ApplicationRef,
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  afterRenderEffect,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  output,
  resource,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { Combobox, ComboboxPopup, ComboboxWidget } from "@angular/aria/combobox";
import { Listbox, Option } from "@angular/aria/listbox";

import { Icon } from "../../shared/icons/icon";
import { chordLabel } from "../../shared/shortcuts/key-chord";
import {
  SHORTCUTS,
  ShortcutDefinition,
  ShortcutId,
  ariaShortcuts,
  withShortcut,
} from "../../shared/shortcuts/shortcut-catalog";
import { ShortcutService } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { AutoReplyAccount } from "../account/own-account";
import { SessionStore } from "../account/session-store";
import { CalendarStore, CalendarView } from "../calendar/calendar-store";
import { nextFullHour } from "../calendar/event-form-model";
import { ContactsStore } from "../contacts/contacts-store";
import { ComposeStore } from "../mail/compose-store";
import { folderRows } from "../mail/folder-tree";
import { LabelChanges } from "../mail/label-changes";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailApi, MessageSummary } from "../mail/mail-api";
import { MailLabelStore } from "../mail/mail-label-store";
import { MailStore } from "../mail/mail-store";
import { receivedLabel } from "../mail/received-label";
import { RecipientSuggestion, SuggestionsApi } from "../mail/suggestions-api";
import { WorkspaceStore } from "../workspace/workspace-store";
import { FinderGroup, FinderItem, matching } from "./finder-items";
import type { FinderTarget, FinderTargets } from "./finder-targets";

/** Pause nach dem letzten Tastendruck, bevor gesucht wird. */
export const FIND_DELAY_MS = 150;
const MAIL_LIMIT = 5;
const PEOPLE_LIMIT = 4;
const FOLDER_LIMIT = 5;
const COMMAND_LIMIT = 5;
/** Ohne Eingabe stehen Ordner und Labels ganz da. */
const ALL = 200;

interface Found {
  query: string;
  people: RecipientSuggestion[];
  mails: MessageSummary[];
}

/**
 * Das eine Suchfeld für alles: findet Mails, Ordner, Labels, Personen und Befehle.
 * Ohne Eingabe zeigt es Befehle und alle Ordner und Labels. Pfeiltasten wählen, Enter
 * öffnet, Esc schließt. Wohin ein Treffer führt, sagt die Oberfläche (`targets`).
 */
@Component({
  selector: "app-finder",
  imports: [AccountTag, Combobox, ComboboxPopup, ComboboxWidget, Icon, Listbox, Option],
  templateUrl: "./finder.html",
  styleUrl: "./finder.css",
  host: { role: "search", "[class.framed]": "framed()" },
})
export class Finder {
  protected readonly t = texts.finder;
  private readonly mailApi = inject(MailApi);
  private readonly suggestions = inject(SuggestionsApi);
  protected readonly session = inject(SessionStore);
  private readonly mail = inject(MailStore);
  private readonly labels = inject(MailLabelStore);
  private readonly actions = inject(MailActionsStore);
  private readonly labelChanges = inject(LabelChanges);
  private readonly app = inject(ApplicationRef);
  private readonly compose = inject(ComposeStore);
  private readonly contacts = inject(ContactsStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly autoReply = inject(AutoReplyAccount);
  private readonly shortcuts = inject(ShortcutService);
  private readonly injector = inject(Injector);

  readonly targets = input.required<FinderTargets>();
  /** Steht in einem Dialog: Die Treffer gehören dann zu dessen Fläche, statt darüber zu liegen. */
  readonly framed = input(false);
  /** Gewählter Eintrag, unmittelbar bevor er sich öffnet. */
  readonly picked = output<FinderItem>();
  /** Esc: Die Eingabe ist verworfen. */
  readonly dismissed = output<void>();

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>("field");
  private readonly listbox = viewChild(Listbox);

  protected readonly title = withShortcut(texts.workspace.search, "find");
  protected readonly keys = ariaShortcuts("find");
  protected readonly keyHint = chordLabel(SHORTCUTS.find.keys[0]).join(" ");

  protected readonly text = signal("");
  private readonly query = computed(() => this.text().trim());
  private readonly focused = signal(false);
  /** Wert der Liste; nach jeder Wahl wieder leer. */
  protected readonly selection = signal<string[]>([]);
  /** Was vor dem Suchfeld den Fokus hatte; Esc führt dorthin zurück. */
  private before: HTMLElement | null = null;

  private readonly search = resource({
    params: () => {
      const ids = this.session.shownIds();
      const query = this.query();
      return ids.length > 0 && this.focused() && query ? { ids, query } : undefined;
    },
    loader: async ({ params: { ids, query }, abortSignal }): Promise<Found> => {
      await new Promise((resolve) => setTimeout(resolve, FIND_DELAY_MS));
      if (abortSignal.aborted) {
        return { query, people: [], mails: [] };
      }
      const [people, mails] = await Promise.all([
        Promise.all(
          ids.map((id) =>
            this.suggestions.suggestRecipients(id, query, PEOPLE_LIMIT).catch(() => []),
          ),
        ),
        Promise.all(
          ids.map((id) => this.mailApi.searchMessages(id, query, false).catch(() => [])),
        ),
      ]);
      return { query, people: mergePeople(people), mails: mergeMails(mails) };
    },
  });
  /** Beim Weitertippen bleiben die letzten Treffer stehen, bis die neuen da sind. */
  private readonly found = linkedSignal<
    { view: string | undefined; typed: boolean; found: Found | null },
    Found | null
  >({
    source: () => ({
      view: this.session.view(),
      typed: this.query() !== "",
      found: this.search.hasValue() ? this.search.value() : null,
    }),
    computation: ({ view, typed, found }, previous) => {
      const kept = previous && previous.source.view === view ? previous.value : null;
      return typed ? (found ?? kept) : null;
    },
  });

  /** Ordner je gezeigtem Konto. */
  private readonly folderGroups = computed(() =>
    this.session.shownIds().map((accountId) => {
      const account = this.session.shownName(accountId);
      return {
        label: account ? this.t.foldersIn(account) : this.t.folders,
        items: folderRows(this.mail.foldersOf(accountId), new Set()).map(
          ({ folder, icon }): FinderItem => ({
            id: `folder:${this.session.keyOf(accountId, folder.id)}`,
            icon,
            title: folder.name,
            detail: folder.unreadCount > 0 ? this.t.unread(folder.unreadCount) : undefined,
            accountId,
            run: () => this.targets().openFolder(folder.id, accountId),
          }),
        ),
      };
    }),
  );

  /** Eigene Labels je gezeigtem Konto, auch solche, die in der Ordnerleiste fehlen. */
  private readonly labelGroups = computed(() =>
    this.session.shownIds().map((accountId) => {
      const account = this.session.shownName(accountId);
      return {
        label: account ? this.t.labelsIn(account) : this.t.labels,
        items: this.labels.of(accountId).map(
          ({ id, name, unreadCount }): FinderItem => ({
            id: `label:${this.session.keyOf(accountId, id)}`,
            icon: "label",
            title: name,
            detail: unreadCount > 0 ? this.t.unread(unreadCount) : undefined,
            accountId,
            run: () => this.targets().openFolder(id, accountId),
          }),
        ),
      };
    }),
  );

  private readonly commands = computed<FinderItem[]>(() => {
    const { home, everyone, otherLayout } = this.targets();
    const [calendar, contacts] = [this.workspace.has("calendar"), this.workspace.has("contacts")];
    const onlyIf = (available: boolean, ...items: FinderItem[]) => (available ? items : []);
    return [
      ...onlyIf(
        this.compose.canWrite(),
        this.command("mailNew", "compose", this.t.newMail, () => {
          if (!this.compose.draft()) {
            this.compose.openNew();
          }
          this.workspace.select("mail");
        }),
      ),
      ...onlyIf(
        calendar,
        this.command("calendarNew", "plus", this.t.newEvent, () => this.newEvent()),
      ),
      ...onlyIf(
        contacts,
        this.command("contactsNew", "contacts", this.t.newContact, () => {
          if (!this.contacts.editor()) {
            this.contacts.startCreate();
          }
          this.workspace.select("contacts");
        }),
      ),
      {
        ...this.command("mailSync", "refresh", this.t.syncMail, () => {
          void this.mail.syncAll();
        }),
        stays: true,
      },
      ...onlyIf(
        this.actions.labelAccount(this.mail.selectedEntries()) !== null,
        {
          ...this.command("mailLabel", "label", this.t.changeLabels, () => this.changeLabels()),
          stays: true,
        },
      ),
      ...this.session
        .shownIds()
        .filter((accountId) => this.session.placesByLabel(accountId))
        .map((accountId) => ({
          id: `command:newLabel:${accountId}`,
          icon: "label" as const,
          ...this.t.newLabel,
          accountId,
          stays: true,
          run: () =>
            this.labelChanges.start({ kind: "create", accountId, parentId: null, name: "" }),
        })),
      this.command("areaMail", "inbox", home, home.run),
      ...onlyIf(
        calendar,
        this.command("calendarDay", "calendar", this.t.day, () =>
          this.showCalendar("timeGridDay"),
        ),
        this.command("calendarWeek", "calendar", this.t.week, () =>
          this.showCalendar("timeGridWeek"),
        ),
        this.command("calendarMonth", "calendar", this.t.month, () =>
          this.showCalendar("dayGridMonth"),
        ),
      ),
      ...onlyIf(contacts, this.command("areaContacts", "contacts", everyone, everyone.run)),
      this.command("areaSettings", "settings", this.t.settings, () =>
        this.workspace.select("settings"),
      ),
      ...onlyIf(this.autoReply.available(), {
        id: "command:absence",
        icon: "reply",
        ...this.t.absence,
        run: () => this.workspace.openSettings("settings-absence"),
      }),
      {
        ...this.command("help", "keyboard", this.t.shortcuts, () =>
          this.shortcuts.setHelpOpen(true),
        ),
        stays: true,
      },
      ...this.session
        .accounts()
        .filter((account) => this.session.joint() || !this.session.shows(account.id))
        .map((account) => {
          const { title, also } = account.mailbox ? this.t.showMailbox : this.t.showAccount;
          return {
            id: `account:${account.id}`,
            icon: "contacts" as const,
            title: title(account.email),
            also: `${also} ${account.displayName ?? ""}`,
            run: () => this.session.show(account.id),
          };
        }),
      ...(this.session.canJoin() && !this.session.joint()
        ? [
            {
              id: "account:all",
              icon: "contacts" as const,
              ...this.t.showAllAccounts,
              run: () => this.session.showAll(),
            },
          ]
        : []),
      { id: "layout", icon: "undo", ...otherLayout },
    ];
  });

  protected readonly groups = computed<FinderGroup[]>(() => {
    const query = this.query();
    const folderGroups = this.folderGroups();
    const labelGroups = this.labelGroups();
    const commands = matching(this.commands(), query, query ? COMMAND_LIMIT : ALL);
    if (!query) {
      return [
        { label: this.t.commands, items: commands },
        ...[...folderGroups, ...labelGroups].filter((group) => group.items.length > 0),
      ];
    }
    const folders = matching(folderGroups.flatMap((g) => g.items), query, FOLDER_LIMIT);
    const labels = matching(labelGroups.flatMap((g) => g.items), query, FOLDER_LIMIT);
    const found = this.found();
    const now = new Date();
    return [
      { label: this.t.folders, items: folders },
      { label: this.t.labels, items: labels },
      { label: this.t.commands, items: commands },
      {
        label: this.t.people,
        items: (found?.people ?? []).map((p) => ({
          id: `person:${p.address}`,
          icon: "contacts" as const,
          title: p.name ?? p.address,
          detail: this.targets().personDetail(p),
          run: () => this.targets().openPerson(p),
        })),
      },
      {
        label: this.t.mails,
        items: [
          ...(found?.mails ?? []).slice(0, MAIL_LIMIT).map((m) => ({
            id: `mail:${this.session.keyOf(m.accountId, m.id)}`,
            accountId: m.accountId,
            icon: "mail" as const,
            title: m.subject || texts.common.noSubject,
            detail: [m.fromName || m.fromAddress, receivedLabel(m.receivedAt, now)]
              .filter(Boolean)
              .join(", "),
            run: () => this.targets().openMail(m, found!.query),
          })),
          {
            id: "all",
            icon: "search" as const,
            title: this.t.allMailsWith(query),
            run: () => this.targets().openHits(query),
          },
        ],
      },
    ].filter((group) => group.items.length > 0);
  });

  protected readonly expanded = signal(false);

  constructor() {
    // Neue Eingabe: Der erste Eintrag ist wieder der, den Enter öffnet.
    const first = computed(() => `${this.query()}\n${this.groups()[0]?.items[0]?.id}`);
    afterRenderEffect(() => {
      first();
      const listbox = this.listbox();
      if (listbox) {
        // `gotoFirst` liest den Zustand der Liste; der soll nicht mitlaufen.
        untracked(() => listbox.gotoFirst());
      }
    });
    // Endet die Suche in den Mails, gehört auch ihr Begriff nicht mehr ins Feld.
    let searching = false;
    effect(() => {
      const now = this.mail.searching();
      if (searching && !now) {
        this.text.set("");
      }
      searching = now;
    });
  }

  protected entered({ relatedTarget }: FocusEvent): void {
    this.before = relatedTarget instanceof HTMLElement ? relatedTarget : null;
    this.focused.set(true);
    this.expanded.set(true);
  }

  protected left(): void {
    this.focused.set(false);
    this.expanded.set(false);
  }

  /** Esc verwirft die Eingabe. Gezeigte Treffer bleiben samt ihrem Begriff stehen. */
  protected escape(event: Event): void {
    event.preventDefault();
    this.text.set(this.mail.searching() ? this.mail.query() : "");
    this.field().nativeElement.blur();
    if (this.before?.isConnected) {
      this.before.focus();
    }
    this.dismissed.emit();
  }

  protected pick(values: readonly string[]): void {
    const item = this.groups()
      .flatMap((g) => g.items)
      .find((i) => i.id === values[0]);
    this.selection.set([]);
    if (!item) {
      return;
    }
    if (item.id !== "all") {
      this.text.set("");
    }
    // Ohne Fokus im Feld holt ihn sich das Ziel (`rescueFocus`).
    this.field().nativeElement.blur();
    this.picked.emit(item);
    item.run();
  }

  focus(): void {
    const field = this.field().nativeElement;
    field.focus();
    field.select();
    this.expanded.set(true);
  }

  private command(
    id: ShortcutId,
    icon: FinderItem["icon"],
    { title, also }: Pick<FinderTarget, "title" | "also">,
    run: () => void,
  ): FinderItem {
    // Andere Kürzel wirken nur in ihrem Bereich und stehen deshalb nicht dabei.
    const { group, keys }: ShortcutDefinition = SHORTCUTS[id];
    const detail = group === "general" ? chordLabel(keys[0]).join("+") : undefined;
    return { id: `command:${id}`, icon, title, also, detail, run };
  }

  /** Was ein Screenreader zu einem Eintrag sagt. */
  protected labelOf({ title, detail, accountId }: FinderItem): string {
    const account = accountId && this.session.shownName(accountId);
    return [title, detail, account && texts.common.account(account)].filter(Boolean).join(", ");
  }

  /** Öffnet die Auswahl der Labels an der offenen Mail; aus einem anderen Bereich kommt sie erst wieder. */
  private changeLabels(): void {
    this.workspace.select("mail");
    // In der klassischen Oberfläche gibt es das Suchfeld bis dahin nicht mehr.
    afterNextRender(() => this.shortcuts.trigger("mailLabel"), { injector: this.app.injector });
  }

  private showCalendar(view: CalendarView): void {
    const calendar = this.injector.get(CalendarStore);
    calendar.setView(view);
    calendar.showDay(new Date());
    this.workspace.select("calendar");
  }

  private newEvent(): void {
    const calendar = this.injector.get(CalendarStore);
    const readOnly = calendar.calendars.hasValue() && calendar.editableCalendars().length === 0;
    if (!calendar.editor() && !readOnly) {
      const start = nextFullHour();
      calendar.startCreate(start, new Date(start.getTime() + 3_600_000), false);
    }
    this.workspace.select("calendar");
  }
}

/** Reihum aus jedem Konto, damit keines die anderen verdrängt; jede Adresse einmal. */
function mergePeople(lists: readonly RecipientSuggestion[][]): RecipientSuggestion[] {
  const merged = new Map<string, RecipientSuggestion>();
  for (let i = 0; i < PEOPLE_LIMIT; i++) {
    for (const person of lists.flatMap((list) => list.slice(i, i + 1))) {
      const key = person.address.toLowerCase();
      // Ein Kontakt sagt mehr als jemand, der nur geschrieben hat.
      if (!merged.has(key) || (person.source === "contact" && merged.get(key)!.source !== "contact")) {
        merged.set(key, person);
      }
    }
  }
  return [...merged.values()].slice(0, PEOPLE_LIMIT);
}

/** Treffer eines Kontos bleiben, wie der Kern sie sortiert; mehrere stehen nach Datum. */
function mergeMails(lists: readonly MessageSummary[][]): MessageSummary[] {
  return lists.length === 1
    ? lists[0]
    : lists.flat().sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? ""));
}

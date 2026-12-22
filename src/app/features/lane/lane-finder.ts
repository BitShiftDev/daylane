import {
  Component,
  ElementRef,
  Injector,
  afterRenderEffect,
  computed,
  effect,
  inject,
  linkedSignal,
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
import { ShortcutService, registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { CalendarStore, CalendarView } from "../calendar/calendar-store";
import { nextFullHour } from "../calendar/event-form-model";
import { ContactsStore } from "../contacts/contacts-store";
import { ComposeStore } from "../mail/compose-store";
import { folderRows } from "../mail/folder-tree";
import { MailApi, MessageSummary } from "../mail/mail-api";
import { MailStore } from "../mail/mail-store";
import { receivedLabel } from "../mail/received-label";
import { RecipientSuggestion, SuggestionsApi } from "../mail/suggestions-api";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { FinderGroup, FinderItem, matching } from "./finder-items";
import { FolderStore } from "./folder-store";
import { LaneNavigator } from "./lane-navigator";
import { PersonStore } from "./person-store";

/** Pause nach dem letzten Tastendruck, bevor gesucht wird. */
export const FIND_DELAY_MS = 150;
const MAIL_LIMIT = 5;
const PEOPLE_LIMIT = 4;
const FOLDER_LIMIT = 5;
const COMMAND_LIMIT = 5;
/** Ohne Eingabe stehen die Ordner ganz da. */
const ALL = 200;

interface Found {
  query: string;
  people: RecipientSuggestion[];
  mails: MessageSummary[];
}

/**
 * Das eine Suchfeld der neuen Oberfläche: findet Mails, Ordner, Personen und
 * Befehle. Ohne Eingabe zeigt es Befehle und alle Ordner. Pfeiltasten wählen,
 * Enter öffnet, Esc schließt.
 */
@Component({
  selector: "app-lane-finder",
  imports: [Combobox, ComboboxPopup, ComboboxWidget, Icon, Listbox, Option],
  templateUrl: "./lane-finder.html",
  styleUrl: "./lane-finder.css",
  host: { role: "search" },
})
export class LaneFinder {
  private readonly mailApi = inject(MailApi);
  private readonly suggestions = inject(SuggestionsApi);
  private readonly mail = inject(MailStore);
  private readonly compose = inject(ComposeStore);
  private readonly contacts = inject(ContactsStore);
  private readonly people = inject(PersonStore);
  private readonly folders = inject(FolderStore);
  private readonly navigator = inject(LaneNavigator);
  private readonly workspace = inject(WorkspaceStore);
  private readonly settings = inject(SettingsStore);
  private readonly shortcuts = inject(ShortcutService);
  private readonly injector = inject(Injector);

  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>("field");
  private readonly listbox = viewChild(Listbox);

  protected readonly title = withShortcut("Suchen", "find");
  protected readonly keys = ariaShortcuts("find");

  protected readonly text = signal("");
  private readonly query = computed(() => this.text().trim());
  private readonly focused = signal(false);
  /** Wert der Liste; nach jeder Wahl wieder leer. */
  protected readonly selection = signal<string[]>([]);
  /** Was vor dem Suchfeld den Fokus hatte; Esc führt dorthin zurück. */
  private before: HTMLElement | null = null;

  private readonly search = resource({
    params: () => (this.focused() && this.query() ? this.query() : undefined),
    loader: async ({ params: query, abortSignal }): Promise<Found> => {
      await new Promise((resolve) => setTimeout(resolve, FIND_DELAY_MS));
      if (abortSignal.aborted) {
        return { query, people: [], mails: [] };
      }
      const [people, mails] = await Promise.all([
        this.suggestions.suggestRecipients(query, PEOPLE_LIMIT).catch(() => []),
        this.mailApi.searchMessages(query, false).catch(() => []),
      ]);
      return { query, people, mails };
    },
  });
  /** Beim Weitertippen bleiben die letzten Treffer stehen, bis die neuen da sind. */
  private readonly found = linkedSignal<{ typed: boolean; found: Found | null }, Found | null>({
    source: () => ({
      typed: this.query() !== "",
      found: this.search.hasValue() ? this.search.value() : null,
    }),
    computation: ({ typed, found }, previous) =>
      typed ? (found ?? previous?.value ?? null) : null,
  });

  private readonly folderItems = computed<FinderItem[]>(() =>
    folderRows(this.mail.folders.hasValue() ? this.mail.folders.value() : [], new Set()).map(
      ({ folder, icon }) => ({
        id: `folder:${folder.id}`,
        icon,
        title: folder.name,
        detail: folder.unreadCount > 0 ? `${folder.unreadCount} ungelesen` : undefined,
        run: () => this.navigator.openFolder(folder.id),
      }),
    ),
  );

  private readonly commands: FinderItem[] = [
    this.command("mailNew", "compose", "Neue Mail", "schreiben verfassen", () => {
      if (!this.compose.draft()) {
        this.compose.openNew();
      }
      this.workspace.select("mail");
    }),
    this.command("calendarNew", "plus", "Neuer Termin", "anlegen Kalender", () => this.newEvent()),
    this.command("contactsNew", "contacts", "Neuer Kontakt", "anlegen Person", () => {
      if (!this.contacts.editor()) {
        this.contacts.startCreate();
      }
      this.workspace.select("contacts");
    }),
    this.command("mailSync", "refresh", "Mails abrufen", "aktualisieren synchronisieren", () => {
      void this.mail.syncAll();
    }),
    this.command("areaMail", "inbox", "Zu „Angekommen“", "Mail Posteingang", () => {
      this.folders.hide();
      this.workspace.select("mail");
    }),
    this.command("calendarDay", "calendar", "Heute im Kalender", "Tag Tagesansicht", () =>
      this.showCalendar("timeGridDay"),
    ),
    this.command("calendarWeek", "calendar", "Woche im Kalender", "Wochenansicht", () =>
      this.showCalendar("timeGridWeek"),
    ),
    this.command("calendarMonth", "calendar", "Monat im Kalender", "Monatsansicht", () =>
      this.showCalendar("dayGridMonth"),
    ),
    this.command("areaContacts", "contacts", "Alle Personen", "Kontakte Verzeichnis", () => {
      this.people.close();
      this.workspace.select("contacts");
    }),
    this.command("areaSettings", "settings", "Einstellungen", "Konto Optionen", () =>
      this.workspace.select("settings"),
    ),
    this.command("help", "keyboard", "Tastenkürzel", "Hilfe Übersicht", () =>
      this.shortcuts.setHelpOpen(true),
    ),
    {
      id: "classic",
      icon: "undo",
      title: "Zur klassischen Oberfläche wechseln",
      also: "alte Layout Ansicht umschalten",
      run: () => this.settings.update("general", { layout: "classic" }),
    },
  ];

  protected readonly groups = computed<FinderGroup[]>(() => {
    const query = this.query();
    const folders = matching(this.folderItems(), query, query ? FOLDER_LIMIT : ALL);
    const commands = matching(this.commands, query, query ? COMMAND_LIMIT : ALL);
    if (!query) {
      return [
        { label: "Befehle", items: commands },
        { label: "Ordner", items: folders },
      ];
    }
    const found = this.found();
    const now = new Date();
    return [
      { label: "Ordner", items: folders },
      { label: "Befehle", items: commands },
      {
        label: "Personen",
        items: (found?.people ?? []).map((p) => ({
          id: `person:${p.address}`,
          icon: "contacts" as const,
          title: p.name ?? p.address,
          detail: p.name ? p.address : undefined,
          run: () => this.navigator.openPerson(p.address, p.name),
        })),
      },
      {
        label: "Mails",
        items: [
          ...(found?.mails ?? []).slice(0, MAIL_LIMIT).map((m) => ({
            id: `mail:${m.id}`,
            icon: "mail" as const,
            title: m.subject || "(kein Betreff)",
            detail: [m.fromName || m.fromAddress, receivedLabel(m.receivedAt, now)]
              .filter(Boolean)
              .join(", "),
            run: () => this.navigator.openMail(m, found!.query),
          })),
          {
            id: "all",
            icon: "search" as const,
            title: `Alle Mails mit „${query}“`,
            run: () => this.navigator.openHits(query),
          },
        ],
      },
    ].filter((group) => group.items.length > 0);
  });

  protected readonly expanded = signal(false);

  constructor() {
    registerShortcuts({
      find: () => this.focus(),
      mailSearch: () => this.focus(),
      contactsSearch: () => this.focus(),
    });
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
    item.run();
  }

  private focus(): void {
    const field = this.field().nativeElement;
    field.focus();
    field.select();
    this.expanded.set(true);
  }

  private command(
    id: ShortcutId,
    icon: FinderItem["icon"],
    title: string,
    also: string,
    run: () => void,
  ): FinderItem {
    // Andere Kürzel wirken nur in ihrem Bereich und stehen deshalb nicht dabei.
    const { group, keys }: ShortcutDefinition = SHORTCUTS[id];
    const detail = group === "general" ? chordLabel(keys[0]).join("+") : undefined;
    return { id: `command:${id}`, icon, title, also, detail, run };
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

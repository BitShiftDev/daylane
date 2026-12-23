import {
  Service,
  computed,
  effect,
  inject,
  linkedSignal,
  resource,
  signal,
  untracked,
} from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { ComposeStore } from "../mail/compose-store";
import { moveTargets } from "../mail/folder-tree";
import { MailAction } from "../mail/mail-api";
import { MailActionsStore, removes } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { ArrivedApi } from "./arrived-api";
import { MailUndo, UndoStep, describe, entrySubject } from "./mail-undo";
import { planLabel } from "./plan-format";
import { PlanApi, planTime } from "./plan-api";
import { PlanStore } from "./plan-store";
import { RowSelection } from "./row-selection";

/** So viele Zeilen zeigt eine Gruppe zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const GROUP_STEP = 50;

const WEEK_MS = 7 * 86_400_000;

export type GroupId = "people" | "automatic";

/** Erledigte Mails, die auf die Wahl des Zielordners warten. */
interface PendingDone {
  entries: MailListEntry[];
  text: string | null;
}

/**
 * „Angekommen“: die Mails im Posteingang, die weder erledigt noch eingeplant sind, nach
 * Menschen und automatischen Absendern getrennt. Baut auf `MailStore` auf, der
 * dafür den Posteingang gewählt hat und die offene Mail samt Verlauf hält;
 * hier liegen Gruppen, Mehrfachauswahl, „Erledigt“, Einplanen und „Rückgängig“.
 */
@Service()
export class ArrivedStore {
  private readonly api = inject(ArrivedApi);
  private readonly planApi = inject(PlanApi);
  private readonly plans = inject(PlanStore);
  private readonly undoing = inject(MailUndo);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly compose = inject(ComposeStore);
  private readonly session = inject(SessionStore);

  private readonly accountId = computed(() => this.session.account()?.id);

  private readonly state = resource({
    params: () => this.accountId(),
    loader: ({ params: accountId }) => this.api.state(accountId),
  });
  /** Gilt, falls sich der gespeicherte Beginn nicht lesen lässt. */
  private readonly fallbackSince = Date.now() - WEEK_MS;

  /** Ab wann eine Mail als angekommen gilt; `null`, bis es gelesen ist. */
  readonly since = computed(() => {
    if (this.state.hasValue()) {
      return Date.parse(this.state.value().since);
    }
    return this.state.error() ? this.fallbackSince : null;
  });

  private readonly senders = computed(
    () =>
      new Map(
        (this.state.hasValue() ? this.state.value().senders : []).map((s) => [
          s.address,
          s.isPerson,
        ]),
      ),
  );

  private readonly errorState = signal<CommandError | null>(null);
  /** Warum sich eine Sortierung oder der Ordner für Erledigtes nicht merken ließ. */
  readonly error = this.errorState.asReadonly();

  private readonly inbox = computed(() => {
    const folder = this.mail.selectedFolder();
    return folder?.role === "inbox" && !this.mail.searching() ? folder : null;
  });

  private readonly inboxEntries = computed(() =>
    this.inbox() && this.mail.entries.hasValue() ? this.mail.entries.value() : null,
  );

  /**
   * Gerade weggeräumte Mails (`latest.id`), damit sie sofort verschwinden.
   * Sobald die Liste neu gelesen ist, gilt wieder nur sie.
   */
  private readonly leaving = linkedSignal<unknown, ReadonlySet<string>>({
    source: this.inboxEntries,
    computation: () => new Set(),
  });

  /** Alles Angekommene, neueste zuerst; `null`, bis es geladen ist. */
  readonly entries = computed<MailListEntry[] | null>(() => {
    const entries = this.inboxEntries();
    const since = this.since();
    if (!entries || since === null || !this.plans.ready()) {
      return null;
    }
    const planned = this.plans.active();
    const leaving = this.leaving();
    return entries.filter(
      ({ latest }) =>
        !leaving.has(latest.id) &&
        !planned.has(latest.id) &&
        (!latest.receivedAt || Date.parse(latest.receivedAt) >= since),
    );
  });

  private readonly limits = linkedSignal<unknown, Record<GroupId, number>>({
    source: this.accountId,
    computation: () => ({ people: GROUP_STEP, automatic: GROUP_STEP }),
  });

  /** Beide Gruppen vollständig (`all`) und so weit, wie sie gerade zu sehen sind (`shown`). */
  readonly groups = computed(() => {
    const entries = this.entries() ?? [];
    const limits = this.limits();
    const group = (id: GroupId) => {
      const all = entries.filter((e) => this.isPerson(e) === (id === "people"));
      return { id, all, shown: all.slice(0, limits[id]) };
    };
    return { people: group("people"), automatic: group("automatic") };
  });

  /** Sichtbare Zeilen in der Reihenfolge der Tastatur: erst Menschen, dann automatische. */
  readonly order = computed(() => {
    const { people, automatic } = this.groups();
    return [...people.shown, ...automatic.shown];
  });

  readonly selection = new RowSelection(this.order);

  private readonly movesState = signal(0);
  /** Zählt, wie oft Zeilen verschwanden oder die Gruppe wechselten; der Fokus kann dann weg sein. */
  readonly moves = this.movesState.asReadonly();

  private readonly undoState = linkedSignal<unknown, UndoStep | null>({
    source: this.accountId,
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt; auch eine verworfene Mail. */
  readonly undoStep = computed<UndoStep | null>(
    () => this.compose.discarded() ?? this.undoState(),
  );

  private readonly pendingState = linkedSignal<unknown, PendingDone | null>({
    source: this.accountId,
    computation: () => null,
  });
  /** „Erledigt“ wartet darauf, dass jemand einen Zielordner wählt. */
  readonly pendingDone = this.pendingState.asReadonly();

  constructor() {
    // Die Gruppen und ihre Zahlen sollen alles seit `since` umfassen, auch in einem sehr vollen Posteingang.
    effect(() => {
      const since = this.since();
      const oldest = this.inboxEntries()?.at(-1)?.latest.receivedAt;
      if (since !== null && oldest && Date.parse(oldest) >= since && this.mail.hasMore()) {
        untracked(() => this.mail.loadMore());
      }
    });
  }

  isPerson(entry: MailListEntry): boolean {
    const { fromAddress, fromPerson } = entry.latest;
    return this.senders().get(fromAddress?.toLowerCase() ?? "") ?? fromPerson;
  }

  showMore(group: GroupId): void {
    this.limits.update((limits) => ({ ...limits, [group]: limits[group] + GROUP_STEP }));
  }

  // ---------- Öffnen und Auswählen ----------

  open(key: string): void {
    this.selection.setActive(key);
    this.selection.clear();
    this.undoState.set(null);
    this.pendingState.set(null);
    this.actions.open(key);
  }

  /** Öffnet eine eingeplante Mail über ihren Zettel auf der Spur. */
  openPlanned(messageId: string): void {
    const entry = this.byMessage(messageId);
    if (entry) {
      this.open(entry.key);
    }
  }

  /** Mail-ID einer eingeplanten Zeile, um ihren Zettel wiederzufinden. */
  plannedId(key: string | null): string | null {
    const id = this.inboxEntries()?.find((e) => e.key === key)?.latest.id;
    return id && this.plans.active().has(id) ? id : null;
  }

  private byMessage(messageId: string): MailListEntry | undefined {
    return this.inboxEntries()?.find((e) => e.latest.id === messageId);
  }

  /** Zurück zur Liste; eine angefangene Antwort bleibt als Entwurf. */
  close(): void {
    this.compose.close();
    this.mail.clearSelection();
  }

  /** Nächste oder vorige Mail öffnen; ohne offene Mail die erste bzw. letzte. */
  openAdjacent(offset: 1 | -1): boolean {
    const next = this.selection.adjacent(this.mail.selectedKey(), offset);
    if (!next) {
      return false;
    }
    this.open(next.key);
    return true;
  }

  // ---------- Aktionen ----------

  /**
   * „Erledigt“ archiviert. Ohne Archivordner geht es in den einmal gewählten
   * Ordner; gibt es auch den nicht, fragt die Ansicht erst danach.
   */
  async done(entries: MailListEntry[], text: string | null = null): Promise<void> {
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    const chosen = this.state.hasValue() ? this.state.value().doneFolderId : null;
    if (folders.some((f) => f.role === "archive")) {
      await this.act(entries, { action: "archive" }, text ?? describe(entries, "erledigt"));
    } else if (chosen && moveTargets(folders, null).some((t) => t.id === chosen)) {
      await this.act(
        entries,
        { action: "move", folderId: chosen },
        text ?? describe(entries, "erledigt"),
      );
    } else if (entries.length > 0) {
      this.pendingState.set({ entries, text });
    }
  }

  /** Merkt sich den Ordner für Erledigtes und räumt das Wartende dorthin. */
  async chooseDoneFolder(folderId: string): Promise<void> {
    const pending = this.pendingDone();
    this.pendingState.set(null);
    const saved = await this.save(() =>
      this.api.setDoneFolder(this.session.requireAccountId(), folderId),
    );
    if (saved && this.state.hasValue()) {
      this.state.value.update((s) => s && { ...s, doneFolderId: folderId });
    }
    if (saved && pending) {
      await this.act(
        pending.entries,
        { action: "move", folderId },
        pending.text ?? describe(pending.entries, "erledigt"),
      );
    }
  }

  cancelDone(): void {
    this.pendingState.set(null);
  }

  /** Legt eine Mail auf eine Zeit oder verlegt sie dorthin; sie verschwindet aus der Liste. */
  async plan(messageId: string, start: Date): Promise<void> {
    const entry = this.byMessage(messageId);
    if (!entry) {
      return;
    }
    const accountId = this.session.requireAccountId();
    const { latest } = entry;
    const before = this.plans.active().get(messageId);
    this.undoState.set(null);
    this.takeAway([entry]);
    this.plans.put({ ...latest, messageId, start: planTime(start) });
    if (await this.actions.change(() => this.planApi.plan(accountId, messageId, planTime(start)))) {
      this.undoState.set({
        text: `„${entrySubject(entry)}“ liegt ${planLabel(start, new Date())}`,
        key: entry.key,
        run: () =>
          before
            ? this.planApi.plan(accountId, messageId, before.start)
            : this.planApi.unplan(accountId, messageId),
      });
    } else {
      this.leaving.set(new Set());
    }
  }

  /** Nimmt einer Mail ihren Platz; geöffnet bleibt sie. */
  async unplan(messageId: string): Promise<void> {
    const entry = this.byMessage(messageId);
    const before = this.plans.active().get(messageId);
    if (!entry || !before) {
      return;
    }
    const accountId = this.session.requireAccountId();
    this.undoState.set(null);
    this.plans.remove([messageId]);
    if (await this.actions.change(() => this.planApi.unplan(accountId, messageId))) {
      this.undoState.set({
        text: `„${entrySubject(entry)}“ liegt wieder bei „Angekommen“`,
        key: entry.key,
        run: () => this.planApi.plan(accountId, messageId, before.start),
      });
    }
  }

  /** Führt eine andere Aktion aus der Leiste aus. */
  apply(entries: MailListEntry[], action: MailAction): Promise<void> {
    return this.act(entries, action, this.undoing.describe(entries, action));
  }

  async undo(): Promise<void> {
    if (this.compose.restoreDiscarded()) {
      return;
    }
    const step = this.undoState();
    if (!step) {
      return;
    }
    this.undoState.set(null);
    this.selection.setActive(step.key);
    await this.actions.change(async () => {
      await step.run();
    });
  }

  dismissUndo(): void {
    this.compose.finishDiscard();
    this.undoState.set(null);
  }

  /** Sortiert die Absender von `entries` in die andere Gruppe, auch für künftige Mails. */
  async regroup(entries: MailListEntry[], isPerson: boolean): Promise<void> {
    const addresses = new Set(
      entries.map((e) => e.latest.fromAddress?.toLowerCase()).filter((a): a is string => !!a),
    );
    if (this.state.hasValue()) {
      this.state.value.update(
        (s) =>
          s && {
            ...s,
            senders: [
              ...s.senders.filter((x) => !addresses.has(x.address)),
              ...[...addresses].map((address) => ({ address, isPerson })),
            ],
          },
      );
      this.movesState.update((n) => n + 1);
    }
    const saved = await this.save(async () => {
      const accountId = this.session.requireAccountId();
      for (const address of addresses) {
        await this.api.setSenderGroup(accountId, address, isPerson);
      }
    });
    if (!saved) {
      this.state.reload();
    }
  }

  dismissError(): void {
    this.errorState.set(null);
  }

  private async act(entries: MailListEntry[], action: MailAction, text: string): Promise<void> {
    const folder = this.inbox();
    if (!folder || entries.length === 0) {
      return;
    }
    this.undoState.set(null);
    const prepared = this.undoing.prepare(entries, action, folder.id);
    if (removes(action)) {
      this.takeAway(entries);
      this.plans.remove(entries.map((e) => e.latest.id));
    }
    const run = await prepared;
    if (await this.actions.applyTo(entries, action)) {
      if (run) {
        this.undoState.set({ text, key: entries[0].key, run });
      }
    } else {
      this.leaving.set(new Set());
    }
  }

  /** Zeilen sofort ausblenden, eine davon offene Mail schließen und die nächste Zeile vormerken. */
  private takeAway(entries: MailListEntry[]): void {
    const keys = new Set(entries.map((e) => e.key));
    this.selection.passOn(keys);
    if (keys.has(this.mail.selectedKey() ?? "")) {
      this.close();
    }
    this.leaving.update((ids) => new Set([...ids, ...entries.map((e) => e.latest.id)]));
    this.movesState.update((n) => n + 1);
  }

  private async save(run: () => Promise<void>): Promise<boolean> {
    this.errorState.set(null);
    try {
      await run();
      return true;
    } catch (error) {
      this.errorState.set(toCommandError(error));
      return false;
    }
  }
}

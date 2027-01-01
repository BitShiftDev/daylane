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

import { texts } from "../../texts/texts";
import { groupBy } from "../account/owned";
import { AccountErrors } from "../account/per-account";
import { SessionStore } from "../account/session-store";
import { ComposeStore } from "../mail/compose-store";
import { moveTargets } from "../mail/folder-tree";
import type { MailAction, MessageSummary } from "../mail/mail-api";
import { MailActionsStore, removes } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { ArrivedApi, ArrivedState } from "./arrived-api";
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
  /** Das Konto ohne Archivordner; gefragt wird nach einem aus ihm. */
  accountId: string;
  entries: MailListEntry[];
  /** Mails aus weiteren Konten ohne Zielordner; danach wird als Nächstes gefragt. */
  later: MailListEntry[][];
  text: string | null;
}

/** Eine Aktion für Mails eines Kontos. */
interface Step {
  entries: MailListEntry[];
  action: MailAction;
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

  /** Was „Angekommen“ je gezeigtem Konto gespeichert hat. */
  private readonly states = resource({
    params: () => this.session.shownIds(),
    loader: async ({ params: ids }) =>
      new Map(await Promise.all(ids.map(async (id) => [id, await this.api.state(id)] as const))),
  });
  /** Gilt, falls sich der gespeicherte Beginn nicht lesen lässt. */
  private readonly fallbackSince = Date.now() - WEEK_MS;

  /** Ab wann eine Mail als angekommen gilt, je Konto; `null`, bis es gelesen ist. */
  private readonly since = computed<ReadonlyMap<string, number> | null>(() => {
    if (this.states.hasValue()) {
      const states = [...this.states.value()];
      return new Map(states.map(([id, state]) => [id, Date.parse(state.since)]));
    }
    return this.states.error()
      ? new Map(this.session.shownIds().map((id) => [id, this.fallbackSince]))
      : null;
  });

  /** Ob die Mail neu genug für „Angekommen“ ist; `false`, bis das bekannt ist. */
  isRecent({ accountId, receivedAt }: MessageSummary): boolean {
    const since = this.since();
    return (
      since !== null &&
      (!receivedAt || Date.parse(receivedAt) >= (since.get(accountId) ?? this.fallbackSince))
    );
  }

  /** Von Hand sortierte Absender je Konto. */
  private readonly senders = computed(
    () =>
      new Map(
        [...(this.states.hasValue() ? this.states.value() : [])].map(([id, { senders }]) => [
          id,
          new Map(senders.map((s) => [s.address, s.isPerson])),
        ]),
      ),
  );

  private readonly errors = new AccountErrors();
  /** Warum sich eine Sortierung oder der Ordner für Erledigtes nicht merken ließ. */
  readonly error = this.errors.shown;

  private readonly inbox = computed(() => {
    const folder = this.mail.selectedFolder();
    return folder?.role === "inbox" && !this.mail.searching() ? folder : null;
  });

  private readonly inboxEntries = computed(() =>
    this.inbox() && this.mail.entries.hasValue() ? this.mail.entries.value() : null,
  );

  /**
   * Gerade weggeräumte Mails (`key` der Zeile), damit sie sofort verschwinden.
   * Sobald die Liste neu gelesen ist, gilt wieder nur sie.
   */
  private readonly leaving = linkedSignal<unknown, ReadonlySet<string>>({
    source: this.inboxEntries,
    computation: () => new Set(),
  });

  /** Alles Angekommene, neueste zuerst; `null`, bis es geladen ist. */
  readonly entries = computed<MailListEntry[] | null>(() => {
    const entries = this.inboxEntries();
    if (!entries || this.since() === null || !this.plans.ready()) {
      return null;
    }
    const planned = this.plans.active();
    const leaving = this.leaving();
    return entries.filter(
      ({ key, latest }) =>
        !leaving.has(key) &&
        !planned.has(this.plans.keyOf(latest)) &&
        this.isRecent(latest),
    );
  });

  /**
   * Von einem Konto fehlen noch Mails, die hierher gehören. Die neuesten kommen zuerst;
   * reicht das Vorhandene bis vor den Beginn zurück, fehlt hier nichts mehr.
   */
  readonly incomplete = computed(() => {
    const entries = this.inboxEntries() ?? [];
    return this.session.shownIds().some((id) => {
      const inbox = this.mail.foldersOf(id).find((f) => f.role === "inbox");
      const oldest = entries.filter((e) => e.latest.accountId === id).at(-1);
      return inbox?.olderMissing === true && (!oldest || this.isRecent(oldest.latest));
    });
  });

  private readonly limits = linkedSignal<unknown, Record<GroupId, number>>({
    source: this.session.view,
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
    source: this.session.view,
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt; auch eine verworfene Mail. */
  readonly undoStep = computed<UndoStep | null>(
    () => this.compose.discarded() ?? this.undoState(),
  );

  private readonly pendingState = linkedSignal<unknown, PendingDone | null>({
    source: this.session.view,
    computation: () => null,
  });
  /** „Erledigt“ wartet darauf, dass jemand einen Zielordner wählt. */
  readonly pendingDone = this.pendingState.asReadonly();

  constructor() {
    // Die Gruppen und ihre Zahlen sollen alles seit `since` umfassen, auch in einem sehr vollen Posteingang.
    effect(() => {
      const since = this.since();
      const oldest = this.inboxEntries()?.at(-1)?.latest.receivedAt;
      const earliest = since && Math.min(...since.values());
      if (earliest !== null && oldest && Date.parse(oldest) >= earliest && this.mail.hasMore()) {
        untracked(() => this.mail.loadMore());
      }
    });
  }

  isPerson(entry: MailListEntry): boolean {
    const { accountId, fromAddress, fromPerson } = entry.latest;
    return this.senders().get(accountId)?.get(fromAddress?.toLowerCase() ?? "") ?? fromPerson;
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
  openPlanned(plan: string): void {
    const entry = this.byPlan(plan);
    if (entry) {
      this.open(entry.key);
    }
  }

  /** Schlüssel des Zettels (`PlanStore.keyOf`) einer eingeplanten Zeile, um ihn wiederzufinden. */
  plannedId(key: string | null): string | null {
    const entry = this.inboxEntries()?.find((e) => e.key === key);
    const plan = entry && this.plans.keyOf(entry.latest);
    return plan && this.plans.active().has(plan) ? plan : null;
  }

  /** Zeile zu einem Schlüssel aus `PlanStore.keyOf`. */
  private byPlan(plan: string): MailListEntry | undefined {
    return this.inboxEntries()?.find((e) => this.plans.keyOf(e.latest) === plan);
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
   * Ordner; gibt es auch den nicht, fragt die Ansicht erst danach. Aus
   * mehreren Konten geht jede Mail in den Ordner ihres eigenen; was sich nicht
   * ändern lässt, bleibt liegen.
   */
  async done(entries: MailListEntry[], text: string | null = null): Promise<void> {
    const steps: Step[] = [];
    const homeless: MailListEntry[][] = [];
    for (const own of groupBy(this.actions.changeable(entries), (e) => e.latest.accountId)) {
      const action = this.doneAction(own[0].latest.accountId);
      if (action) {
        steps.push({ entries: own, action });
      } else {
        homeless.push(own);
      }
    }
    const filed = steps.flatMap((s) => s.entries);
    await this.run(steps, text ?? describe(filed, texts.mail.outcomes.done));
    if (homeless.length > 0) {
      const [first, ...later] = homeless;
      this.pendingState.set({ accountId: first[0].latest.accountId, entries: first, later, text });
    }
  }

  private doneAction(accountId: string): MailAction | null {
    const folders = this.mail.foldersOf(accountId);
    if (folders.some((f) => f.role === "archive")) {
      return { action: "archive" };
    }
    const chosen = this.states.hasValue() && this.states.value().get(accountId)?.doneFolderId;
    return chosen && moveTargets(folders, null).some((t) => t.id === chosen)
      ? { action: "move", folderId: chosen }
      : null;
  }

  /** Merkt sich den Ordner für Erledigtes und räumt das Wartende dorthin. */
  async chooseDoneFolder(folderId: string): Promise<void> {
    const pending = this.pendingDone();
    this.pendingState.set(null);
    if (!pending) {
      return;
    }
    const { accountId, entries, later, text } = pending;
    const saved = await this.errors.attempt(
      () => this.api.setDoneFolder(accountId, folderId),
      accountId,
    );
    if (saved) {
      this.patchState(accountId, { doneFolderId: folderId });
      await this.run(
        [{ entries, action: { action: "move", folderId } }],
        text ?? describe(entries, texts.mail.outcomes.done),
      );
      if (later.length > 0) {
        await this.done(later.flat(), text);
      }
    }
  }

  cancelDone(): void {
    this.pendingState.set(null);
  }

  /** Legt eine Mail auf eine Zeit oder verlegt sie dorthin; sie verschwindet aus der Liste. */
  async plan(plan: string, start: Date): Promise<void> {
    const entry = this.byPlan(plan);
    if (!entry || !this.actions.canChange(entry.latest)) {
      return;
    }
    const { latest } = entry;
    const { accountId, id: messageId } = latest;
    const before = this.plans.active().get(plan);
    this.undoState.set(null);
    this.takeAway([entry]);
    this.plans.put({ ...latest, messageId, start: planTime(start) });
    const save = () => this.planApi.plan(accountId, messageId, planTime(start));
    if (await this.actions.change(save, accountId)) {
      this.undoState.set({
        text: texts.lane.plan.put(entrySubject(entry), planLabel(start, new Date())),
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
  async unplan(plan: string): Promise<void> {
    const entry = this.byPlan(plan);
    const before = this.plans.active().get(plan);
    if (!entry || !before) {
      return;
    }
    const { accountId, id: messageId } = entry.latest;
    this.undoState.set(null);
    this.plans.remove([entry.latest]);
    const save = () => this.planApi.unplan(accountId, messageId);
    if (await this.actions.change(save, accountId)) {
      this.undoState.set({
        text: texts.lane.plan.putBack(entrySubject(entry)),
        key: entry.key,
        run: () => this.planApi.plan(accountId, messageId, before.start),
      });
    }
  }

  /** Führt eine andere Aktion aus der Leiste aus. */
  apply(entries: MailListEntry[], action: MailAction): Promise<void> {
    const mails = this.actions.concerned(entries, action);
    return this.run([{ entries: mails, action }], this.undoing.describe(mails, action));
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
    for (const own of groupBy(entries, (e) => e.latest.accountId)) {
      const { accountId } = own[0].latest;
      const addresses = new Set(
        own.map((e) => e.latest.fromAddress?.toLowerCase()).filter((a): a is string => !!a),
      );
      const known = this.states.hasValue() && this.states.value().get(accountId);
      if (known) {
        this.patchState(accountId, {
          senders: [
            ...known.senders.filter((x) => !addresses.has(x.address)),
            ...[...addresses].map((address) => ({ address, isPerson })),
          ],
        });
        this.movesState.update((n) => n + 1);
      }
      const saved = await this.errors.attempt(async () => {
        for (const address of addresses) {
          await this.api.setSenderGroup(accountId, address, isPerson);
        }
      }, accountId);
      if (!saved) {
        this.states.reload();
      }
    }
  }

  private patchState(accountId: string, change: Partial<ArrivedState>): void {
    if (this.states.hasValue()) {
      this.states.value.update((states) => {
        const known = states?.get(accountId);
        return known ? new Map(states).set(accountId, { ...known, ...change }) : states;
      });
    }
  }

  dismissError(): void {
    this.errors.setShown();
  }

  /** Führt `steps` aus, jeden für ein Konto; „Rückgängig“ nimmt alle zusammen zurück. */
  private async run(steps: readonly Step[], text: string): Promise<void> {
    const entries = steps.flatMap((s) => s.entries);
    if (!this.inbox() || entries.length === 0) {
      return;
    }
    this.undoState.set(null);
    const prepared = Promise.all(steps.map((s) => this.undoing.prepare(s.entries, s.action)));
    const removed = steps.filter((s) => removes(s.action)).flatMap((s) => s.entries);
    if (removed.length > 0) {
      this.takeAway(removed);
      this.plans.remove(removed.map((e) => e.latest));
    }
    const reversals = await prepared;
    const undo: (() => Promise<void>)[] = [];
    let failed = false;
    for (const [index, { entries, action }] of steps.entries()) {
      if (await this.actions.applyTo(entries, action)) {
        undo.push(...(reversals[index] ? [reversals[index].run] : []));
      } else {
        failed = true;
      }
    }
    if (failed) {
      this.leaving.set(new Set());
    }
    if (undo.length > 0) {
      this.undoState.set({
        text,
        key: entries[0].key,
        run: async () => {
          for (const run of undo) {
            await run();
          }
        },
      });
    }
  }

  /** Zeilen sofort ausblenden, eine davon offene Mail schließen und die nächste Zeile vormerken. */
  private takeAway(entries: MailListEntry[]): void {
    const keys = new Set(entries.map((e) => e.key));
    this.selection.passOn(keys);
    if (keys.has(this.mail.selectedKey() ?? "")) {
      this.close();
    }
    this.leaving.update((ids) => new Set([...ids, ...keys]));
    this.movesState.update((n) => n + 1);
  }
}

import { Service, computed, inject, linkedSignal, resource, signal } from "@angular/core";

import { CommandError, toCommandError } from "../../shared/command-error";
import { SessionStore } from "../account/session-store";
import { ComposeStore } from "../mail/compose-store";
import { MailAction, MailApi, MessageSummary } from "../mail/mail-api";
import { MailActionsStore, removes } from "../mail/mail-actions-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { conversationSubject } from "../mail/subject";
import { ArrivedApi } from "./arrived-api";
import { planLabel } from "./plan-format";
import { PlanApi, planTime } from "./plan-api";
import { PlanStore } from "./plan-store";
import { looksLikePerson } from "./sender-kind";

/** So viele Zeilen zeigt eine Gruppe zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const GROUP_STEP = 50;

const WEEK_MS = 7 * 86_400_000;

export type GroupId = "people" | "automatic";

/** Letzte Aktion und wie sie sich zurücknehmen lässt. */
interface UndoStep {
  text: string;
  /** Zeile, die danach den Fokus bekommt. */
  key: string;
  run: () => Promise<unknown>;
}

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
  private readonly mailApi = inject(MailApi);
  private readonly planApi = inject(PlanApi);
  private readonly plans = inject(PlanStore);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly compose = inject(ComposeStore);
  private readonly session = inject(SessionStore);

  private readonly accountId = computed(() => this.session.account()?.id);

  private readonly state = resource({
    params: () => this.accountId(),
    loader: () => this.api.state(),
  });
  /** Gilt, falls sich der gespeicherte Beginn nicht lesen lässt. */
  private readonly fallbackSince = Date.now() - WEEK_MS;

  private readonly since = computed(() => {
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

  private readonly checkedKeys = linkedSignal<MailListEntry[], ReadonlySet<string>>({
    source: this.order,
    computation: (order, previous) => {
      const before = previous?.value ?? new Set<string>();
      return new Set(order.filter((e) => before.has(e.key)).map((e) => e.key));
    },
  });
  readonly checked = this.checkedKeys.asReadonly();
  readonly selected = computed(() => this.order().filter((e) => this.checkedKeys().has(e.key)));
  /** Ausgangszeile für Umschalt+Klick und Umschalt+Pfeil. */
  private anchor: string | null = null;

  private readonly activeState = signal<string | null>(null);
  /** Zeile, in der man zuletzt war; dorthin kehrt der Fokus zurück. */
  readonly activeKey = this.activeState.asReadonly();

  private readonly movesState = signal(0);
  /** Zählt, wie oft Zeilen verschwanden oder die Gruppe wechselten; der Fokus kann dann weg sein. */
  readonly moves = this.movesState.asReadonly();

  private readonly undoState = linkedSignal<unknown, UndoStep | null>({
    source: this.accountId,
    computation: () => null,
  });
  /** Letzte Aktion, solange sie sich zurücknehmen lässt. */
  readonly undoStep = this.undoState.asReadonly();

  private readonly pendingState = linkedSignal<unknown, PendingDone | null>({
    source: this.accountId,
    computation: () => null,
  });
  /** „Erledigt“ wartet darauf, dass jemand einen Zielordner wählt. */
  readonly pendingDone = this.pendingState.asReadonly();

  isPerson(entry: MailListEntry): boolean {
    const address = entry.latest.fromAddress;
    return this.senders().get(address?.toLowerCase() ?? "") ?? looksLikePerson(address);
  }

  showMore(group: GroupId): void {
    this.limits.update((limits) => ({ ...limits, [group]: limits[group] + GROUP_STEP }));
  }

  // ---------- Öffnen und Auswählen ----------

  setActive(key: string): void {
    this.activeState.set(key);
  }

  open(key: string): void {
    this.activeState.set(key);
    this.checkedKeys.set(new Set());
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
    const order = this.order();
    const index = order.findIndex((e) => e.key === this.mail.selectedKey());
    const next = index === -1 ? order.at(offset > 0 ? 0 : -1) : order[index + offset];
    if (!next) {
      return false;
    }
    this.open(next.key);
    return true;
  }

  toggle(key: string): void {
    this.anchor = key;
    this.checkedKeys.update((keys) => {
      const next = new Set(keys);
      if (!next.delete(key)) {
        next.add(key);
      }
      return next;
    });
  }

  /** Wählt von der Ausgangszeile bis `key`. */
  extendTo(key: string): void {
    const keys = this.order().map((e) => e.key);
    this.anchor = this.anchor && keys.includes(this.anchor) ? this.anchor : (this.activeKey() ?? key);
    const to = keys.indexOf(key);
    const start = keys.indexOf(this.anchor);
    const from = start === -1 ? to : start;
    this.checkedKeys.set(new Set(keys.slice(Math.min(from, to), Math.max(from, to) + 1)));
  }

  selectAll(): void {
    this.checkedKeys.set(new Set(this.order().map((e) => e.key)));
  }

  clearSelection(): void {
    this.anchor = null;
    this.checkedKeys.set(new Set());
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
    } else if (chosen && folders.some((f) => f.id === chosen)) {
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
    const saved = await this.save(() => this.api.setDoneFolder(folderId));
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
    const { latest } = entry;
    const before = this.plans.active().get(messageId);
    this.undoState.set(null);
    this.takeAway([entry]);
    this.plans.put({ ...latest, messageId, start: planTime(start) });
    if (await this.actions.change(() => this.planApi.plan(messageId, planTime(start)))) {
      this.undoState.set({
        text: `„${entrySubject(entry)}“ liegt ${planLabel(start, new Date())}`,
        key: entry.key,
        run: () =>
          before ? this.planApi.plan(messageId, before.start) : this.planApi.unplan(messageId),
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
    this.undoState.set(null);
    this.plans.remove([messageId]);
    if (await this.actions.change(() => this.planApi.unplan(messageId))) {
      this.undoState.set({
        text: `„${entrySubject(entry)}“ liegt wieder bei „Angekommen“`,
        key: entry.key,
        run: () => this.planApi.plan(messageId, before.start),
      });
    }
  }

  /** Führt eine andere Aktion aus der Leiste aus. */
  apply(entries: MailListEntry[], action: MailAction): Promise<void> {
    return this.act(entries, action, describe(entries, this.verb(action)));
  }

  async undo(): Promise<void> {
    const step = this.undoStep();
    if (!step) {
      return;
    }
    this.undoState.set(null);
    this.activeState.set(step.key);
    await this.actions.change(async () => {
      await step.run();
    });
  }

  dismissUndo(): void {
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
      for (const address of addresses) {
        await this.api.setSenderGroup(address, isPerson);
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
    // Mit dem Wegräumen verliert eine Mail im Rust-Kern ihren Platz; „Rückgängig“ gibt ihn zurück.
    const active = this.plans.active();
    const planned = removes(action)
      ? entries.flatMap((e) => active.get(e.latest.id) ?? [])
      : [];
    if (removes(action)) {
      this.takeAway(entries);
      this.plans.remove(planned.map((p) => p.messageId));
    }
    const reverse = await this.reverse(entries, action, folder.id);
    if (await this.actions.applyTo(entries, action)) {
      if (reverse) {
        this.undoState.set({
          text,
          key: entries[0].key,
          run: async () => {
            await this.mailApi.applyMailAction(folder.id, reverse.ids, false, reverse.action);
            for (const plan of planned) {
              await this.planApi.plan(plan.messageId, plan.start);
            }
          },
        });
      }
    } else {
      this.leaving.set(new Set());
    }
  }

  /** Zeilen sofort ausblenden, eine davon offene Mail schließen und die nächste Zeile vormerken. */
  private takeAway(entries: MailListEntry[]): void {
    const keys = new Set(entries.map((e) => e.key));
    const order = this.order();
    const first = order.findIndex((e) => keys.has(e.key));
    // Eingeplante stehen nicht in der Liste; dann gibt es keine nächste Zeile.
    const next =
      first === -1
        ? undefined
        : (order.slice(first).find((e) => !keys.has(e.key)) ??
          order.slice(0, first).reverse().find((e) => !keys.has(e.key)));
    this.activeState.set(next?.key ?? null);
    if (keys.has(this.mail.selectedKey() ?? "")) {
      this.close();
    }
    this.leaving.update((ids) => new Set([...ids, ...entries.map((e) => e.latest.id)]));
    this.movesState.update((n) => n + 1);
  }

  /**
   * Die Gegenaktion, vor der Aktion ermittelt: Sie nennt jede Mail einzeln,
   * die sich ändern wird, damit „Rückgängig“ keine andere anfasst. Welche das
   * sind, legt `mail_ops::affected_messages` im Rust-Kern fest.
   */
  private async reverse(
    entries: MailListEntry[],
    action: MailAction,
    folderId: string,
  ): Promise<{ action: MailAction; ids: string[] } | null> {
    const latest = entries.map((e) => e.latest);
    const ids = (messages: MessageSummary[]) => messages.map((m) => m.id);
    let step: { action: MailAction; ids: string[] };
    switch (action.action) {
      case "markUnread":
        step = { action: { action: "markRead" }, ids: ids(latest.filter((m) => m.isRead)) };
        break;
      case "flag":
        step = { action: { action: "unflag" }, ids: ids(latest.filter((m) => !m.isFlagged)) };
        break;
      default: {
        let messages: MessageSummary[];
        try {
          messages = await this.withConversations(entries, folderId);
        } catch {
          return null;
        }
        if (action.action === "markRead") {
          step = { action: { action: "markUnread" }, ids: ids(messages.filter((m) => !m.isRead)) };
        } else if (action.action === "unflag") {
          step = { action: { action: "flag" }, ids: ids(messages.filter((m) => m.isFlagged)) };
        } else {
          step = {
            action: { action: "move", folderId },
            ids: ids(messages.filter((m) => m.folderId === folderId)),
          };
        }
      }
    }
    return step.ids.length > 0 ? step : null;
  }

  private async withConversations(
    entries: MailListEntry[],
    folderId: string,
  ): Promise<MessageSummary[]> {
    const threads = await Promise.all(
      entries.map((e) =>
        e.messageCount > 1 ? this.mailApi.conversationMessages(folderId, e.latest.id) : [e.latest],
      ),
    );
    return threads.flat();
  }

  private verb(action: MailAction): string {
    switch (action.action) {
      case "archive":
        return "archiviert";
      case "delete":
        return "gelöscht";
      case "markRead":
        return "als gelesen markiert";
      case "markUnread":
        return "als ungelesen markiert";
      case "flag":
        return "gekennzeichnet";
      case "unflag":
        return "nicht mehr gekennzeichnet";
      case "move": {
        const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
        const name = folders.find((f) => f.id === action.folderId)?.name;
        return name ? `nach „${name}“ verschoben` : "verschoben";
      }
    }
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

/** Etwa „Rechnung Dezember“ erledigt oder „3 Mails gelöscht“. */
function describe(entries: MailListEntry[], verb: string): string {
  if (entries.length !== 1) {
    return `${entries.length} Mails ${verb}`;
  }
  return `„${entrySubject(entries[0])}“ ${verb}`;
}

/** Betreff einer Zeile; bei Konversationen ohne „AW:“ usw. */
export function entrySubject(entry: MailListEntry): string {
  const { subject } = entry.latest;
  return (entry.messageCount > 1 ? conversationSubject(subject) : subject) || "(kein Betreff)";
}

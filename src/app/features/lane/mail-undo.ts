import { Service, inject } from "@angular/core";

import type { Texts } from "../../texts/de";
import { texts } from "../../texts/texts";
import { groupBy } from "../account/owned";
import { LabelAction, MailAction, MailApi, MessageSummary } from "../mail/mail-api";
import { MailActionsStore, Place, byPlace, removes } from "../mail/mail-actions-store";
import { MailLabelStore } from "../mail/mail-label-store";
import { MailListEntry, MailStore } from "../mail/mail-store";
import { conversationSubject } from "../mail/subject";
import { PlanApi } from "./plan-api";
import { PlanStore } from "./plan-store";

/** Letzte Aktion und wie sie sich zurücknehmen lässt. */
export interface UndoStep {
  text: string;
  /** Zeile, die danach den Fokus bekommt. */
  key: string;
  run: () => Promise<unknown>;
}

/** Wie sich eine Aktion zurücknehmen lässt und für welche Zeilen. */
export interface Reversal {
  entries: MailListEntry[];
  run: () => Promise<void>;
}

/** Eine Gegenaktion und die Mails, denen sie gilt. */
interface Reverse {
  action: MailAction;
  ids: string[];
}

/** Gegenaktionen zu Mail-Aktionen, damit sich jede zurücknehmen lässt. */
@Service()
export class MailUndo {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly actions = inject(MailActionsStore);
  private readonly labels = inject(MailLabelStore);
  private readonly planApi = inject(PlanApi);
  private readonly plans = inject(PlanStore);

  /**
   * Ermittelt vor `action`, wie sie sich zurücknehmen lässt; `null`, wenn sie
   * nichts ändert oder endgültig ist. `entries` nennt danach nur die Zeilen,
   * für die „Rückgängig“ gilt. Mit dem Wegräumen verliert eine Mail im
   * Rust-Kern ihren Platz im Tag; „Rückgängig“ gibt ihn zurück.
   */
  async prepare(entries: readonly MailListEntry[], action: MailAction): Promise<Reversal | null> {
    const steps = await Promise.all(
      byPlace(entries).map(async (place) => ({
        entries: place.entries,
        run: await this.prepareIn(place, action),
      })),
    );
    const possible = steps.filter((s) => s.run !== null);
    if (possible.length === 0) {
      return null;
    }
    return {
      entries: possible.flatMap((s) => s.entries),
      run: async () => {
        for (const step of possible) {
          await step.run?.();
        }
      },
    };
  }

  private async prepareIn(
    place: Place,
    action: MailAction,
  ): Promise<(() => Promise<void>) | null> {
    const { accountId, folderId } = place;
    const active = this.plans.active();
    if (action.action === "delete" && this.folder(accountId, folderId)?.role === "deleteditems") {
      return null;
    }
    const { steps, messages } = await this.reverse(place, action);
    if (steps.length === 0) {
      return null;
    }
    const planned = removes(action)
      ? messages.flatMap((m) => active.get(this.plans.keyOf(m)) ?? [])
      : [];
    return async () => {
      for (const step of steps) {
        await this.api.applyMailAction(accountId, folderId, step.ids, false, step.action);
      }
      for (const plan of planned) {
        await this.planApi.plan(accountId, plan.messageId, plan.start);
      }
    };
  }

  /** Etwa „Rechnung Dezember“ gelöscht oder „3 Mails archiviert“. */
  describe(entries: readonly MailListEntry[], action: MailAction): string {
    return describe(entries, this.outcome(action, entries[0]?.latest.accountId));
  }

  /**
   * Die Gegenaktion nennt jede Mail einzeln, die sich ändern wird, damit
   * „Rückgängig“ keine andere anfasst. Welche das sind, legt
   * `mail_ops::affected_messages` im Rust-Kern fest. `messages` sind die, die sie betrifft.
   */
  private async reverse(
    place: Place,
    action: MailAction,
  ): Promise<{ steps: Reverse[]; messages: readonly MessageSummary[] }> {
    const { entries } = place;
    const latest = entries.map((e) => e.latest);
    const ids = (messages: MessageSummary[]) => messages.map((m) => m.id);
    let step: Reverse;
    let messages: readonly MessageSummary[] = latest;
    switch (action.action) {
      case "markUnread":
        step = { action: { action: "markRead" }, ids: ids(latest.filter((m) => m.isRead)) };
        break;
      case "flag":
        step = { action: { action: "unflag" }, ids: ids(latest.filter((m) => !m.isFlagged)) };
        break;
      default: {
        try {
          messages = await this.actions.messagesOf(entries);
        } catch {
          return { steps: [], messages };
        }
        if (action.action === "label") {
          const steps = this.reverseLabels(place, messages, action);
          return { steps, messages: this.actions.listedIn(place, messages) };
        }
        if (action.action === "markRead") {
          step = { action: { action: "markUnread" }, ids: ids(messages.filter((m) => !m.isRead)) };
        } else if (action.action === "unflag") {
          step = { action: { action: "flag" }, ids: ids(messages.filter((m) => m.isFlagged)) };
        } else {
          messages = this.actions.listedIn(place, messages);
          return { steps: this.moveBack(messages, action), messages };
        }
      }
    }
    return { steps: step.ids.length > 0 ? [step] : [], messages };
  }

  /**
   * Jede Mail kommt dorthin zurück, wo sie lag; in der Ansicht eines Labels sind das oft mehrere
   * Ordner. Was dabei liegen blieb, etwa Gesendetes beim Archivieren, steht nur dabei, wenn sonst
   * nichts zu tun ist: Auch dann kann eine Einplanung zurückzugeben sein.
   */
  private moveBack(messages: readonly MessageSummary[], action: MailAction): Reverse[] {
    const groups = groupBy(messages, (m) => m.folderId);
    const moved = groups.filter(([m]) =>
      action.action === "archive"
        ? !this.mail.isArchived(m)
        : action.action !== "move" || m.folderId !== action.folderId,
    );
    return (moved.length > 0 ? moved : groups).map((group) => ({
      action: { action: "move", folderId: group[0].folderId },
      ids: group.map((m) => m.id),
    }));
  }

  /**
   * Jede Mail bekommt ihre Labels und ihren Platz zurück. Was sie schon trug oder nicht trug,
   * ändert sich nicht und steht deshalb auch nicht in der Gegenaktion.
   */
  private reverseLabels(
    place: Place,
    messages: readonly MessageSummary[],
    { add, remove, folderId: target }: LabelAction,
  ): Reverse[] {
    const steps = new Map<string, Reverse>();
    const listed = new Set(this.actions.listedIn(place, messages));
    for (const message of messages.filter(this.actions.takesLabels)) {
      const { id, labels } = message;
      const moves = target !== null && listed.has(message) && !this.staysAt(message, target);
      const action: LabelAction = {
        action: "label",
        add: remove.filter((label) => labels.includes(label)),
        remove: add.filter((label) => !labels.includes(label)),
        folderId: moves ? message.folderId : null,
      };
      if (!moves && action.add.length + action.remove.length === 0) {
        continue;
      }
      const key = JSON.stringify(action);
      steps.set(key, { action, ids: [...(steps.get(key)?.ids ?? []), id] });
    }
    return [...steps.values()];
  }

  /** Die Mail liegt schon in `target`; bei Gmail ist auch „Gesendet“ archiviert. */
  private staysAt(message: MessageSummary, target: string): boolean {
    const archives = this.folder(message.accountId, target)?.role === "archive";
    return message.folderId === target || (archives && this.mail.isArchived(message));
  }

  private outcome(action: MailAction, accountId: string | undefined): Outcome {
    const { outcomes } = texts.mail;
    switch (action.action) {
      case "archive":
        return outcomes.archived;
      case "delete":
        return outcomes.deleted;
      case "markRead":
        return outcomes.markedRead;
      case "markUnread":
        return outcomes.markedUnread;
      case "flag":
        return outcomes.flagged;
      case "unflag":
        return outcomes.unflagged;
      case "move": {
        const name = this.folder(accountId, action.folderId)?.name;
        return name ? outcomes.movedTo(name) : outcomes.moved;
      }
      case "label": {
        const [added, removed] = [action.add, action.remove].map((ids) =>
          this.labels.find(accountId ?? "", ids).map((label) => label.name),
        );
        if (added.length === 1 && action.folderId !== null) {
          return outcomes.movedTo(added[0]);
        }
        if (added.length + removed.length !== 1) {
          return outcomes.relabeled;
        }
        return added.length === 1 ? outcomes.labeled(added[0]) : outcomes.unlabeled(removed[0]);
      }
    }
  }

  private folder(accountId: string | undefined, id: string) {
    return this.mail.foldersOf(accountId).find((f) => f.id === id);
  }
}

/** Was mit einer oder mehreren Mails geschah; siehe `texts.mail.outcomes`. */
type Outcome = Texts["mail"]["outcomes"]["done"];

/** Etwa „Rechnung Dezember“ erledigt oder „3 Mails gelöscht“. */
export function describe(entries: readonly MailListEntry[], outcome: Outcome): string {
  return entries.length === 1
    ? outcome.one(entrySubject(entries[0]))
    : outcome.many(entries.length);
}

/** Betreff einer Zeile; bei Konversationen ohne „AW:“ usw. */
export function entrySubject(entry: MailListEntry): string {
  const { subject } = entry.latest;
  return (entry.messageCount > 1 ? conversationSubject(subject) : subject) || texts.common.noSubject;
}

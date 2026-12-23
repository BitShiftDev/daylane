import { Service, inject } from "@angular/core";

import { SessionStore } from "../account/session-store";
import { MailAction, MailApi, MessageSummary } from "../mail/mail-api";
import { removes } from "../mail/mail-actions-store";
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

/** Gegenaktionen zu Mail-Aktionen, damit sich jede zurücknehmen lässt. */
@Service()
export class MailUndo {
  private readonly api = inject(MailApi);
  private readonly mail = inject(MailStore);
  private readonly planApi = inject(PlanApi);
  private readonly plans = inject(PlanStore);
  private readonly session = inject(SessionStore);

  /**
   * Ermittelt vor `action`, wie sie sich zurücknehmen lässt; `null`, wenn sie
   * nichts ändert oder endgültig ist. Alle `entries` stehen in `folderId`.
   * Mit dem Wegräumen verliert eine Mail im Rust-Kern ihren Platz im Tag;
   * „Rückgängig“ gibt ihn zurück.
   */
  async prepare(
    entries: readonly MailListEntry[],
    action: MailAction,
    folderId: string,
  ): Promise<(() => Promise<void>) | null> {
    const accountId = this.session.requireAccountId();
    const active = this.plans.active();
    const planned = removes(action) ? entries.flatMap((e) => active.get(e.latest.id) ?? []) : [];
    if (action.action === "delete" && this.folder(folderId)?.role === "deleteditems") {
      return null;
    }
    const reverse = await this.reverse(accountId, entries, action, folderId);
    if (!reverse) {
      return null;
    }
    return async () => {
      await this.api.applyMailAction(accountId, folderId, reverse.ids, false, reverse.action);
      for (const plan of planned) {
        await this.planApi.plan(accountId, plan.messageId, plan.start);
      }
    };
  }

  /** Etwa „Rechnung Dezember“ gelöscht oder „3 Mails archiviert“. */
  describe(entries: readonly MailListEntry[], action: MailAction): string {
    return describe(entries, this.verb(action));
  }

  /**
   * Die Gegenaktion nennt jede Mail einzeln, die sich ändern wird, damit
   * „Rückgängig“ keine andere anfasst. Welche das sind, legt
   * `mail_ops::affected_messages` im Rust-Kern fest.
   */
  private async reverse(
    accountId: string,
    entries: readonly MailListEntry[],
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
          messages = await this.withConversations(accountId, entries, folderId);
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
    accountId: string,
    entries: readonly MailListEntry[],
    folderId: string,
  ): Promise<MessageSummary[]> {
    const threads = await Promise.all(
      entries.map((e) =>
        e.messageCount > 1
          ? this.api.conversationMessages(accountId, folderId, e.latest.id)
          : [e.latest],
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
        const name = this.folder(action.folderId)?.name;
        return name ? `nach „${name}“ verschoben` : "verschoben";
      }
    }
  }

  private folder(id: string) {
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    return folders.find((f) => f.id === id);
  }
}

/** Etwa „Rechnung Dezember“ erledigt oder „3 Mails gelöscht“. */
export function describe(entries: readonly MailListEntry[], verb: string): string {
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

import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

import type { EventSummary } from "../calendar/calendar-api";
import type { MessageSummary } from "../mail/mail-api";

/** Mails und Termine mit jemandem; Spiegel von `PersonHistory` in `commands/people.rs`. */
export interface PersonHistory {
  /** Neueste zuerst. */
  messages: MessageSummary[];
  /** Die letzten vergangenen und die nächsten kommenden, früheste zuerst. */
  events: EventSummary[];
}

/** Tauri-Kommando der Personenseite. */
@Service()
export class PeopleApi {
  /** `addresses` sind alle Mailadressen derselben Person. */
  history(accountId: string, addresses: readonly string[]): Promise<PersonHistory> {
    return invoke("person_history", { accountId, addresses });
  }
}

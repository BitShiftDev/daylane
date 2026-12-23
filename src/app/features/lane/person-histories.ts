import { Service, inject } from "@angular/core";

import { CalendarStore } from "../calendar/calendar-store";
import { PeopleApi, PersonHistory } from "./people-api";

/** Liest Mails und Termine mit jemandem aus einem oder mehreren Konten zusammen. */
@Service()
export class PersonHistories {
  private readonly api = inject(PeopleApi);
  private readonly calendar = inject(CalendarStore);

  async read(accountIds: readonly string[], addresses: readonly string[]): Promise<PersonHistory> {
    const histories = await Promise.all(
      accountIds.map(async (accountId) => {
        const { messages, events } = await this.api.history(accountId, addresses);
        return { messages, events: events.map((e) => this.calendar.adopt(accountId, e)) };
      }),
    );
    if (histories.length === 1) {
      return histories[0];
    }
    return {
      messages: histories
        .flatMap((h) => h.messages)
        .sort((a, b) => (b.receivedAt ?? "").localeCompare(a.receivedAt ?? "")),
      events: histories.flatMap((h) => h.events).sort((a, b) => a.start.localeCompare(b.start)),
    };
  }
}

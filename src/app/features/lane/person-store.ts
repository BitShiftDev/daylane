import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { Clock } from "../../shared/clock";
import { SessionStore } from "../account/session-store";
import { CalendarStore } from "../calendar/calendar-store";
import { UNNAMED_CONTACT } from "../contacts/contact-format";
import { ContactsStore } from "../contacts/contacts-store";
import { MailStore, resourceError } from "../mail/mail-store";
import type { Area } from "../workspace/workspace-store";
import { ArrivedStore } from "./arrived-store";
import { PeopleApi, PersonHistory } from "./people-api";
import { personSections } from "./person-sections";
import { PlanStore } from "./plan-store";

/** So viele Einträge zeigt „Bisher“ zuerst und mit jedem „Weitere anzeigen“ mehr. */
export const PAST_STEP = 15;

interface Person {
  name: string | null;
  address: string;
}

/**
 * Wessen Seite offen ist und was es mit dieser Person gibt. Den Kontakt dazu
 * hält `ContactsStore`; wer keiner ist, hat nur Name und Adresse aus einer Mail.
 */
@Service()
export class PersonStore {
  private readonly api = inject(PeopleApi);
  private readonly contacts = inject(ContactsStore);
  private readonly calendar = inject(CalendarStore);
  private readonly mail = inject(MailStore);
  private readonly arrived = inject(ArrivedStore);
  private readonly plans = inject(PlanStore);
  private readonly session = inject(SessionStore);
  private readonly clock = inject(Clock);

  private readonly accountId = computed(() => this.session.account()?.id);

  /** Aus einer Mail oder der Suche geöffnet, also über die Adresse. */
  private readonly person = linkedSignal<unknown, Person | null>({
    source: this.accountId,
    computation: () => null,
  });
  /** Bereich, aus dem die Seite geöffnet wurde; dorthin führt „Zurück“. */
  private origin: Area | null = null;

  readonly contact = computed(() =>
    this.contacts.selectedId() !== null && this.contacts.detail.hasValue()
      ? this.contacts.detail.value()
      : null,
  );
  readonly shown = computed(() => this.person() !== null || this.contacts.selectedId() !== null);
  readonly name = computed(() => {
    const person = this.person();
    return (
      this.contact()?.name ??
      person?.name ??
      person?.address ??
      (this.contact() ? UNNAMED_CONTACT : "")
    );
  });
  /** Alle bekannten Adressen, die Hauptadresse zuerst. */
  readonly addresses = computed(
    () => {
      const known = (this.contact()?.emailAddresses ?? []).map((e) => e.address ?? "");
      const all = [...known, this.person()?.address ?? ""].filter(Boolean);
      return all.filter((a, i) => all.findIndex((b) => b.toLowerCase() === a.toLowerCase()) === i);
    },
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );

  private readonly history = resource({
    params: () => {
      const addresses = this.addresses();
      const account = this.accountId();
      return account && addresses.length > 0
        ? { account, addresses, revision: this.mail.revision(), events: this.calendar.lastSync() }
        : undefined;
    },
    loader: ({ params }) => this.api.history(params.account, params.addresses),
  });

  /** Bleibt beim Neulesen derselben Person stehen. */
  private readonly loaded = linkedSignal<
    { of: string; history: PersonHistory | null },
    { of: string; history: PersonHistory | null }
  >({
    source: () => ({
      of: this.addresses().join("\n"),
      history: this.history.hasValue() ? this.history.value() : null,
    }),
    computation: (current, previous) =>
      current.history === null && previous?.value.of === current.of ? previous.value : current,
  });

  readonly historyError = computed(() => resourceError(this.history.error()));

  /** „Offen“, „Kommt“ und „Bisher“; `null`, bis alles gelesen ist. */
  readonly sections = computed(() => {
    const { history } = this.loaded();
    if (!history || !this.plans.ready()) {
      return null;
    }
    const hidden = this.calendar.hidden();
    const folders = this.mail.folders.hasValue() ? this.mail.folders.value() : [];
    return personSections(history, {
      now: this.clock.now(),
      inboxId: folders.find((f) => f.role === "inbox")?.id ?? null,
      since: this.arrived.since(),
      plans: this.plans.active(),
      colors: new Map([...this.calendar.colors()].filter(([id]) => !hidden.has(id))),
    });
  });

  private readonly limit = linkedSignal({
    source: () => this.addresses().join("\n"),
    computation: () => PAST_STEP,
  });
  readonly past = computed(() => (this.sections()?.past ?? []).slice(0, this.limit()));

  showMore(): void {
    this.limit.update((n) => n + PAST_STEP);
  }

  /** Öffnet die Seite zu einer Adresse; gibt es dazu einen Kontakt, stehen dessen Daten dabei. */
  open(address: string, name: string | null, origin: Area | null): void {
    this.contacts.leaveEditor(() => void this.show({ address, name }, origin));
  }

  private async show(person: Person, origin: Area | null): Promise<void> {
    const { address } = person;
    this.contacts.select(null);
    this.person.set(person);
    this.origin = origin;
    // Ohne Kontakt zeigt die Seite Name und Adresse aus der Mail.
    const id = await this.contacts.findByAddress(address);
    if (id && this.person() === person && !this.contacts.editor()) {
      this.contacts.select(id);
    }
  }

  openContact(id: string, origin: Area | null = null): void {
    this.contacts.leaveEditor(() => {
      this.person.set(null);
      this.origin = origin;
      this.contacts.select(id);
    });
  }

  /** Schließt die Seite und nennt `then` den Bereich, aus dem sie geöffnet wurde. */
  close(then: (origin: Area | null) => void = () => undefined): void {
    this.contacts.leaveEditor(() => {
      const { origin } = this;
      this.origin = null;
      this.person.set(null);
      this.contacts.select(null);
      then(origin);
    });
  }

  /** Öffnet das Formular, um aus der Person einen Kontakt zu machen. */
  startCreate(): void {
    this.contacts.startCreate(this.person() ?? undefined);
  }
}

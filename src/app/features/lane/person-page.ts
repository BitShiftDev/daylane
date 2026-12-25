import { NgTemplateOutlet } from "@angular/common";
import { Component, ElementRef, computed, inject, viewChild } from "@angular/core";

import { Clock } from "../../shared/clock";
import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { ShortcutId, ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { AccountTag } from "../account/account-tag";
import { SessionStore } from "../account/session-store";
import { AreaNotices } from "../areas/area-notices";
import { describeWhen, eventTitle } from "../calendar/calendar-format";
import { CalendarStore } from "../calendar/calendar-store";
import { ContactDetailPanel } from "../contacts/contact-detail";
import { avatarHue, initials, ownedFolderName, roleLine } from "../contacts/contact-format";
import { ContactsStore } from "../contacts/contacts-store";
import { trashName } from "../mail/folder-names";
import { MailStore } from "../mail/mail-store";
import { receivedFull, receivedLabel } from "../mail/received-label";
import { conversationSubject } from "../mail/subject";
import { LaneNavigator } from "./lane-navigator";
import type { PersonEvent, PersonMail } from "./person-sections";
import { PersonStore } from "./person-store";
import { dayName, planLabel } from "./plan-format";

const BACK: ShortcutId = "personClose";

/**
 * Seite einer Person: was offen ist, was kommt und was war, daneben ihre
 * Kontaktdaten. Wer noch kein Kontakt ist, lässt sich hier anlegen.
 */
@Component({
  selector: "app-person-page",
  imports: [AccountTag, AreaNotices, ContactDetailPanel, Icon, NgTemplateOutlet],
  templateUrl: "./person-page.html",
  styleUrls: ["./lane-page.css", "./person-page.css"],
})
export class PersonPage {
  protected readonly t = texts.lane.person;
  protected readonly history = texts.contacts.history;
  protected readonly write = texts.contacts.write;
  protected readonly common = texts.common;

  protected readonly store = inject(PersonStore);
  protected readonly contacts = inject(ContactsStore);
  protected readonly navigator = inject(LaneNavigator);
  protected readonly mail = inject(MailStore);
  private readonly session = inject(SessionStore);
  private readonly calendar = inject(CalendarStore);
  private readonly clock = inject(Clock);

  private readonly title = viewChild.required<ElementRef<HTMLElement>>("title");

  protected readonly back = { title: withShortcut(this.common.back, BACK), keys: ariaShortcuts(BACK) };
  protected readonly describeError = describeError;
  protected readonly initials = initials;

  protected readonly hue = computed(() =>
    avatarHue(this.store.addresses()[0]?.toLowerCase() ?? this.store.contact()?.id ?? ""),
  );
  protected readonly role = computed(() => {
    const contact = this.store.contact();
    return contact ? roleLine(contact) : "";
  });
  protected readonly open = computed(() => this.store.sections()?.open.map((m) => this.mailRow(m)));
  protected readonly upcoming = computed(() =>
    this.store.sections()?.upcoming.map((e) => this.eventRow(e)),
  );
  protected readonly past = computed(() =>
    this.store.past().map((item) => (item.kind === "mail" ? this.mailRow(item) : this.eventRow(item))),
  );
  /** Ordner des Kontakts, nur wenn es mehr als einen gibt. */
  protected readonly folderName = computed(() => {
    const folders = this.contacts.folders.hasValue() ? this.contacts.folders.value() : [];
    const folder = folders.find((f) => f.id === this.store.contact()?.folderId);
    if (!folder || folders.length < 2) {
      return null;
    }
    return ownedFolderName(folder, this.session.shownName(folder.accountId));
  });
  /** Wohin ein gelöschter Kontakt kommt, für die Rückfrage. */
  protected readonly trash = computed(() => {
    const id = this.store.contact()?.id;
    return trashName(id ? this.mail.foldersOf(this.session.resolve(id).accountId) : []);
  });

  constructor() {
    registerShortcuts({ personClose: () => this.navigator.closePerson() });
  }

  focus(): void {
    this.title().nativeElement.focus({ preventScroll: true });
  }

  private mailRow(item: PersonMail) {
    const { message } = item;
    const now = this.clock.now();
    const preview = message.preview ?? "";
    return {
      accountId: message.accountId,
      key: item.key,
      icon: "mail" as const,
      color: null,
      title: conversationSubject(message.subject) || texts.common.noSubject,
      detail: this.session.isOwn(message) ? this.history.own(preview) : preview,
      note: item.plan
        ? this.t.planned(planLabel(new Date(item.plan.start), now))
        : this.t.unplanned,
      when: receivedLabel(item.at, now),
      whenFull: receivedFull(item.at),
      count: item.count > 1 ? item.count : null,
      run: () => this.navigator.openMail(message, this.store.addresses()[0] ?? ""),
    };
  }

  private eventRow({ key, event, color }: PersonEvent) {
    const when = describeWhen(event);
    // Ganztägige beginnen um Mitternacht in UTC; es zählt nur ihr Datum.
    const day = new Date(event.isAllDay ? `${event.start.slice(0, 10)}T00:00:00` : event.start);
    return {
      key,
      accountId: this.calendar.accountOf(event),
      icon: "calendar" as const,
      color,
      title: eventTitle(event),
      detail: [when.time, event.location].filter(Boolean).join(", "),
      note: "",
      when: dayName(day, this.clock.now()),
      whenFull: when.date,
      count: null,
      run: () => this.navigator.openEvent(event),
    };
  }
}

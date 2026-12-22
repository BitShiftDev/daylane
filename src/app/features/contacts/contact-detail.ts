import { Component, computed, input, linkedSignal, output } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { Recipient } from "../mail/mail-api";
import {
  UNNAMED_CONTACT,
  addressLines,
  avatarHue,
  birthdayLabel,
  initials,
  phoneEntries,
  roleLine,
  webLink,
} from "./contact-format";
import { ContactDetail } from "./contacts-api";

/** Angaben mit Beschriftung, etwa „Abteilung: Einkauf“. */
interface LabeledValue {
  label: string;
  value: string;
}

/**
 * Details eines Kontakts im rechten Bereich: Name und Position, Mailadressen
 * (ein Klick schreibt eine Mail), Telefonnummern, Arbeit, Anschriften,
 * Persönliches, Kategorien und Notizen. Leere Abschnitte fehlen. Bearbeiten
 * öffnet das Formular, Löschen fragt vorher nach. Eingefügter Inhalt steht
 * daneben, bei wenig Platz darunter.
 */
@Component({
  selector: "app-contact-detail",
  imports: [Icon, StepFocus],
  templateUrl: "./contact-detail.html",
  styleUrl: "./contact-detail.css",
  host: { "[class.embedded]": "embedded()" },
})
export class ContactDetailPanel {
  readonly contact = input.required<ContactDetail>();
  /** Name des Ordners, in dem der Kontakt liegt. */
  readonly folderName = input<string | null>(null);
  /** Ohne Kopf mit Name und Schließen, wenn beides schon darüber steht. */
  readonly embedded = input(false);
  readonly closed = output<void>();
  /** Neue Mail an diese Adresse. */
  readonly compose = output<Recipient>();
  /** Webseite im Systembrowser öffnen. */
  readonly linkOpened = output<string>();
  /** Formular für diesen Kontakt öffnen. */
  readonly edit = output<void>();
  /** Kontakt löschen, nach der Rückfrage. */
  readonly remove = output<void>();

  /** Rückfrage vor dem Löschen; ein anderer Kontakt hebt sie auf. */
  protected readonly confirming = linkedSignal({
    source: () => this.contact().id,
    computation: () => false,
  });

  protected readonly name = computed(() => this.contact().name ?? UNNAMED_CONTACT);
  protected readonly initials = computed(() => initials(this.contact().name));
  protected readonly hue = computed(() => avatarHue(this.contact().id));
  protected readonly role = computed(() => roleLine(this.contact()));

  /** Vollständiger Name mit Titel und Zusatz, wenn er mehr sagt als der Anzeigename. */
  protected readonly fullName = computed(() => {
    const c = this.contact();
    const full = [c.title, c.givenName, c.middleName, c.surname, c.generation]
      .filter(Boolean)
      .join(" ");
    return full && full !== c.name ? full : null;
  });

  protected readonly primaryRecipient = computed<Recipient | null>(() => {
    const first = this.contact().emailAddresses[0];
    return first ? { name: first.name || this.contact().name, address: first.address } : null;
  });

  protected readonly phones = computed(() => phoneEntries(this.contact()));

  protected readonly work = computed<LabeledValue[]>(() => {
    const c = this.contact();
    return labeled([
      ["Firma", c.companyName],
      ["Abteilung", c.department],
      ["Position", c.jobTitle],
      ["Beruf", c.profession],
      ["Büro", c.officeLocation],
      ["Vorgesetzte/r", c.manager],
      ["Assistenz", c.assistantName],
    ]);
  });

  protected readonly website = computed(() => {
    const text = this.contact().businessHomePage;
    return text ? { text, url: webLink(text) } : null;
  });

  protected readonly addresses = computed(() => {
    const c = this.contact();
    return [
      { label: "Geschäftlich", lines: addressLines(c.businessAddress) },
      { label: "Privat", lines: addressLines(c.homeAddress) },
      { label: "Weitere", lines: addressLines(c.otherAddress) },
    ].filter((a) => a.lines.length > 0);
  });

  protected readonly personal = computed<LabeledValue[]>(() => {
    const c = this.contact();
    return labeled([
      ["Spitzname", c.nickName],
      ["Partner/in", c.spouseName],
    ]);
  });

  protected readonly birthday = computed(() => birthdayLabel(this.contact().birthday));

  protected confirmRemove(): void {
    this.confirming.set(false);
    this.remove.emit();
  }

  protected writeTo(recipient: Recipient): void {
    this.compose.emit({ name: recipient.name || this.contact().name, address: recipient.address });
  }
}

function labeled(entries: [string, string | null][]): LabeledValue[] {
  return entries.flatMap(([label, value]) => (value?.trim() ? [{ label, value }] : []));
}

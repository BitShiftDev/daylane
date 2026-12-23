import { Component, ElementRef, computed, effect, inject, input, signal, untracked, viewChild } from "@angular/core";

import { Clock } from "../../shared/clock";
import { CommandError, describeError } from "../../shared/command-error";
import { AdminConsentHelp } from "../account/admin-consent-help";
import { SessionStore } from "../account/session-store";
import { MailEditor } from "../mail/mail-editor";
import type { AutoReplyAudience } from "./auto-reply-api";
import { describeReply, formProblem } from "./auto-reply-form";
import { AutoReplyStore } from "./auto-reply-store";

const AUDIENCES: { value: AutoReplyAudience; label: string }[] = [
  { value: "all", label: "Alle" },
  { value: "contacts", label: "Nur meine Kontakte" },
  { value: "none", label: "Niemand" },
];

/**
 * Abwesenheitsnotiz in den Einstellungen. Anders als dort üblich gilt eine
 * Änderung erst mit „Speichern“, weil Microsoft danach an andere antwortet.
 */
@Component({
  selector: "app-auto-reply-section",
  imports: [AdminConsentHelp, MailEditor],
  templateUrl: "./auto-reply-section.html",
  styleUrl: "./auto-reply-section.css",
})
export class AutoReplySection {
  protected readonly store = inject(AutoReplyStore);
  protected readonly session = inject(SessionStore);
  private readonly clock = inject(Clock);

  /** Der Abschnitt ist zu sehen; erst dann lädt er. */
  readonly open = input.required<boolean>();

  private readonly status = viewChild<ElementRef<HTMLElement>>("status");

  protected readonly audiences = AUDIENCES;
  protected readonly describeError = describeError;

  protected readonly statusText = computed(() => {
    const reply = this.store.reply();
    return reply ? describeReply(reply, this.clock.now()) : "";
  });

  /** Erst nach dem Versuch zu speichern; danach verschwindet sie, sobald alles passt. */
  private readonly checked = signal(false);
  protected readonly problem = computed(() => {
    const form = this.store.form();
    return this.checked() && form ? formProblem(form, this.clock.now()) : null;
  });

  constructor() {
    effect(() => {
      if (this.open() && this.store.accountId()) {
        untracked(() => void this.store.load());
      }
    });
  }

  protected setAudience(value: string): void {
    const audience = AUDIENCES.find((o) => o.value === value)?.value;
    if (audience) {
      this.store.edit({ audience });
    }
  }

  protected async save(): Promise<void> {
    this.checked.set(true);
    const form = this.store.form();
    if (form && !formProblem(form, new Date()) && (await this.store.save())) {
      this.finish();
    }
  }

  protected discard(): void {
    this.store.discard();
    this.finish();
  }

  /** Die Knöpfe verschwinden; der Fokus geht auf den Stand, der jetzt gilt. */
  private finish(): void {
    this.checked.set(false);
    this.status()?.nativeElement.focus();
  }

  protected describe(error: CommandError): string {
    switch (error.kind) {
      case "adminConsentRequired":
        return "Die Abwesenheitsnotiz muss deine IT erst freigeben.";
      case "denied":
        return `Microsoft hat die Zustimmung nicht erteilt: ${error.message}`;
      default:
        return describeError(error);
    }
  }
}

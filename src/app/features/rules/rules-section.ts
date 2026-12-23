import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from "@angular/core";

import { describeError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { MailStore } from "../mail/mail-store";
import { SettingsStore } from "../settings/settings-store";
import { RuleBackup } from "./rule-backup";
import { RuleDraft, newDraft, toDraft } from "./rule-draft";
import { RuleEditor } from "./rule-editor";
import { RuleHistory } from "./rule-history";
import { RuleImport, ruleCount } from "./rule-import";
import { RuleJobCard } from "./rule-job-card";
import { focusHeading } from "./rule-focus";
import { describeThen, describeWhen } from "./rule-text";
import { RuleTidy } from "./rule-tidy";
import { MailRule } from "./rules-api";
import { RulesPaused } from "./rules-paused";
import { RulesStore } from "./rules-store";

const RUNNING_HINT =
  "Regeln gelten für neue Mails im Posteingang, von oben nach unten, solange Daylane läuft. " +
  "Verschiebt eine Regel eine Mail, lassen die folgenden sie dort.";
const EMPTY_HINT =
  "Regeln sortieren neue Mails im Posteingang von selbst, solange Daylane läuft. " +
  "Was inzwischen ankam, holen sie beim nächsten Start nach.";

/** Was statt der Liste zu sehen ist. */
type Panel = "tidy" | "history" | "import";

/**
 * Die Mail-Regeln in den Einstellungen: Liste mit Reihenfolge und Pause, dazu
 * der Editor, der Verlauf, das Aufräumen vorhandener Mails, Sichern und Laden.
 */
@Component({
  selector: "app-rules-section",
  imports: [
    Icon,
    RuleBackup,
    RuleEditor,
    RuleHistory,
    RuleImport,
    RuleJobCard,
    RuleTidy,
    RulesPaused,
    StepFocus,
  ],
  templateUrl: "./rules-section.html",
  styleUrl: "./rules-section.css",
})
export class RulesSection {
  protected readonly store = inject(RulesStore);
  protected readonly settings = inject(SettingsStore);
  private readonly mail = inject(MailStore);
  private readonly document = inject(DOCUMENT);
  private readonly injector = inject(Injector);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  private readonly add = viewChild<ElementRef<HTMLElement>>("add");

  protected readonly describeError = describeError;
  protected readonly describeWhen = describeWhen;
  protected readonly describeThen = describeThen;
  protected readonly RUNNING_HINT = RUNNING_HINT;
  protected readonly EMPTY_HINT = EMPTY_HINT;

  protected readonly folders = computed(() =>
    this.mail.folders.hasValue() ? this.mail.folders.value() : [],
  );

  /** Offene Regel im Editor; die Liste ist dann ausgeblendet. */
  protected readonly editing = signal<RuleDraft | null>(null);
  protected readonly panel = signal<Panel | null>(null);
  /** Die Regeln, solange weder Editor noch eine andere Ansicht offen ist. */
  protected readonly overview = computed(() =>
    this.editing() || this.panel() ? undefined : this.store.rules(),
  );
  /** Regel, vor deren Löschen gerade nachgefragt wird. */
  protected readonly deleting = signal<string | null>(null);
  /** Neuer Platz einer Regel oder Zahl der geladenen, für Screenreader. */
  protected readonly announcement = signal("");

  constructor() {
    // Seit dem letzten Besuch kann ein Zielordner verschwunden sein.
    if (this.store.rules()) {
      void this.store.refresh();
    }
  }

  protected dismissError(): void {
    this.store.dismissError();
    focusHeading(this.host);
  }

  protected create(): void {
    this.deleting.set(null);
    this.editing.set(newDraft());
  }

  protected edit(rule: MailRule): void {
    this.deleting.set(null);
    this.editing.set(toDraft(rule));
  }

  protected close(savedId: string | null): void {
    const id = savedId ?? this.editing()?.id;
    this.editing.set(null);
    // Der Editor ist mit dem Fokus verschwunden.
    this.afterRender(() => {
      const edit = id ? this.document.getElementById(`rule-edit-${id}`) : null;
      (edit ?? this.add()?.nativeElement)?.focus();
    });
  }

  protected openPanel(panel: Panel): void {
    this.deleting.set(null);
    this.panel.set(panel);
  }

  protected closePanel(): void {
    const panel = this.panel();
    this.panel.set(null);
    this.afterRender(() => this.document.getElementById(`rules-${panel}`)?.focus());
  }

  protected imported(count: number | null): void {
    this.closePanel();
    if (count !== null) {
      this.announcement.set(`${ruleCount(count)} geladen.`);
    }
  }

  protected setSuggestRules(suggestRules: boolean): void {
    this.settings.update("mail", { suggestRules });
  }

  protected move(rule: MailRule, offset: number): void {
    const before = this.store.rules() ?? [];
    const place = this.store.move(rule.id, offset);
    if (before[place]?.id !== rule.id) {
      this.announcement.set(`„${rule.name}“ ist jetzt an Platz ${place + 1} von ${before.length}.`);
    }
  }

  protected remove(rule: MailRule): void {
    this.deleting.set(null);
    void this.store.delete(rule.id);
    this.afterRender(() => this.add()?.nativeElement.focus());
  }

  private afterRender(action: () => void): void {
    afterNextRender(action, { injector: this.injector });
  }
}

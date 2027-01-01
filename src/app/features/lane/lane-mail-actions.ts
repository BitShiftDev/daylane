import { Component, ElementRef, computed, inject, input, linkedSignal, output, viewChild } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { SelectMenus } from "../../shared/select-menu";
import { ariaShortcuts, withShortcut } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import { LabelPicker } from "../mail/label-picker";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailAction } from "../mail/mail-api";
import { MailListEntry } from "../mail/mail-store";
import { RuleStarter } from "../rules/rule-starter";

/**
 * Aktionen für die offene Mail (als Karte daneben) oder die ausgewählten
 * (als Leiste unten): „Erledigt“ zuerst, dazu Löschen, Verschieben, Labels, Gelesen,
 * Kennzeichnen, eine Regel daraus und die Gruppe des Absenders. Die Tastenkürzel hängen an
 * `Arrived`, weil sie auch für die Zeile mit dem Fokus gelten.
 */
@Component({
  selector: "app-lane-mail-actions",
  imports: [Icon, LabelPicker],
  template: `
    @if (changeable() && canFile()) {
      <button
        type="button"
        class="primary"
        [title]="title(fileLabel() ?? own.doneHint, 'mailArchive')"
        [attr.aria-keyshortcuts]="keys('mailArchive')"
        (click)="done.emit()"
      >
        <dl-icon [name]="fileLabel() ? 'archive' : 'check'" [size]="18" />
        {{ fileLabel() ?? own.done }}
      </button>
    }
    @if (deletable()) {
      <button
        type="button"
        [title]="title(t.delete, 'mailDelete')"
        [attr.aria-keyshortcuts]="keys('mailDelete')"
        (click)="acted.emit({ action: 'delete' })"
      >
        <dl-icon name="trash" [size]="18" />
        {{ forever() ? t.deleteForever : t.delete }}
      </button>
    }
    @if (changeable()) {
      <button
        type="button"
        [title]="unread() ? title(t.markRead, 'mailRead') : title(t.markUnread, 'mailUnread')"
        [attr.aria-keyshortcuts]="keys(unread() ? 'mailRead' : 'mailUnread')"
        (click)="acted.emit({ action: unread() ? 'markRead' : 'markUnread' })"
      >
        <dl-icon [name]="unread() ? 'mail-open' : 'mail'" [size]="18" />
        {{ unread() ? t.read : t.unread }}
      </button>
      <button
        type="button"
        [title]="title(t.flag, 'mailFlag')"
        [attr.aria-keyshortcuts]="keys('mailFlag')"
        [attr.aria-pressed]="flagged()"
        (click)="acted.emit({ action: flagged() ? 'unflag' : 'flag' })"
      >
        <dl-icon name="flag" [size]="18" />
        {{ t.flag }}
      </button>
    }
    @if (targets(); as targets) {
    <label [title]="title(own.moveHint, 'mailMove')">
      <dl-icon name="folder-move" [size]="18" />
      <select
        #target
        [attr.aria-label]="t.moveTo"
        [attr.aria-keyshortcuts]="keys('mailMove')"
        (change)="move(target)"
      >
        <option value="" selected>{{ t.move }}</option>
        @for (folder of targets; track folder.id) {
          <option [value]="folder.id">{{ folder.label }}</option>
        }
        @if (labelTargets().length > 0) {
          <optgroup [label]="labelTexts.title">
            @for (one of labelTargets(); track one.id) {
              <option [value]="one.id" [title]="one.title">{{ one.label }}</option>
            }
          </optgroup>
        }
      </select>
    </label>
    }
    @if (labels().length > 0) {
      <button
        #labelButton
        type="button"
        aria-haspopup="dialog"
        [title]="title(labelTexts.choose, 'mailLabel')"
        [attr.aria-keyshortcuts]="keys('mailLabel')"
        [attr.aria-expanded]="choosingLabels()"
        (click)="choosingLabels.set(!choosingLabels())"
      >
        <dl-icon name="label" [size]="18" />
        {{ t.labels }}
      </button>
      @if (choosingLabels()) {
        <app-label-picker
          [entries]="entries()"
          [anchor]="labelButton"
          (acted)="acted.emit($event)"
          (closed)="choosingLabels.set(false)"
        />
      }
    }
    @if (changeable() && !deletable()) {
      <p class="note">{{ trashNote }}</p>
    }
    @if (ruleSource(); as message) {
      <button type="button" class="rule" (click)="rules.fromMail(message)">
        <dl-icon name="settings" [size]="18" />
        {{ own.makeRule }}
      </button>
    }
    @if (sortable()) {
      <button type="button" class="group" (click)="regrouped.emit(!person())">
        {{ person() ? arrived.senderToAutomatic : arrived.senderToPeople }}
      </button>
    }
  `,
  styleUrl: "./lane-mail-actions.css",
})
export class LaneMailActions {
  readonly entries = input.required<readonly MailListEntry[]>();
  /** Die Mails lassen sich ändern (`MailActionsStore.canChange`); sonst bleibt nur das Umsortieren. */
  readonly changeable = input(true);
  /** Alle Absender stehen unter „Von Menschen“; `null` bietet das Umsortieren nicht an. */
  readonly person = input<boolean | null>(null);
  /** Beschriftung statt „Erledigt“, in Ordnern „Archivieren“. */
  readonly fileLabel = input<string>();
  readonly canFile = input(true);

  readonly done = output<void>();
  readonly acted = output<MailAction>();
  /** `true`: Absender zu „Von Menschen“. */
  readonly regrouped = output<boolean>();

  private readonly target = viewChild<ElementRef<HTMLSelectElement>>("target");

  protected readonly rules = inject(RuleStarter);
  private readonly actions = inject(MailActionsStore);
  private readonly selectMenus = inject(SelectMenus);

  protected readonly t = texts.mail.actions;
  protected readonly own = texts.lane.actions;
  protected readonly labelTexts = texts.mail.labels;
  /** Nur im Papierkorb, den der Anbieter selbst leert, fehlt „Löschen“. */
  protected readonly trashNote = texts.mail.list.trashEmptiesItself;
  protected readonly arrived = texts.lane.arrived;
  protected readonly title = withShortcut;
  protected readonly keys = ariaShortcuts;

  protected readonly unread = computed(() => this.entries().some((e) => e.unreadCount > 0));
  protected readonly flagged = computed(() => this.entries().every((e) => e.isFlagged));
  protected readonly deletable = computed(
    () => this.changeable() && this.actions.canDelete(this.entries()),
  );
  /** „Löschen“ löscht mindestens eine der Mails endgültig. */
  protected readonly forever = computed(() => this.actions.deletesForever(this.entries()));
  protected readonly targets = computed(() =>
    this.changeable() ? this.actions.moveTargets(this.entries()) : null,
  );
  protected readonly labelTargets = computed(() => this.actions.labelTargets(this.entries()));
  /** Labels zur Auswahl; leer, wo es keine gibt. */
  protected readonly labels = computed(() =>
    this.changeable() ? this.actions.labelsFor(this.entries()) : [],
  );
  /** Nach einem Abruf sind es neue Objekte, aber dieselben Zeilen. */
  private readonly rowKeys = computed(() => this.entries().map((e) => e.key).join("\n"));
  /** Die Auswahl der Labels ist offen; andere Mails schließen sie. */
  protected readonly choosingLabels = linkedSignal({
    source: this.rowKeys,
    computation: () => false,
  });
  /** Ohne Adresse lässt sich ein Absender nicht merken. */
  protected readonly sortable = computed(
    () => this.person() !== null && this.entries().some((e) => e.latest.fromAddress),
  );

  /** Die eine Mail, aus der sich eine Regel machen lässt. */
  protected readonly ruleSource = computed(() => {
    const [entry, ...more] = this.entries();
    return entry && more.length === 0 && this.rules.offeredFor(entry.latest) ? entry.latest : null;
  });

  /** V: Klappt die Ordnerauswahl auf. */
  openMove(): boolean {
    const select = this.target()?.nativeElement;
    if (!select) {
      return false;
    }
    this.selectMenus.open(select);
    return true;
  }

  /** L: Öffnet die Auswahl der Labels. */
  openLabels(): boolean {
    if (this.labels().length === 0) {
      return false;
    }
    this.choosingLabels.set(true);
    return true;
  }

  protected move(select: HTMLSelectElement): void {
    const target = select.value;
    select.value = "";
    if (target) {
      this.acted.emit(this.actions.moveTo(this.entries(), target));
    }
  }
}

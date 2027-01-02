import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  linkedSignal,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { FormField, FormRoot, form, required, submit, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { chordLabel } from "../../shared/shortcuts/key-chord";
import { StepFocus } from "../../shared/step-focus";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { toCoreUtc } from "../calendar/calendar-time";
import { SignatureStore } from "../settings/signature-store";
import { ComposeDraft } from "./compose-draft";
import { ComposeStore } from "./compose-store";
import { formatSize } from "./file-size";
import { tooLargeForGmail } from "./gmail-size";
import { dataUrl, isInlineImage, shownWidth } from "./inline-image";
import { AttachmentItem, MAX_ATTACHMENT_SIZE, MailApi, Recipient } from "./mail-api";
import { MailEditor } from "./mail-editor";
import { InlineImages, inlineImageMap, referencedIds } from "./mail-html";
import { OutboxStore } from "./outbox-store";
import { RecipientField } from "./recipient-field";
import { parseRecipients } from "./recipients";
import { SendLater } from "./send-later";
import { SendUndo } from "./send-undo";
import { SignatureMenu } from "./signature-menu";
import { PlacedSignature, TextSignature, UNKNOWN_SIGNATURE } from "./signature-mark";

/** So lange nach der letzten Eingabe wird der Entwurf gespeichert. */
export const AUTOSAVE_DELAY_MS = 1500;

/** Zustand des Entwurfs, wie ihn die Fußzeile meldet. */
type SaveState = "unsaved" | "saving" | "saved" | "failed";

interface ComposeModel {
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  body: string;
}

/**
 * Empfänger eines Entwurfs: auch halb getippte Adressen, damit sie beim
 * Weiterbearbeiten wieder dastehen. Hochgeladen werden nur gültige.
 */
function draftRecipients(line: string): Recipient[] {
  const { recipients, invalid } = parseRecipients(line);
  return [...recipients, ...invalid.map((address) => ({ name: null, address }))];
}

/** Fehler für eine Empfängerzeile mit unverständlichen Adressen. */
function recipientError(line: string) {
  const { invalid } = parseRecipients(line);
  return invalid.length === 0
    ? undefined
    : {
        kind: "recipients",
        message: texts.compose.invalidRecipients(invalid.join(", ")),
      };
}

/**
 * Formular für eine neue Mail, Antwort oder Weiterleitung. Was man tippt,
 * wird kurz danach als Entwurf gespeichert; Schließen speichert ebenfalls.
 * Senden legt die Mail in die Outbox; von dort geht sie im Hintergrund an den
 * Anbieter, nach der Bedenkzeit oder zu einem gewählten Zeitpunkt. Dateien
 * lassen sich anhängen oder auf das Formular ziehen, Bilder in den Text setzen.
 */
@Component({
  selector: "app-compose-form",
  imports: [
    FormField,
    FormRoot,
    Icon,
    MailEditor,
    RecipientField,
    SendLater,
    SignatureMenu,
    StepFocus,
  ],
  templateUrl: "./compose-form.html",
  styleUrl: "./compose-form.css",
  host: {
    "[class.dragging]": "dragging()",
    "(dragover)": "dragOver($event)",
    "(dragleave)": "dragging.set(false)",
    "(drop)": "drop($event)",
  },
})
export class ComposeForm {
  protected readonly t = texts.compose;
  protected readonly discardLabel = texts.common.discard;
  protected readonly sendKeys = chordLabel("Ctrl+Enter").join("+");

  private readonly outbox = inject(OutboxStore);
  protected readonly session = inject(SessionStore);
  private readonly compose = inject(ComposeStore);
  private readonly sending = inject(SendUndo);
  private readonly signatures = inject(SignatureStore);
  private readonly api = inject(MailApi);
  private readonly destroyRef = inject(DestroyRef);

  readonly draft = input.required<ComposeDraft>();
  /**
   * Bietet „Senden und erledigen“ als ersten Knopf an, für Antworten auf eine
   * Mail in „Angekommen“; Strg+Enter tut dasselbe.
   */
  readonly offerDone = input(false);
  /** Satz mit freien Zeiten aus dem Kalender; damit gibt es „Freie Zeiten einfügen“. */
  readonly freeTimes = input<string | null>(null);
  /** Die Mail liegt in der Outbox; `done`: Die beantwortete ist damit erledigt. Kommt vor `closed`. */
  readonly sent = output<{ done: boolean }>();
  /** Gesendet (in der Outbox), verworfen oder als Entwurf geschlossen. */
  readonly closed = output<void>();

  private readonly toField = viewChild<RecipientField>("toField");
  private readonly fileInput = viewChild<ElementRef<HTMLInputElement>>("fileInput");
  private readonly tooLargeNote = viewChild<ElementRef<HTMLElement>>("tooLargeNote");
  private readonly editor = viewChild(MailEditor);

  protected readonly model = linkedSignal<ComposeModel>(() => {
    const d = this.draft();
    return { to: d.to, cc: d.cc, bcc: d.bcc, subject: d.subject, body: d.body };
  });

  /** Konto, aus dem die Mail geht; wechselt sofort, `draft` erst mit der nächsten Anzeige. */
  private readonly accountId = linkedSignal(() => this.draft().accountId);
  /** Signatur im Text, wie der Editor sie meldet. */
  protected readonly signature = linkedSignal<TextSignature | null>(
    () => this.draft().signature ?? UNKNOWN_SIGNATURE,
  );
  private readonly defaultSignature = linkedSignal(() => this.draft().defaultSignature);
  /** ID des gespeicherten Entwurfs; entsteht beim ersten Speichern. */
  private readonly outboxId = linkedSignal(() => this.draft().outboxId);
  protected readonly attachments = linkedSignal<AttachmentItem[]>(() => this.draft().attachments);
  /** Anhänge ohne die Bilder, die im Text stehen. */
  protected readonly listedAttachments = computed(() =>
    this.attachments().filter((a) => a.contentId === null),
  );
  /** Warum die Mail mit ihren Anhängen aus diesem Konto nicht hinausgehen kann, sobald das feststeht. */
  protected readonly tooLarge = computed(() =>
    this.session.find(this.accountId())?.provider === "google"
      ? tooLargeForGmail(this.outgoing())
      : null,
  );
  /** Was mitgeht: Ein Bild, das nicht mehr im Text steht, bleibt nur für „Rückgängig“ im Editor. */
  private outgoing(): AttachmentItem[] {
    const shown = referencedIds(this.model().body);
    return this.attachments().filter(
      ({ contentId }) => contentId === null || shown.has(contentId.toLowerCase()),
    );
  }
  /** Bilder, die der Text zeigt. */
  protected readonly images = signal<InlineImages>(new Map());
  /** Dateien, die gerade angehängt werden. */
  protected readonly attaching = signal<string[]>([]);
  protected readonly attachmentError = signal<string | null>(null);
  protected readonly dragging = signal(false);
  protected readonly formatSize = formatSize;

  protected readonly saveState = signal<SaveState>("saved");
  protected readonly saveLabel = computed(() => {
    switch (this.saveState()) {
      case "unsaved":
        return "";
      case "saving":
        return texts.common.saving;
      case "saved":
        return this.outboxId() ? this.t.saved : "";
      case "failed":
        return this.t.notSaved;
    }
  });

  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  /** Speichern nacheinander, damit das erste Speichern nur einen Entwurf anlegt. */
  private saving: Promise<void> = Promise.resolve();
  /** Laufendes Anhängen; „Verwerfen“ wartet darauf, damit „Rückgängig“ alle Anhänge kennt. */
  private attachRun: Promise<unknown> = Promise.resolve();
  /** Laufender Wechsel des Absenders; „Senden“ wartet darauf. `false`, wenn er scheitert. */
  private moving: Promise<boolean> | null = null;
  private dirty = false;
  /** Gesendet, verworfen oder geschlossen: nichts mehr speichern. */
  private finished = false;
  /** „Nur senden“ statt „Senden und erledigen“. */
  private onlySend = false;
  /** „Später senden“: der gewählte Zeitpunkt. */
  private sendAt: Date | null = null;
  protected readonly choosingTime = signal(false);

  protected readonly f = form(
    this.model,
    (p) => {
      required(p.to, {
        message: this.t.recipientMissing,
        when: ({ valueOf }) => !valueOf(p.cc).trim() && !valueOf(p.bcc).trim(),
      });
      validate(p.to, ({ value }) => recipientError(value()));
      validate(p.cc, ({ value }) => recipientError(value()));
      validate(p.bcc, ({ value }) => recipientError(value()));
    },
    { submission: { action: async () => this.send() } },
  );

  /** Bcc-Zeile sichtbar; von selbst, sobald sie etwas enthält. */
  protected readonly showBcc = linkedSignal(() => this.draft().bcc.length > 0);

  protected readonly heading = computed(() => {
    const { titles } = this.t;
    const kind = this.draft().kind;
    switch (kind) {
      case "new":
        return this.draft().outboxId ? titles.draft : titles.new;
      case "reply":
        return titles.reply;
      case "replyAll":
        return titles.replyAll;
      case "forward":
        return titles.forward;
      default:
        return kind satisfies never;
    }
  });

  /** Hinweis, was der Anbieter unter den eigenen Text setzt. */
  protected readonly quoteNote = computed(() => {
    const draft = this.draft();
    if (draft.kind === "new") {
      return draft.hasRemoteAttachments ? this.t.remoteAttachments : null;
    }
    const source = draft.source;
    const from = source?.fromName || source?.fromAddress || null;
    return draft.kind === "forward" ? this.t.willForward(from) : this.t.willQuote(from);
  });

  /**
   * Adresse, von der die Mail kommt, sobald es mehrere Konten gibt. Antworten
   * und Weiterleitungen gehen immer von dem Konto aus, in dem die Mail liegt.
   */
  protected readonly sender = computed(() =>
    this.session.distinguishingName(this.draft().accountId),
  );
  protected readonly senderError = signal<CommandError | null>(null);

  /** Warum das letzte Speichern des Entwurfs scheiterte. */
  protected readonly saveError = signal<CommandError | null>(null);
  /** Schließen ging nicht, weil sich der Entwurf nicht speichern ließ. */
  protected readonly closeFailed = signal(false);
  protected readonly sendError = signal<CommandError | null>(null);
  protected readonly describeError = describeError;

  constructor() {
    afterNextRender(() => {
      if (!this.draft().signature) {
        this.recognizeSignature();
      }
      this.focusFirstField();
      void this.loadImages();
    });
    let initial = true;
    effect(() => {
      this.model();
      if (initial) {
        initial = false;
        if (!untracked(this.draft).unsaved) {
          return;
        }
      }
      untracked(() => this.changed());
    });
    this.destroyRef.onDestroy(() => {
      clearTimeout(this.saveTimer);
      // Ein anderes Formular verdrängt dieses: Getipptes nicht verlieren.
      if (!this.finished) {
        this.compose.settle(this.saveAtEnd());
      }
    });
  }

  /** Strg+Enter sendet, wie in den meisten Mailprogrammen. */
  protected sendNow(event: Event): void {
    event.preventDefault();
    void submit(this.f);
  }

  /** Sendet, ohne die beantwortete Mail zu erledigen. */
  protected async sendOnly(): Promise<void> {
    this.onlySend = true;
    try {
      await submit(this.f);
    } finally {
      this.onlySend = false;
    }
  }

  /** Legt die Mail ab, damit sie erst zu `at` hinausgeht. */
  protected async sendLater(at: Date): Promise<void> {
    this.sendAt = at;
    try {
      await submit(this.f);
    } finally {
      this.sendAt = null;
    }
  }

  /** Schickt die Mail von einem anderen Konto; ein gespeicherter Entwurf zieht dorthin um. */
  protected async changeSender(field: HTMLSelectElement): Promise<void> {
    const moving = this.moveTo(field.value, field);
    this.moving = moving;
    await moving;
    if (this.moving === moving) {
      this.moving = null;
    }
  }

  private async moveTo(accountId: string, field: HTMLSelectElement): Promise<boolean> {
    clearTimeout(this.saveTimer);
    this.senderError.set(null);
    await this.attachRun;
    await this.persist(false);
    let moved = false;
    // In der Reihe mit dem Speichern, damit kein Entwurf beim alten Konto neu entsteht.
    this.saving = this.saving.then(async () => {
      if (this.destroyRef.destroyed) {
        return;
      }
      const from = this.accountId();
      const id = this.outboxId();
      try {
        if (id) {
          await this.api.changeDraftSender(from, id, accountId);
        }
        this.changeAccount(accountId);
        moved = true;
      } catch (error) {
        field.value = from;
        this.senderError.set(toCommandError(error));
      }
    });
    await this.saving;
    return moved;
  }

  /**
   * Das neue Konto bringt seine Vorgabe mit, auch statt einer selbst gewählten
   * Signatur: So geht keine aus Versehen vom falschen Absender hinaus. Haben beide
   * dieselbe Vorgabe, bleibt die Wahl. Nur neue Mails wechseln das Konto.
   */
  private changeAccount(accountId: string): void {
    this.accountId.set(accountId);
    const next = this.signatures.defaultFor(accountId, "newMail");
    const { placed, open } = this.signature() ?? UNKNOWN_SIGNATURE;
    const same = this.defaultSignature() === (next?.id ?? null);
    // Auch dieselbe kann inzwischen einen neuen Text haben.
    if (placed ? !same || placed.id === next?.id : open) {
      this.editor()?.setSignature(next, true);
    }
    this.defaultSignature.set(next?.id ?? null);
    this.compose.changeSender(this.currentDraft());
  }

  /** Setzt die im Menü gewählte Signatur ein, `null` steht für „Keine“. Danach geht es im Text weiter. */
  protected chooseSignature(signature: PlacedSignature | null): void {
    const editor = this.editor();
    editor?.setSignature(signature);
    editor?.refocus();
  }

  /** Bei gleichem Text zählt die Vorgabe des Kontos. */
  private recognizeSignature(): void {
    const preset = this.defaultSignature();
    const saved = this.signatures.usable();
    this.editor()?.recognizeSignature([
      ...saved.filter((s) => s.id === preset),
      ...saved.filter((s) => s.id !== preset),
    ]);
  }

  /** Schließt das Formular; Getipptes bleibt als Entwurf erhalten. */
  protected async closeAsDraft(): Promise<void> {
    clearTimeout(this.saveTimer);
    if (this.outboxId() !== null || !this.isEmpty()) {
      this.dirty = true;
      await this.persist(true);
      if (this.finished || this.destroyRef.destroyed) {
        return;
      }
      if (this.saveError()) {
        // Offen bleiben: Nur hier steht der Text noch.
        this.closeFailed.set(true);
        return;
      }
      this.compose.notifyDraftsChanged();
    }
    // Inzwischen Getipptes speichert das Ende des Formulars.
    this.finished = !this.dirty;
    this.closed.emit();
  }

  /** Das Formular ist weg: Eingaben speichern und, solange die Mail offen ist, aufheben. */
  private async saveAtEnd(): Promise<void> {
    const { dirty } = this;
    this.compose.keep(this.currentDraft());
    await this.persist(true);
    await this.attachRun;
    this.compose.keep(this.currentDraft());
    if (dirty && !this.saveError()) {
      this.compose.notifyDraftsChanged();
    }
  }

  /** Verwirft die Mail samt gespeichertem Entwurf; `ComposeStore` bietet „Rückgängig“ an. */
  protected async discard(): Promise<void> {
    clearTimeout(this.saveTimer);
    this.finished = true;
    await this.attachRun;
    await this.saving;
    if (this.outboxId() !== null || !this.isEmpty()) {
      this.compose.discard(this.currentDraft());
    }
    this.closed.emit();
  }

  protected insertFreeTimes(text: string): void {
    this.editor()?.insert(text);
  }

  protected chooseFiles(): void {
    this.fileInput()?.nativeElement.click();
  }

  protected filesChosen(event: Event): void {
    const input = event.target as HTMLInputElement;
    const files = Array.from(input.files ?? []);
    input.value = "";
    void this.attach(files);
  }

  protected dragOver(event: DragEvent): void {
    if (event.dataTransfer?.types.includes("Files")) {
      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      this.dragging.set(true);
    }
  }

  protected drop(event: DragEvent): void {
    this.dragging.set(false);
    const files = Array.from(event.dataTransfer?.files ?? []);
    // Bilder über dem Text hat der Editor schon übernommen.
    if (files.length > 0 && !event.defaultPrevented) {
      event.preventDefault();
      void this.attach(files);
    }
  }

  /** Setzt Bilder in den Text; was dafür nicht taugt, wird angehängt. */
  protected addImages(files: File[]): Promise<void> {
    const run = this.placeImages(files.filter(isInlineImage));
    this.attachRun = Promise.all([this.attachRun, run]);
    const others = files.filter((file) => !isInlineImage(file));
    return others.length > 0 ? this.attach(others) : run;
  }

  private async placeImages(files: File[]): Promise<void> {
    this.attachmentError.set(null);
    for (const file of files) {
      this.attaching.update((names) => [...names, file.name]);
      try {
        const id = await this.ensureSaved();
        const { contentId, ...item } = await this.api.addAttachment(
          this.accountId(),
          id,
          file,
          true,
        );
        if (!contentId) {
          throw new Error(this.t.imageWithoutId);
        }
        const [url, width] = await Promise.all([dataUrl(file), shownWidth(file)]);
        this.attachments.update((list) => [...list, { ...item, contentId }]);
        this.images.update((images) => new Map(images).set(contentId.toLowerCase(), url));
        this.editor()?.insertImage({ contentId, alt: file.name.replace(/\.\w+$/, ""), width });
      } catch (error) {
        this.attachmentError.set(
          this.t.insertFailed(file.name, describeError(toCommandError(error))),
        );
      } finally {
        this.attaching.update((names) => names.filter((n, i) => i !== names.indexOf(file.name)));
      }
    }
  }

  /** Holt die Bilder eines gespeicherten Entwurfs; ohne sie steht dort ihr Alternativtext. */
  private async loadImages(): Promise<void> {
    const { accountId, outboxId, body } = this.draft();
    if (!outboxId || !/cid:/i.test(body)) {
      return;
    }
    try {
      const stored = inlineImageMap(await this.api.draftInlineImages(accountId, outboxId));
      this.images.update((added) => new Map([...stored, ...added]));
    } catch {
      // Gesendet werden sie trotzdem.
    }
  }

  /** Hängt Dateien an; der Entwurf wird dafür gespeichert, falls nötig. */
  attach(files: File[]): Promise<void> {
    const run = this.attachAll(files);
    this.attachRun = Promise.all([this.attachRun, run]);
    return run;
  }

  private async attachAll(files: File[]): Promise<void> {
    this.attachmentError.set(null);
    const tooLarge = files.filter((f) => f.size > MAX_ATTACHMENT_SIZE);
    if (tooLarge.length > 0) {
      this.attachmentError.set(
        this.t.tooLarge(formatSize(MAX_ATTACHMENT_SIZE), tooLarge.map((f) => f.name).join(", ")),
      );
    }
    for (const file of files.filter((f) => f.size <= MAX_ATTACHMENT_SIZE)) {
      this.attaching.update((names) => [...names, file.name]);
      try {
        const id = await this.ensureSaved();
        const item = await this.api.addAttachment(this.accountId(), id, file);
        this.attachments.update((list) => [...list, item]);
      } catch (error) {
        this.attachmentError.set(
          this.t.attachFailed(file.name, describeError(toCommandError(error))),
        );
      } finally {
        this.attaching.update((names) => names.filter((n, i) => i !== names.indexOf(file.name)));
      }
    }
  }

  protected async removeAttachment(attachment: AttachmentItem): Promise<void> {
    const id = this.outboxId();
    if (!id) {
      return;
    }
    this.attachmentError.set(null);
    try {
      await this.api.removeAttachment(this.accountId(), id, attachment.id);
      this.attachments.update((list) => list.filter((a) => a.id !== attachment.id));
    } catch (error) {
      this.attachmentError.set(describeError(toCommandError(error)));
    }
  }

  private async send(): Promise<undefined> {
    const done = this.offerDone() && !this.onlySend;
    this.sendError.set(null);
    clearTimeout(this.saveTimer);
    // Gerade einen anderen Absender gewählt: Nie aus dem alten Konto senden.
    if (this.moving && !(await this.moving)) {
      return undefined;
    }
    // Ein Bild, das gerade noch abgelegt wird, soll mit.
    await this.attachRun;
    await this.saving;
    if (this.tooLarge()) {
      this.tooLargeNote()?.nativeElement.focus();
      return undefined;
    }
    const value = this.model();
    const draft = this.draft();
    const accountId = this.accountId();
    try {
      const item = await this.outbox.queue(accountId, {
        id: this.outboxId(),
        kind: draft.kind,
        sourceMessageId: draft.sourceMessageId,
        subject: value.subject,
        to: parseRecipients(value.to).recipients,
        cc: parseRecipients(value.cc).recipients,
        bcc: parseRecipients(value.bcc).recipients,
        bodyHtml: value.body,
        sendAt: this.sendAt && toCoreUtc(this.sendAt),
      });
      this.finished = true;
      this.compose.noteSent({ ...this.currentDraft(), outboxId: item.id });
      this.sending.offer(accountId, item, this.sendAt !== null);
      if (this.outboxId()) {
        this.compose.notifyDraftsChanged();
      }
      this.sent.emit({ done });
      this.closed.emit();
    } catch (error) {
      this.sendError.set(toCommandError(error));
    }
    return undefined;
  }

  private changed(): void {
    if (this.finished) {
      return;
    }
    this.dirty = true;
    this.saveState.set("unsaved");
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => void this.persist(false), AUTOSAVE_DELAY_MS);
  }

  /** Gibt die ID des Entwurfs zurück und legt ihn dafür an, falls nötig. */
  private async ensureSaved(): Promise<string> {
    await this.saving;
    const existing = this.outboxId();
    if (existing) {
      return existing;
    }
    this.dirty = true;
    await this.persist(false, true);
    const id = this.outboxId();
    if (!id) {
      throw { kind: "other", message: this.t.saveFailed } satisfies CommandError;
    }
    return id;
  }

  /**
   * Speichert den Entwurf, nach allen vorher begonnenen Speichervorgängen.
   * Ein leeres neues Formular wird nur mit `force` gespeichert.
   */
  private persist(uploadNow: boolean, force = false): Promise<void> {
    this.saving = this.saving.then(async () => {
      if (!this.dirty || (!force && this.outboxId() === null && this.isEmpty())) {
        return;
      }
      this.dirty = false;
      this.saveState.set("saving");
      const value = this.model();
      const draft = this.draft();
      try {
        const id = await this.api.saveDraft(
          this.accountId(),
          {
            id: this.outboxId(),
            kind: draft.kind,
            sourceMessageId: draft.sourceMessageId,
            subject: value.subject,
            to: draftRecipients(value.to),
            cc: draftRecipients(value.cc),
            bcc: draftRecipients(value.bcc),
            bodyHtml: value.body,
          },
          uploadNow,
        );
        this.outboxId.set(id);
        this.compose.noteSaved(draft, id);
        this.saveError.set(null);
        this.closeFailed.set(false);
        this.saveState.set(this.dirty ? "unsaved" : "saved");
      } catch (error) {
        this.dirty = true;
        this.saveError.set(toCommandError(error));
        this.saveState.set("failed");
      }
    });
    return this.saving;
  }

  /** Der Entwurf mit allem, was gerade im Formular steht. */
  private currentDraft(): ComposeDraft {
    return {
      ...this.draft(),
      ...this.model(),
      accountId: this.accountId(),
      outboxId: this.outboxId(),
      signature: this.signature(),
      defaultSignature: this.defaultSignature(),
      attachments: this.attachments(),
      unsaved: this.saveError() !== null,
    };
  }

  /** Noch nichts eingegeben, was sich zu speichern lohnt. */
  private isEmpty(): boolean {
    const v = this.model();
    const draft = this.draft();
    // Bei Antworten sind Empfänger und Betreff vorbelegt; erst Text zählt.
    const prefilled = draft.kind !== "new";
    return (
      // Eine Signatur, egal welche, ist noch kein eigener Text.
      (this.signature()?.alone ?? false) &&
      this.attachments().length === 0 &&
      (prefilled || (!v.to.trim() && !v.cc.trim() && !v.bcc.trim() && !v.subject.trim()))
    );
  }

  /** Antworten beginnen im Text, neue Mails und Weiterleitungen bei „An“. */
  private focusFirstField(): void {
    if (this.draft().to) {
      this.editor()?.focus();
    } else {
      this.toField()?.focus();
    }
  }
}

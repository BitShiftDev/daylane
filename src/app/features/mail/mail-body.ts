import {
  Component,
  DestroyRef,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import { DomSanitizer } from "@angular/platform-browser";

import { Icon } from "../../shared/icons/icon";
import { ShortcutService } from "../../shared/shortcuts/shortcut-service";
import { texts } from "../../texts/texts";
import { AppColors } from "../settings/app-colors";
import { ColorScheme } from "../settings/color-scheme";
import { MessageBody } from "./mail-api";
import { darkenMail } from "./mail-dark";
import { InlineImages, MailColors, mailDocument } from "./mail-html";

/** Links, die die App im Systembrowser bzw. Mailprogramm öffnet. */
const OPENABLE = /^(?:https?|mailto):/i;

/**
 * Mailtext in einem abgeschotteten iframe, so hoch wie sein Inhalt. Mehrere
 * Mails einer Konversation stehen so untereinander und scrollen gemeinsam.
 *
 * Im dunklen Design erscheint jede Mail dunkel: ohne eigene Farben in denen der
 * App, sonst umgefärbt (`darkenMail`). Ein Knopf zeigt das Original auf Weiß,
 * etwa wenn ein Logo auf dunklem Grund verschwindet. Im hellen Design stehen
 * Mails mit eigenen Farben immer auf Weiß.
 *
 * `sandbox` erlaubt keine Skripte, keine Formulare, keine Popups und keine
 * Navigation des Hauptfensters. `allow-same-origin` braucht die App nur, um
 * Klicks auf Links und Tastenkürzel abzufangen und die Höhe des Inhalts zu messen; ohne
 * `allow-scripts` kann das Dokument davon selbst nichts nutzen.
 */
@Component({
  selector: "app-mail-body",
  imports: [Icon],
  template: `
    @if (doc().blockedRemote > 0 && !allowRemote()) {
      <div class="remote" role="status">
        <dl-icon name="image" [size]="18" />
        <p>{{ blockedNotice() }}</p>
        <button type="button" (click)="allowRemote.set(true)">{{ t.loadImages }}</button>
      </div>
    }
    <div class="frame" [class.themed]="doc().themed">
      <iframe
        #frame
        [title]="t.text"
        sandbox="allow-same-origin"
        referrerpolicy="no-referrer"
        [class.pending]="pending()"
        [srcdoc]="srcdoc()"
        [style.height.px]="height()"
        (load)="attach(frame)"
      ></iframe>
      @if (scheme.dark()) {
        <button
          type="button"
          class="quiet scheme"
          [title]="t.showLight"
          [attr.aria-pressed]="!doc().dark"
          (click)="light.set(doc().dark)"
        >
          <dl-icon [name]="doc().dark ? 'sun' : 'moon'" [size]="16" [label]="t.showLight" />
        </button>
      }
    </div>
  `,
  styleUrl: "./mail-body.css",
})
export class MailBody {
  protected readonly t = texts.mail.reading;

  readonly body = input.required<MessageBody>();
  /** Bilder, die an der Mail hängen und im Text stehen. */
  readonly images = input<InlineImages>(new Map());
  /** Hinweis, wenn externe Bilder blockiert sind. */
  readonly blockedNotice = input(texts.mail.reading.imagesBlocked);
  /** Ein Link in der Mail wurde angeklickt; die Adresse ist vollständig aufgelöst. */
  readonly linkOpened = output<string>();
  /** Ziel des Links unter dem Mauszeiger, `null` beim Verlassen. */
  readonly linkHovered = output<string | null>();

  private readonly sanitizer = inject(DomSanitizer);
  private readonly shortcuts = inject(ShortcutService);
  protected readonly scheme = inject(ColorScheme);
  private readonly appColors = inject(AppColors);

  /** Externe Bilder erst nach Klick; jede neue Mail beginnt wieder blockiert. */
  protected readonly allowRemote = linkedSignal({
    source: this.body,
    computation: () => false,
  });

  /** Externe Bilder sind für diese Mail freigegeben; dann stehen sie auch auf dem Papier. */
  readonly remoteAllowed = this.allowRemote.asReadonly();

  /** Im dunklen Design trotzdem hell; gilt nur für diese Mail. */
  protected readonly light = linkedSignal({
    source: this.body,
    computation: () => false,
  });

  /** Farben der App für den Mailtext; `null` zeigt ihn schwarz auf weiß. Gleich bleibende laden ihn nicht neu. */
  private readonly colors = computed<MailColors | null>(
    () => {
      const dark = this.scheme.dark();
      if (dark && this.light()) {
        return null;
      }
      const { bg, text, accent } = this.appColors.palettes()[dark ? "dark" : "light"];
      return { dark, bg, text, accent };
    },
    { equal: (a, b) => JSON.stringify(a) === JSON.stringify(b) },
  );

  protected readonly doc = computed(() =>
    mailDocument(this.body(), this.allowRemote(), this.colors(), this.images()),
  );

  /** Das Dokument trägt noch die hellen Farben der Mail; solange bleibt es verborgen. */
  protected readonly pending = linkedSignal({
    source: this.doc,
    computation: (mail) => mail.toDarken,
  });

  /** Nur bereits bereinigtes HTML wird als vertrauenswürdig markiert. */
  protected readonly srcdoc = computed(() =>
    this.sanitizer.bypassSecurityTrustHtml(this.doc().html),
  );

  /** Höhe des Inhalts in Pixeln; `null`, bis das Dokument geladen ist. */
  protected readonly height = signal<number | null>(null);

  private readonly frame = viewChild.required<ElementRef<HTMLIFrameElement>>("frame");

  /** Wurzel des zuletzt umgefärbten Dokuments. */
  private darkened: HTMLElement | null = null;

  private resizeObserver: ResizeObserver | null = null;

  constructor() {
    afterRenderEffect((onCleanup) => {
      if (!this.doc().toDarken) {
        return;
      }
      // `load` käme erst, wenn alle Bilder da sind. Dass der Text da ist, meldet
      // ein iframe nicht, deshalb schaut die App in jedem Frame nach.
      const frame = this.frame().nativeElement;
      let next = 0;
      const look = () => {
        if (!this.darken(frame)) {
          next = requestAnimationFrame(look);
        }
      };
      untracked(look);
      onCleanup(() => cancelAnimationFrame(next));
    });
    inject(DestroyRef).onDestroy(() => this.resizeObserver?.disconnect());
  }

  /** Färbt die Mail um und zeigt sie. `false`, solange das iframe sie noch nicht ganz gelesen hat. */
  private darken(frame: HTMLIFrameElement): boolean {
    const doc = frame.contentDocument;
    const root = doc?.documentElement;
    const id = root?.dataset["mail"];
    // Ein neues iframe meldet zuerst sein leeres Dokument, noch vor den Eingaben der Komponente.
    if (!doc || !root || !id || doc.readyState === "loading" || id !== this.doc().id) {
      return false;
    }
    const colors = this.colors();
    // Wandert das iframe im Aufbau der Seite, lädt es dieselbe Mail noch einmal.
    if (this.doc().toDarken && colors && this.darkened !== root) {
      this.darkened = root;
      try {
        darkenMail(doc, colors);
      } finally {
        // Auch nach einem Fehler: lieber hell als gar nicht zu sehen.
        this.pending.set(false);
      }
    }
    return true;
  }

  /** Hängt sich nach jedem Laden an das Dokument im iframe. */
  protected attach(frame: HTMLIFrameElement): void {
    // In einem verdeckten Fenster gibt es keine Frames, in denen das schon geschehen wäre.
    this.darken(frame);
    this.linkHovered.emit(null);
    this.resizeObserver?.disconnect();
    const doc = frame.contentDocument;
    if (!doc) {
      return;
    }
    doc.addEventListener("click", (event) => this.onClick(event));
    // Nach einem Klick in den Text liegt der Fokus im iframe; die Kürzel sollen weiter wirken.
    this.shortcuts.listenTo(doc);
    doc.addEventListener("mouseover", (event) => {
      this.linkHovered.emit(linkAt(event.target)?.href ?? null);
    });
    doc.documentElement.addEventListener("mouseleave", () => this.linkHovered.emit(null));
    this.fitHeight(doc);
  }

  /** Folgt der Höhe des Inhalts, auch wenn später Bilder nachladen. */
  private fitHeight(doc: Document): void {
    const body = doc.body;
    const view = doc.defaultView;
    if (!body || !view) {
      return;
    }
    const measure = () => {
      const style = view.getComputedStyle(body);
      const margins = (parseFloat(style.marginTop) || 0) + (parseFloat(style.marginBottom) || 0);
      this.height.set(Math.ceil(Math.max(body.scrollHeight, body.offsetHeight) + margins));
    };
    measure();
    // Der Beobachter gehört zum Fenster des iframes, nicht zum Hauptfenster.
    // Ändert die neue Höhe die Breite im iframe (etwa weil der Lesebereich
    // eine Bildlaufleiste bekommt), meldet der Browser „ResizeObserver loop
    // completed with undelivered notifications“ im Fenster des Beobachters;
    // im Hauptfenster landete das als Fehler bei Angular. Die Meldung ist
    // harmlos, die übrige Messung kommt einen Frame später.
    const Observer = view.ResizeObserver ?? globalThis.ResizeObserver;
    if (Observer) {
      // Erst im nächsten Frame anpassen: Eine neue Höhe im Rückruf selbst
      // änderte das Layout noch im selben Durchlauf.
      this.resizeObserver = new Observer(() => view.requestAnimationFrame(measure));
      this.resizeObserver.observe(body);
    }
  }

  private onClick(event: Event): void {
    const link = linkAt(event.target);
    if (!link || link.getAttribute("href")?.startsWith("#")) {
      return;
    }
    // Nie im iframe navigieren; alles andere als Web- und Mailadressen bleibt zu.
    event.preventDefault();
    if (OPENABLE.test(link.href)) {
      this.linkOpened.emit(link.href);
    }
  }
}

/**
 * Link am Ereignisziel. Elemente im iframe gehören zu einem anderen Fenster,
 * `instanceof` mit den Klassen des Hauptfensters greift deshalb nicht.
 */
function linkAt(target: EventTarget | null): HTMLAnchorElement | null {
  const element = target as Element | null;
  if (typeof element?.closest !== "function") {
    return null;
  }
  return element.closest<HTMLAnchorElement>("a[href]");
}

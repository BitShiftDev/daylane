import {
  Component,
  computed,
  inject,
  input,
  linkedSignal,
  output,
  signal,
} from "@angular/core";
import { DomSanitizer } from "@angular/platform-browser";

import { Icon } from "../../shared/icons/icon";
import { MessageBody } from "./mail-api";
import { mailDocument } from "./mail-html";

/** Links, die die App im Systembrowser bzw. Mailprogramm öffnet. */
const OPENABLE = /^(?:https?|mailto):/i;

/**
 * Mailtext in einem abgeschotteten iframe.
 *
 * `sandbox` erlaubt keine Skripte, keine Formulare, keine Popups und keine
 * Navigation des Hauptfensters. `allow-same-origin` braucht die App nur, um
 * Klicks auf Links abzufangen und im Systembrowser zu öffnen; ohne
 * `allow-scripts` kann das Dokument davon selbst nichts nutzen.
 */
@Component({
  selector: "app-mail-body",
  imports: [Icon],
  template: `
    @if (doc().blockedRemote > 0 && !allowRemote()) {
      <div class="remote" role="status">
        <dl-icon name="image" [size]="18" />
        <p>
          Externe Bilder wurden blockiert, damit der Absender nicht erfährt,
          dass du die Mail geöffnet hast.
        </p>
        <button type="button" (click)="allowRemote.set(true)">Bilder laden</button>
      </div>
    }
    <iframe
      #frame
      title="Mailtext"
      sandbox="allow-same-origin"
      referrerpolicy="no-referrer"
      [srcdoc]="srcdoc()"
      (load)="attach(frame)"
    ></iframe>
    @if (hoveredLink(); as link) {
      <p class="link-target">{{ link }}</p>
    }
  `,
  styleUrl: "./mail-body.css",
})
export class MailBody {
  readonly body = input.required<MessageBody>();
  /** Ein Link in der Mail wurde angeklickt; die Adresse ist vollständig aufgelöst. */
  readonly linkOpened = output<string>();

  private readonly sanitizer = inject(DomSanitizer);

  /** Externe Bilder erst nach Klick; jede neue Mail beginnt wieder blockiert. */
  protected readonly allowRemote = linkedSignal({
    source: this.body,
    computation: () => false,
  });

  protected readonly doc = computed(() => mailDocument(this.body(), this.allowRemote()));

  /** Nur bereits bereinigtes HTML wird als vertrauenswürdig markiert. */
  protected readonly srcdoc = computed(() =>
    this.sanitizer.bypassSecurityTrustHtml(this.doc().html),
  );

  /** Ziel des Links unter dem Mauszeiger, damit man es vor dem Klick sieht. */
  protected readonly hoveredLink = signal<string | null>(null);

  /** Hängt sich nach jedem Laden an das Dokument im iframe. */
  protected attach(frame: HTMLIFrameElement): void {
    this.hoveredLink.set(null);
    const doc = frame.contentDocument;
    if (!doc) {
      return;
    }
    doc.addEventListener("click", (event) => this.onClick(event));
    doc.addEventListener("mouseover", (event) => {
      this.hoveredLink.set(linkAt(event.target)?.href ?? null);
    });
    doc.documentElement.addEventListener("mouseleave", () => this.hoveredLink.set(null));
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

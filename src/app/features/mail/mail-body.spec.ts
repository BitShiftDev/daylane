import { signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { AppColors } from "../settings/app-colors";
import { ColorScheme } from "../settings/color-scheme";
import { MailBody } from "./mail-body";
import { MessageBody } from "./mail-api";

const WITH_TRACKER: MessageBody = {
  contentType: "html",
  content:
    '<p>Hallo</p><img src="https://tracker.example/p.gif"><script>alert(1)</script>',
};

async function renderBody(body: MessageBody, dark = false) {
  const linkOpened = vi.fn();
  const linkHovered = vi.fn();
  const result = await render(MailBody, {
    inputs: { body },
    on: { linkOpened, linkHovered },
    providers: [{ provide: ColorScheme, useValue: { dark: signal(dark) } }],
  });
  const frame = result.container.querySelector("iframe")!;
  return { ...result, frame, linkOpened, linkHovered };
}

/** Lädt `srcdoc`, das kann jsdom nicht. Ohne `done` stehen Bilder noch aus, und `load` fehlt. */
function open(frame: HTMLIFrameElement, done = false) {
  const parsed = new DOMParser().parseFromString(frame.getAttribute("srcdoc")!, "text/html");
  const doc = frame.contentDocument!;
  doc.replaceChild(doc.importNode(parsed.documentElement, true), doc.documentElement);
  if (done) {
    frame.dispatchEvent(new Event("load"));
  }
  return doc;
}

const nextFrame = () => new Promise((resolve) => requestAnimationFrame(resolve));

/** Füllt das Dokument des iframes und meldet es als geladen, wie der Browser. */
async function load(frame: HTMLIFrameElement, html: string) {
  frame.contentDocument!.body.innerHTML = html;
  frame.dispatchEvent(new Event("load"));
}

describe("MailBody", () => {
  it("zeigt die Mail in einem iframe ohne Skripte", async () => {
    const { frame } = await renderBody(WITH_TRACKER);

    expect(frame.getAttribute("sandbox")).toBe("allow-same-origin");
    expect(frame.getAttribute("referrerpolicy")).toBe("no-referrer");
    const srcdoc = frame.getAttribute("srcdoc") ?? "";
    expect(srcdoc).toContain("<p>Hallo</p>");
    expect(srcdoc).not.toContain("<script>");
    expect(srcdoc).not.toContain("tracker.example");
    expect(srcdoc).toContain("default-src 'none'");
  });

  it("lädt externe Bilder erst nach Klick", async () => {
    const { frame, fixture } = await renderBody(WITH_TRACKER);

    expect(screen.getByRole("status").textContent).toContain("Externe Bilder wurden blockiert");
    screen.getByRole("button", { name: "Bilder laden" }).click();
    await fixture.whenStable();

    expect(screen.queryByRole("status")).toBeNull();
    expect(frame.getAttribute("srcdoc")).toContain("https://tracker.example/p.gif");
  });

  it("blockiert Bilder in der nächsten Mail wieder", async () => {
    const { fixture } = await renderBody(WITH_TRACKER);
    screen.getByRole("button", { name: "Bilder laden" }).click();
    await fixture.whenStable();

    fixture.componentRef.setInput("body", { ...WITH_TRACKER, content: WITH_TRACKER.content + " " });
    await fixture.whenStable();

    expect(screen.getByRole("button", { name: "Bilder laden" })).toBeTruthy();
  });

  it("zeigt bei Mails ohne externe Inhalte keinen Hinweis", async () => {
    await renderBody({ contentType: "text", content: "Nur Text" });

    expect(screen.queryByRole("button", { name: "Bilder laden" })).toBeNull();
  });

  it("öffnet Links nach außen statt im iframe", async () => {
    const { frame, linkOpened } = await renderBody(WITH_TRACKER);
    await load(frame, '<a href="https://example.org/plan"><b>Plan</b></a>');

    const bold = frame.contentDocument!.querySelector("b")!;
    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    bold.dispatchEvent(click);

    expect(click.defaultPrevented).toBe(true);
    expect(linkOpened).toHaveBeenCalledWith("https://example.org/plan");
  });

  it("öffnet nur Web- und Mailadressen", async () => {
    const { frame, linkOpened } = await renderBody(WITH_TRACKER);
    await load(frame, '<a href="file:///etc/passwd">Datei</a>');

    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    frame.contentDocument!.querySelector("a")!.dispatchEvent(click);

    expect(click.defaultPrevented).toBe(true);
    expect(linkOpened).not.toHaveBeenCalled();
  });

  it("meldet das Ziel eines Links unter dem Mauszeiger", async () => {
    const { frame, linkHovered } = await renderBody(WITH_TRACKER);
    await load(frame, '<a href="https://example.org/plan">Plan</a>');

    frame.contentDocument!
      .querySelector("a")!
      .dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    frame.contentDocument!.body.dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));

    expect(linkHovered.mock.calls.map((c) => c[0])).toEqual([
      null,
      "https://example.org/plan",
      null,
    ]);
  });

  it("passt die Höhe des iframes an den Inhalt an", async () => {
    const { frame, fixture } = await renderBody(WITH_TRACKER);
    Object.defineProperty(frame.contentDocument!.body, "scrollHeight", { value: 420 });

    await load(frame, "<p>Hallo</p>");
    await fixture.whenStable();

    expect(frame.style.height).toBe("420px");
  });

  it("zeigt im hellen Design keinen Umschalter", async () => {
    const { frame } = await renderBody({ contentType: "text", content: "Hallo" });

    expect(frame.getAttribute("srcdoc")).toContain("color-scheme: light");
    expect(screen.queryByRole("button", { name: "Mailtext hell anzeigen" })).toBeNull();
  });

  it("zeigt Mails ohne eigene Farben im dunklen Design dunkel, auf Wunsch hell", async () => {
    const { frame, fixture } = await renderBody({ contentType: "text", content: "Hallo" }, true);

    expect(frame.getAttribute("srcdoc")).toContain("color-scheme: dark");
    expect(frame.parentElement!.classList).toContain("themed");
    expect(frame.classList).not.toContain("pending");
    const toggle = screen.getByRole("button", { name: "Mailtext hell anzeigen" });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");

    toggle.click();
    await fixture.whenStable();

    expect(frame.getAttribute("srcdoc")).toContain("color-scheme: light");
    expect(toggle.getAttribute("aria-pressed")).toBe("true");

    // Die nächste Mail beginnt wieder dunkel.
    fixture.componentRef.setInput("body", { contentType: "text", content: "Nächste" });
    await fixture.whenStable();
    expect(frame.getAttribute("srcdoc")).toContain("color-scheme: dark");
  });

  it("folgt den eigenen Farben der App", async () => {
    const { frame, fixture } = await renderBody({ contentType: "text", content: "Hallo" });
    expect(frame.getAttribute("srcdoc")).toContain("background: #ffffff");

    fixture.debugElement.injector.get(AppColors).try("light", "bg", "#fffaf0");
    await fixture.whenStable();
    expect(frame.getAttribute("srcdoc")).toContain("background: #fffaf0");
  });

  describe("Mails mit eigenen Farben im dunklen Design", () => {
    const COLORED: MessageBody = {
      contentType: "html",
      content: '<p style="color: #222222 !important">Newsletter</p>',
    };
    const toggle = () => screen.getByRole("button", { name: "Mailtext hell anzeigen" });

    it("bleiben verborgen, bis sie dunkel sind, und warten nicht auf Bilder", async () => {
      const { frame, fixture } = await renderBody(COLORED, true);
      expect(frame.classList).toContain("pending");
      expect(frame.parentElement!.classList).toContain("themed");

      const paragraph = open(frame).querySelector("p")!;
      await nextFrame();
      await fixture.whenStable();

      expect(paragraph.style.color).toBe("rgb(240, 236, 247)");
      expect(paragraph.style.getPropertyPriority("color")).toBe("important");
      expect(frame.classList).not.toContain("pending");
      expect(toggle().getAttribute("aria-pressed")).toBe("false");
    });

    it("färbt nie das Dokument der vorigen Mail um", async () => {
      const { frame, fixture } = await renderBody(COLORED, true);
      const old = open(frame);
      fixture.componentRef.setInput("body", { ...COLORED, content: COLORED.content + "<p>Neu</p>" });
      await fixture.whenStable();
      old.querySelector("p")!.removeAttribute("style");
      frame.dispatchEvent(new Event("load"));
      await nextFrame();
      await fixture.whenStable();

      expect(old.querySelector("p")!.hasAttribute("style")).toBe(false);
      expect(frame.classList).toContain("pending");
    });

    it("meldet für das leere Dokument eines neuen iframes keinen Fehler", () => {
      // So kommt `load` im Browser: beim Einfügen, bevor `body` gesetzt ist.
      const fixture = TestBed.createComponent(MailBody);

      expect(() => fixture.componentInstance["attach"](document.createElement("iframe"))).not.toThrow();
      fixture.destroy();
    });

    it("zeigt auf Wunsch das Original, die nächste Mail wieder dunkel", async () => {
      const { frame, fixture } = await renderBody(COLORED, true);
      open(frame, true);

      toggle().click();
      await fixture.whenStable();
      expect(frame.getAttribute("srcdoc")).toContain(COLORED.content);
      expect(open(frame, true).querySelector("p")!.style.color).toBe("rgb(34, 34, 34)");
      expect(frame.classList).not.toContain("pending");
      expect(frame.parentElement!.classList).not.toContain("themed");
      expect(toggle().getAttribute("aria-pressed")).toBe("true");

      fixture.componentRef.setInput("body", { ...COLORED, content: COLORED.content + "<p>Neu</p>" });
      await fixture.whenStable();
      expect(frame.classList).toContain("pending");
      expect(open(frame, true).querySelector("p")!.style.color).toBe("rgb(240, 236, 247)");
    });

    it("folgen den eigenen Farben der App und dem Wechsel des Designs", async () => {
      const dark = signal(true);
      const { container, fixture } = await render(MailBody, {
        inputs: { body: COLORED },
        providers: [{ provide: ColorScheme, useValue: { dark } }],
      });
      const frame = container.querySelector("iframe")!;
      open(frame, true);

      fixture.debugElement.injector.get(AppColors).try("dark", "text", "#ffeedd");
      await fixture.whenStable();
      expect(open(frame, true).querySelector("p")!.style.color).toBe("rgb(255, 238, 221)");

      dark.set(false);
      await fixture.whenStable();
      expect(open(frame, true).querySelector("p")!.style.color).toBe("rgb(34, 34, 34)");
      expect(screen.queryByRole("button", { name: "Mailtext hell anzeigen" })).toBeNull();
    });
  });
});

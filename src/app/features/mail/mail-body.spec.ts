import { signal } from "@angular/core";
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
    expect(frame.classList).toContain("themed");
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

  it("lässt Mails mit eigenen Farben hell, ohne Umschalter", async () => {
    const { frame } = await renderBody(
      { contentType: "html", content: '<p style="color: #8a4b12">Newsletter</p>' },
      true,
    );

    expect(frame.getAttribute("srcdoc")).toContain("color-scheme: light");
    expect(screen.queryByRole("button", { name: "Mailtext hell anzeigen" })).toBeNull();
  });
});

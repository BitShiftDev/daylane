import { render, screen } from "@testing-library/angular";
import type { Editor } from "@tiptap/core";

import { MailEditor, isAllowedLink } from "./mail-editor";

describe("MailEditor", () => {
  it("zeigt den Startwert und eine benannte Werkzeugleiste", async () => {
    const { fixture } = await render(MailEditor, {
      inputs: { value: "<p>Hallo <strong>Anna</strong></p>" },
    });
    await fixture.whenStable();

    const text = screen.getByRole("textbox", { name: "Text der Mail" });
    expect(text.querySelector("strong")?.textContent).toBe("Anna");
    expect(screen.getByRole("toolbar", { name: "Formatierung: Text der Mail" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Fett (Strg+B)" })).toBeTruthy();
  });

  it("verwirft Skripte und Bilder aus eingefügtem HTML", async () => {
    const { fixture } = await render(MailEditor, {
      inputs: { value: '<p>Text</p><script>alert(1)</script><img src="https://x.test/p.gif">' },
    });
    await fixture.whenStable();

    const text = screen.getByRole("textbox", { name: "Text der Mail" });
    expect(text.querySelector("script, img")).toBeNull();
    expect(text.textContent).toBe("Text");
  });
});

describe("Abschnitt ersetzen", () => {
  const WORK = "<p>Alex Winter<br>Beispiel GmbH</p>";
  const HOME = "<p>Alex</p>";

  beforeEach(() => {
    // jsdom kennt keine Maße; der Editor fragt nach ihnen, wenn er zur Schreibmarke rollt.
    Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
    Element.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  });

  async function open(value: string) {
    const { fixture } = await render(MailEditor, { inputs: { value, images: new Map() } });
    await fixture.whenStable();
    const text = screen.getByRole("textbox", { name: "Text der Mail" });
    const { editor } = text as HTMLElement & { editor: Editor };
    return { text, editor, mail: fixture.componentInstance };
  }

  const undo = () => screen.getByRole("button", { name: "Rückgängig" }).click();

  it("tauscht nur die Signatur und lässt Schreibmarke, Bild und P.S. stehen", async () => {
    const image = '<p>Plan: <img src="cid:a@x" alt="Skizze"></p>';
    const { text, editor, mail } = await open(`<p>Hallo</p>${image}${WORK}<p>P.S. Bis bald</p>`);
    const img = text.querySelector("img");
    editor.commands.setTextSelection(4);

    mail.replaceSection(WORK, HOME);

    expect([...text.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "Hallo",
      "Plan: ",
      "Alex",
      "P.S. Bis bald",
    ]);
    expect(mail.value()).toBe(editor.getHTML());
    expect(text.querySelector("img")).toBe(img);
    expect(editor.state.selection.from).toBe(4);
    editor.commands.insertContent("!");
    expect(mail.value()).toMatch(/^<p>Hal!lo<\/p>/);
  });

  it("nimmt mit Strg+Z nur den Wechsel zurück, nicht das direkt davor oder danach Getippte", async () => {
    const { editor, mail } = await open(`<p></p>${WORK}`);
    editor.commands.insertContentAt(1, "Hallo");
    mail.replaceSection(WORK, HOME);
    editor.commands.insertContentAt(6, " Anna");
    expect(mail.value()).toBe(`<p>Hallo Anna</p>${HOME}`);

    undo();
    expect(mail.value()).toBe(`<p>Hallo</p>${HOME}`);
    undo();
    expect(mail.value()).toBe(`<p>Hallo</p>${WORK}`);
    undo();
    expect(mail.value()).toBe(`<p></p>${WORK}`);
  });

  it("setzt ohne alte Signatur die neue ans Ende", async () => {
    const { mail } = await open("");
    mail.replaceSection("", HOME);
    expect(mail.value()).toBe(`<p></p>${HOME}`);
  });

  it("entfernt die Signatur, auch wenn nur sie dasteht", async () => {
    const { mail } = await open(WORK);
    mail.replaceSection(WORK, "");
    expect(mail.value()).toBe("");
  });

  it("lässt Geändertes und gleichen Text in einer Aufzählung stehen", async () => {
    const own = "<p>Dabei:</p><ul><li><p>Alex</p></li></ul><p>Alex!</p>";
    const { mail } = await open(own);
    mail.replaceSection(HOME, WORK);
    expect(mail.value()).toBe(own);
  });

  it("erkennt eine Signatur aus mehreren Absätzen nur als Ganzes und nimmt die unterste", async () => {
    const two = "<p>Viele Grüße</p><p>Alex</p>";
    const { mail } = await open(`${two}<p>Viele Grüße</p>${two}<p>Alex</p>`);
    mail.replaceSection(two, "<p>Neu</p>");
    expect(mail.value()).toBe(`${two}<p>Viele Grüße</p><p>Neu</p><p>Alex</p>`);
  });
});

describe("isAllowedLink", () => {
  it("lässt nur Web- und Mailadressen zu", () => {
    expect(isAllowedLink("https://example.org")).toBe(true);
    expect(isAllowedLink("mailto:anna@example.org")).toBe(true);
    expect(isAllowedLink("javascript:alert(1)")).toBe(false);
    expect(isAllowedLink("file:///etc/passwd")).toBe(false);
    expect(isAllowedLink("kein link")).toBe(false);
  });
});

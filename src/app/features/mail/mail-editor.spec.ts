import { render, screen } from "@testing-library/angular";
import type { Editor } from "@tiptap/core";

import { MailEditor, isAllowedLink } from "./mail-editor";
import type { PlacedSignature } from "./signature-mark";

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

describe("Signatur im Text", () => {
  const WORK = { id: "s-1", html: "<p>Alex Winter<br>Beispiel GmbH</p>" };
  const HOME = { id: "s-2", html: "<p>Alex</p>" };
  const LONG = { id: "s-3", html: "<p>Viele Grüße</p><p>Alex</p>" };
  const LIST = { id: "s-4", html: "<p>Alex</p><ul><li><p>Mo bis Do</p></li></ul>" };

  beforeEach(() => {
    // jsdom kennt keine Maße; der Editor fragt nach ihnen, wenn er zur Schreibmarke rollt.
    Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
    Element.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  });

  /** `placed` steht ab dem Absatz `index` in `value`. */
  async function open(value: string, placed: PlacedSignature | null = null, index = 1) {
    const { fixture } = await render(MailEditor, {
      inputs: {
        value,
        images: new Map(),
        signature: {
          placed: placed && { ...placed, index },
          changed: false,
          open: !placed,
          alone: false,
        },
      },
    });
    await fixture.whenStable();
    const text = screen.getByRole("textbox", { name: "Text der Mail" });
    const { editor } = text as HTMLElement & { editor: Editor };
    return { text, editor, mail: fixture.componentInstance };
  }

  /** Wo `text` im Dokument beginnt, das letzte Mal. */
  function positionOf(editor: Editor, text: string): number {
    let at = -1;
    editor.state.doc.descendants((node, pos) => {
      if (node.isText && node.text?.includes(text)) {
        at = pos + node.text.indexOf(text);
      }
    });
    return at;
  }

  const undo = () => screen.getByRole("button", { name: "Rückgängig" }).click();

  it("tauscht nur die Signatur und lässt Schreibmarke, Bild und P.S. stehen", async () => {
    const image = '<p>Plan: <img src="cid:a@x" alt="Skizze"></p>';
    const value = `<p>Hallo</p>${image}${WORK.html}<p>P.S. Bis bald</p>`;
    const { text, editor, mail } = await open(value, WORK, 2);
    const img = text.querySelector("img");
    editor.commands.setTextSelection(4);

    mail.setSignature(HOME);

    expect([...text.querySelectorAll("p")].map((p) => p.textContent)).toEqual([
      "Hallo",
      "Plan: ",
      "Alex",
      "P.S. Bis bald",
    ]);
    expect(mail.value()).toBe(editor.getHTML());
    expect(mail.signature()).toMatchObject({ placed: { id: "s-2", index: 2 }, alone: false });
    expect(text.querySelector("img")).toBe(img);
    expect(editor.state.selection.from).toBe(4);
    editor.commands.insertContent("!");
    expect(mail.value()).toMatch(/^<p>Hal!lo<\/p>/);
  });

  it("nimmt mit Strg+Z nur die Wahl zurück, samt dem, was als gewählt gilt", async () => {
    const { editor, mail } = await open(`<p></p>${WORK.html}`, WORK);
    editor.commands.insertContentAt(1, "Hallo");
    mail.setSignature(HOME);
    editor.commands.insertContentAt(6, " Anna");
    expect(mail.value()).toBe(`<p>Hallo Anna</p>${HOME.html}`);

    undo();
    expect(mail.value()).toBe(`<p>Hallo</p>${HOME.html}`);
    expect(mail.signature()?.placed?.id).toBe("s-2");
    undo();
    expect(mail.value()).toBe(`<p>Hallo</p>${WORK.html}`);
    expect(mail.signature()?.placed?.id).toBe("s-1");
    undo();
    expect(mail.value()).toBe(`<p></p>${WORK.html}`);
    expect(mail.signature()?.alone).toBe(true);
  });

  it("setzt ohne alte Signatur die neue ans Ende und nimmt auch das zurück", async () => {
    const { mail } = await open("<p>Hallo</p>");
    mail.setSignature(HOME);
    expect(mail.value()).toBe(`<p>Hallo</p>${HOME.html}`);
    undo();
    expect(mail.value()).toBe("<p>Hallo</p>");
    expect(mail.signature()).toMatchObject({ placed: null, changed: false, open: true });
  });

  it("entfernt die Signatur, auch wenn nur sie dasteht", async () => {
    const { mail } = await open(WORK.html, WORK, 0);
    mail.setSignature(null);
    expect(mail.value()).toBe("");
    expect(mail.signature()).toEqual({ placed: null, changed: false, open: false, alone: true });
    undo();
    expect(mail.value()).toBe(WORK.html);
    expect(mail.signature()?.placed?.id).toBe("s-1");
  });

  it("lässt gleichen eigenen Text stehen, darunter, darüber und in einer Aufzählung", async () => {
    const above = "<p>Alex</p><ul><li><p>Alex</p></li></ul>";
    const { mail } = await open(`${above}${HOME.html}<p>Alex</p>`, HOME, 2);
    mail.setSignature(WORK);
    expect(mail.value()).toBe(`${above}${WORK.html}<p>Alex</p>`);
  });

  it("nimmt nach dem Löschen der Signatur keinen gleichen eigenen Absatz für sie", async () => {
    const { editor, mail } = await open(`<p>Alex</p>${HOME.html}`, HOME);
    const at = positionOf(editor, "Alex");
    editor.commands.deleteRange({ from: at - 1, to: at + 5 });
    expect(mail.value()).toBe("<p>Alex</p>");
    expect(mail.signature()).toMatchObject({ placed: null, changed: false, open: false });
    mail.setSignature(null);
    expect(mail.value()).toBe("<p>Alex</p>");
    mail.setSignature(WORK);
    expect(mail.value()).toBe(`<p>Alex</p>${WORK.html}`);
  });

  it("hält in eine geleerte Signatur Getipptes für eigenen Text", async () => {
    const { editor, mail } = await open(`<p>Hallo</p>${HOME.html}`, HOME);
    const at = positionOf(editor, "Alex");
    editor.commands.deleteRange({ from: at, to: at + 4 });
    editor.commands.insertContentAt(at, "Alex");
    expect(mail.signature()?.placed).toBeNull();
    mail.setSignature(WORK);
    expect(mail.value()).toBe(`<p>Hallo</p><p>Alex</p>${WORK.html}`);
  });

  it("behält eine geänderte und setzt die neue ans Ende", async () => {
    const { editor, mail } = await open(`<p>Hallo</p>${LONG.html}<p>P.S.</p>`, LONG);
    editor.commands.insertContentAt(positionOf(editor, "Grüße"), "liebe ");
    const changed = "<p>Hallo</p><p>Viele liebe Grüße</p><p>Alex</p><p>P.S.</p>";
    expect(mail.signature()).toMatchObject({ placed: null, changed: true });

    mail.setSignature(null);
    expect(mail.value()).toBe(changed);
    expect(mail.signature()).toMatchObject({ placed: null, changed: false });
    mail.setSignature(HOME);
    expect(mail.value()).toBe(`${changed}${HOME.html}`);
    mail.setSignature(WORK);
    expect(mail.value()).toBe(`${changed}${WORK.html}`);
  });

  it("erkennt sie wieder, sobald jemand seine Änderung zurücknimmt", async () => {
    const { editor, mail } = await open(`<p></p>${HOME.html}`, HOME);
    const at = positionOf(editor, "Alex");
    editor.commands.insertContentAt(at, "x");
    expect(mail.signature()?.changed).toBe(true);
    editor.commands.deleteRange({ from: at, to: at + 1 });
    expect(mail.signature()?.placed?.id).toBe("s-2");
  });

  it.each([
    ["vor", 0, "<p></p>"],
    ["hinter", 4, ""],
  ])("bleibt unverändert, wenn jemand %s ihr Enter drückt", async (_where, offset, above) => {
    const { editor, mail } = await open(`<p>Hallo</p>${HOME.html}`, HOME);
    editor.chain().setTextSelection(positionOf(editor, "Alex") + offset).splitBlock().run();
    editor.commands.insertContentAt(editor.state.doc.content.size, "<p>P.S.</p>");
    mail.setSignature(WORK);
    expect(mail.value()).toMatch(new RegExp(`^<p>Hallo</p>${above}${WORK.html}<p>`));
    expect(mail.value()).not.toContain("<p>Alex</p>");
  });

  it("gilt auch mit einer Aufzählung am Ende als leer", async () => {
    const { editor, mail } = await open("");
    mail.setSignature(LIST);
    editor.commands.setTextSelection(1);
    expect(mail.signature()).toMatchObject({ placed: { id: "s-4", index: 1 }, alone: true });
    mail.setSignature(HOME);
    expect(mail.signature()).toMatchObject({ placed: { id: "s-2" }, alone: true });
    expect(mail.value()).not.toContain("Mo bis Do");
  });

  it("steht mit ihrem Zustand nicht im HTML und löst beim Öffnen keine Änderung aus", async () => {
    const value = `<p>Hallo</p>${LIST.html}`;
    const { editor, mail } = await open(value, LIST);
    expect(mail.value()).toBe(value);
    expect(editor.getHTML()).not.toMatch(/signature/i);
    expect(editor.can().undo()).toBe(false);
  });

  it.each([
    ["die längere von zweien", `<p>Hallo</p>${LONG.html}`, "s-3", 1],
    ["über leeren Zeilen", `<p>Hallo</p>${HOME.html}<p></p><p></p>`, "s-2", 1],
    ["nicht über einem P.S.", `<p>Hallo</p>${HOME.html}<p>P.S.</p>`, undefined, undefined],
    ["nicht mit Änderungen", "<p>Hallo</p><p>Alex!</p>", undefined, undefined],
  ])("findet sie am Ende eines Entwurfs: %s", async (_case, value, id, index) => {
    const { mail } = await open(value);
    mail.recognizeSignature([HOME, LONG, { id: "s-5", html: HOME.html }]);
    expect(mail.signature()?.placed?.id).toBe(id);
    expect(mail.signature()?.placed?.index).toBe(index);
    expect(mail.value()).toBe(value);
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

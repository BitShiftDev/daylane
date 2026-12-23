import { render, screen, waitFor } from "@testing-library/angular";

import { isInlineImage, pastedImageFile, takePastedImages } from "./inline-image";
import { MAX_INLINE_IMAGE_SIZE } from "./mail-api";
import { MailEditor } from "./mail-editor";

const PIXEL = "data:image/png;base64,iVBORw0KGgo=";
const png = (name = "image.png") => new File(["PNG"], name, { type: "image/png" });

describe("Bilder im Editor", () => {
  async function renderEditor(value: string, images: [string, string][] = []) {
    const added = vi.fn();
    const result = await render(MailEditor, {
      inputs: { value, images: new Map(images) },
      on: { imagesAdded: added },
    });
    await result.fixture.whenStable();
    const text = screen.getByRole("textbox", { name: "Text der Mail" });
    return { ...result, text, added, editor: result.fixture.componentInstance };
  }

  /** Einfügen, wie es der Browser meldet; jsdom kennt kein `ClipboardEvent` mit Inhalt. */
  function paste(target: HTMLElement, data: Record<string, string>, files: File[] = []): void {
    const event = new Event("paste", { bubbles: true, cancelable: true });
    Object.assign(event, {
      clipboardData: { files, items: [], types: Object.keys(data), getData: (t: string) => data[t] ?? "" },
    });
    target.dispatchEvent(event);
  }

  it("zeigt ein Bild, sobald seine Daten da sind, und behält im HTML den Verweis", async () => {
    const { text, editor, rerender } = await renderEditor('<p>Plan: <img src="cid:A@x" alt="Skizze"></p>');
    const img = text.querySelector("img")!;
    expect(img.alt).toBe("Skizze");
    expect(img.hasAttribute("src")).toBe(false);

    await rerender({ inputs: { images: new Map([["a@x", PIXEL]]) }, partialUpdate: true });
    await waitFor(() => expect(img.src).toBe(PIXEL));

    // jsdom kennt keine Maße; der Editor fragt nach ihnen, wenn er zur Schreibmarke rollt.
    Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
    Element.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
    editor.insertImage({ contentId: "b@x", alt: "", width: 300 });
    expect(editor.value()).toContain('src="cid:A@x"');
    expect(editor.value()).toMatch(/src="cid:b@x"[^>]*width="300"/);
    expect(editor.value()).not.toContain("data:");
  });

  it("meldet ein Bildschirmfoto aus der Zwischenablage", async () => {
    const { text, added } = await renderEditor("<p>Text</p>");
    const file = png();
    paste(text, {}, [file]);
    expect(added).toHaveBeenCalledWith([file]);
  });

  it("nimmt Text statt eines Bilds davon", async () => {
    const { text, added, editor } = await renderEditor("");
    paste(text, { "text/plain": "Zelle", "text/html": "<p>Zelle</p>" }, [png()]);
    expect(added).not.toHaveBeenCalled();
    expect(editor.value()).toContain("Zelle");
  });

  it("holt Bilder aus eingefügtem HTML und lässt solche aus dem Netz weg", async () => {
    const { text, added, editor } = await renderEditor("");
    paste(text, {
      "text/html": `<p>Neu<img src="${PIXEL}"><img src="https://x.test/p.gif"></p>`,
    });
    await waitFor(() => expect(added).toHaveBeenCalledTimes(1));
    expect(added.mock.calls[0][0][0]).toMatchObject({ name: "Bild.png", type: "image/png" });
    expect(editor.value()).toBe("<p>Neu</p>");
  });

  it("bietet Bilder nur an, wo es sie geben kann", async () => {
    const { rerender } = await renderEditor("");
    expect(screen.getByRole("button", { name: "Bild einfügen" })).toBeTruthy();
    await rerender({ inputs: { images: null } });
    expect(screen.queryByRole("button", { name: "Bild einfügen" })).toBeNull();
  });
});

describe("takePastedImages", () => {
  it("behält Bilder dieser Mail und nennt die aus der Zwischenablage", () => {
    const html = '<p><img src="cid:A@x"><img src="cid:fremd@x"><img src="blob:tauri://1"></p>';
    const taken = takePastedImages(html, new Map([["a@x", PIXEL]]));
    expect(taken.urls).toEqual(["blob:tauri://1"]);
    expect(taken.html).toBe('<p><img src="cid:A@x"></p>');
  });
});

describe("isInlineImage", () => {
  it("nimmt nur gängige Bildarten bis zur Höchstgröße", () => {
    expect(isInlineImage(png())).toBe(true);
    expect(isInlineImage(new File([""], "a.svg", { type: "image/svg+xml" }))).toBe(false);
    const large = png();
    Object.defineProperty(large, "size", { value: MAX_INLINE_IMAGE_SIZE + 1 });
    expect(isInlineImage(large)).toBe(false);
  });
});

describe("pastedImageFile", () => {
  it("gibt für kaputte Daten nichts zurück", async () => {
    expect(await pastedImageFile("data:image/png;base64,%%%")).toBeNull();
  });
});

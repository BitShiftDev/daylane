import { type Rgb, contrast, parseHex } from "../../shared/contrast";
import { darkenMail } from "./mail-dark";
import { over, parsePaint } from "./mail-dark-colors";
import { mailDocument } from "./mail-html";

const COLORS = { dark: true, bg: "#15111d", text: "#f0ecf7", accent: "#cbb8ff" };
const THEME = { bg: parseHex(COLORS.bg)!, text: parseHex(COLORS.text)! };

const PIXEL = "data:image/gif;base64,R0lGODlhAQABAAAAACw=";

/** Die Mail, wie sie im dunklen Design zu sehen ist. */
function darken(content: string) {
  const frame = document.body.appendChild(document.createElement("iframe"));
  const mail = mailDocument({ contentType: "html", content }, false, COLORS);
  expect(mail.toDarken).toBe(true);
  const doc = frame.contentDocument!;
  const parsed = new DOMParser().parseFromString(mail.html, "text/html");
  doc.replaceChild(doc.importNode(parsed.documentElement, true), doc.documentElement);
  darkenMail(doc, COLORS);

  const style = (selector: string) => doc.defaultView!.getComputedStyle(doc.querySelector(selector)!);
  /** Nächster deckender Hintergrund. */
  const ground = (selector: string): Rgb => {
    for (let e = doc.querySelector(selector); e; e = e.parentElement) {
      const paint = parsePaint(doc.defaultView!.getComputedStyle(e).backgroundColor);
      if (paint?.alpha === 1) {
        return paint.rgb;
      }
    }
    throw new Error("kein Grund");
  };
  return {
    doc,
    style,
    ground,
    ratio: (selector: string) => contrast(over(parsePaint(style(selector).color)!, ground(selector)), ground(selector)),
  };
}

describe("darkenMail", () => {
  afterEach(() => document.querySelectorAll("iframe").forEach((frame) => frame.remove()));

  it("macht eine schlichte Mail dunkel und lesbar", () => {
    const { ratio, ground, style } = darken(
      '<div id="text" style="color: #2a2a2a">Hallo</div><p style="color: #707070">Grau</p>' +
        '<a style="color: #1a56c4" href="https://example.org">Link</a>',
    );

    expect(ground("#text")).toEqual(THEME.bg);
    expect(style("#text").color).toBe("rgb(240, 236, 247)");
    for (const selector of ["#text", "p", "a"]) {
      expect(ratio(selector)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it.each([
    ["style", '<p style="color: #333333">x</p>'],
    ["style mit !important", '<p style="color: #333333 !important">x</p>'],
    ["Stylesheet", "<style>p { color: #333333 }</style><p>x</p>"],
    ["Stylesheet mit !important", "<style>body p { color: #333333 !important }</style><p>x</p>"],
    ["geerbt", '<div style="color: #333333"><p>x</p></div>'],
  ])("findet die Schriftfarbe aus: %s", (_, html) => {
    const { doc } = darken(html);

    expect(doc.querySelector("p")!.style.color).toBe("rgb(240, 236, 247)");
    expect(doc.querySelector("p")!.style.getPropertyPriority("color")).toBe("important");
  });

  it("macht den weißen Kasten eines Newsletters dunkel, sein farbiger Kopf bleibt", () => {
    const { doc, ground, style, ratio } = darken(
      '<div id="seite" style="background-color: #f4f4f4"><div id="kasten" style="background-color: #ffffff">' +
        '<div id="kopf" style="background-color: #1f6b3a; color: #ffffff"><b>Gartenpost</b></div>' +
        '<p style="color: #444444">Text</p></div></div>',
    );

    expect(ground("#kasten")).toEqual(THEME.bg);
    expect(ground("#seite")).not.toEqual(THEME.bg);
    expect(ratio("p")).toBeGreaterThanOrEqual(4.5);
    expect(doc.querySelector<HTMLElement>("#kopf")!.style.backgroundColor).toBe("rgb(31, 107, 58)");
    expect(style("#kopf").color).toBe("rgb(255, 255, 255)");
    expect(style("b").color).toBe("rgb(255, 255, 255)");
  });

  it("lässt schwarze Schrift auf einem kräftigen Knopf", () => {
    const { style, ratio } = darken('<p>Text <a style="background-color: #ff7a00; color: #000000">Kaufen</a></p>');

    expect(style("a").color).toBe("rgb(0, 0, 0)");
    expect(ratio("a")).toBeGreaterThan(4.5);
  });

  it("zeigt die versteckte Vorschauzeile nicht", () => {
    const { doc } = darken(
      '<div style="color: #ffffff">Vorschau <i>weiter</i></div>' +
        '<div style="color: #fff"><b style="background-color: #1f6b3a">Sichtbar</b></div>',
    );

    expect(doc.querySelector("div")!.style.color).toBe("transparent");
    expect(doc.querySelector("i")!.style.color).toBe("transparent");
    expect(doc.querySelector("b")!.style.color).toBe("rgb(255, 255, 255)");
  });

  it("versteckt keine Schrift, die über einem Bild liegen kann", () => {
    const { doc } = darken('<div style="position: absolute; color: #ffffff">Auf dem Bild</div>');

    expect(doc.querySelector("div")!.style.color).toBe("rgb(255, 255, 255)");
  });

  it("verrechnet halb durchsichtige Farben mit dem Grund", () => {
    const { ratio, ground } = darken(
      '<div style="background-color: rgba(0, 0, 0, 0.05)"><p style="color: rgba(0, 0, 0, 0.6)">x</p></div>',
    );

    expect(contrast(ground("p"), THEME.bg)).toBeLessThan(1.3);
    expect(ratio("p")).toBeGreaterThanOrEqual(4.5);
  });

  it("lässt Schrift über einem Bild, und darunter bleibt es hell", () => {
    const { doc } = darken(
      `<div style="background-image: url(${PIXEL})"><p style="color: #222222">x</p></div>`,
    );

    expect(doc.querySelector("div")!.style.backgroundColor).toBe("rgb(255, 255, 255)");
    expect(doc.querySelector("p")!.style.color).toBe("rgb(34, 34, 34)");
  });

  it("nimmt bei einem blockierten Bild die Farbe darunter", () => {
    const { ratio, ground } = darken(
      '<div style="background-color: #eeeeee; background-image: url(https://cdn.example/a.png)">' +
        '<p style="color: #222222">x</p></div>',
    );

    expect(contrast(ground("p"), THEME.text)).toBeGreaterThan(10);
    expect(ratio("p")).toBeGreaterThanOrEqual(4.5);
  });

  it("dämpft helle Rahmen", () => {
    const { doc } = darken('<div style="border: 1px solid #dddddd">x</div>');
    const line = parsePaint(doc.querySelector("div")!.style.borderTopColor)!.rgb;

    expect(contrast(line, THEME.bg)).toBeGreaterThan(1.1);
    expect(contrast(line, THEME.bg)).toBeLessThan(2);
  });

  it("lässt Bilder und den Aufbau, wie sie sind", () => {
    const { doc } = darken(`<p style="color: #333"><img src="${PIXEL}" alt="Logo" width="20"></p>`);

    expect(doc.querySelector("img")!.getAttribute("src")).toBe(PIXEL);
    expect(doc.querySelector("img")!.style.filter).toBe("");
    expect(doc.querySelectorAll("body *")).toHaveLength(2);
  });
});

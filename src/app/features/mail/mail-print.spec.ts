import { detail, message } from "../../testing/mock-commands";
import { mailDocument } from "./mail-html";
import { printDocument, printName, type PrintableMail } from "./mail-print";

function print(overrides: Partial<PrintableMail> = {}): Document {
  const html = printDocument({
    message: message(),
    detail: detail(),
    images: new Map(),
    allowRemote: false,
    attachments: [],
    ...overrides,
  });
  return new DOMParser().parseFromString(html, "text/html");
}

/** Zeilen im Kopf, etwa `{ Von: "Anna Berger <…>" }`. */
const head = (doc: Document) =>
  Object.fromEntries(
    [...doc.querySelectorAll(".head tr")].map((row) => [
      row.querySelector("th")!.textContent,
      row.querySelector("td")!.textContent,
    ]),
  );
const mail = (doc: Document) => doc.querySelector<HTMLTemplateElement>(".mail > template")!;
const body = (content: string, contentType: "html" | "text" = "html") =>
  detail({ body: { contentType, content } });

describe("printDocument", () => {
  it("stellt Betreff, Absender, Empfänger und Anhänge vor den Text", () => {
    const doc = print({
      detail: detail({ ccRecipients: [{ name: null, address: "ben.hoff@example.org" }] }),
      attachments: ["Rechnung.pdf", "Lieferschein.pdf"],
    });

    expect(doc.title).toBe("Abstimmung Projektplan Q1");
    expect(doc.querySelector("h1")!.textContent).toBe("Abstimmung Projektplan Q1");
    expect(head(doc)).toMatchObject({
      Von: "Anna Berger <anna.berger@example.org>",
      An: "Alex Neumann <alex.neumann@example.org>",
      Cc: "ben.hoff@example.org",
      Anhänge: "Rechnung.pdf, Lieferschein.pdf",
    });
    expect(head(doc)["Datum"]).toContain("2026");
    expect(mail(doc).content.textContent).toContain("Hallo zusammen");
  });

  it("lässt leere Zeilen weg und sagt, wenn Namen von Anhängen fehlen", () => {
    expect(Object.keys(head(print()))).toEqual(["Von", "An", "Datum"]);
    expect(head(print({ attachments: null }))["Anhänge"]).toContain("nicht geladen");
  });

  it("maskiert Kopfzeilen und bereinigt den Text", () => {
    const doc = print({
      message: message({ subject: "<img src=x onerror=alert(1)>", fromName: "<b>Bank</b>" }),
      detail: body('<p onclick="x()">Text</p><script>x()</script></template></div><h1>Fremd</h1>'),
    });

    expect(doc.querySelectorAll("script, img, b")).toHaveLength(0);
    expect(doc.querySelector("h1")!.textContent).toBe("<img src=x onerror=alert(1)>");
    expect(mail(doc).innerHTML).not.toMatch(/onclick|<script/);
    // Die Mail kann ihren Behälter nicht vorzeitig schließen.
    expect(doc.querySelectorAll("h1")).toHaveLength(1);
    expect(mail(doc).content.querySelector("h1")!.textContent).toBe("Fremd");
  });

  it("hält Stile der Mail aus dem Kopf heraus", () => {
    const doc = print({ detail: body("<style>h1 { display: none }</style><p>Text</p>") });
    const outside = [...doc.querySelectorAll("style")].map((s) => s.textContent).join();
    expect(outside).not.toContain("display: none");
    expect(mail(doc).innerHTML).toContain("display: none");
  });

  it("druckt Mails mit eigenem dunklen Stil in ihrer hellen Fassung", () => {
    const doc = print({
      detail: body(
        "<style>p { color: #222222 } @media (prefers-color-scheme: dark) { p { color: #ffffff } }</style><p>Text</p>",
      ),
    });

    expect(mail(doc).innerHTML).toContain("p { color: #222222 }");
    expect(mail(doc).innerHTML).not.toContain("prefers-color-scheme");
  });

  it("druckt externe Bilder nur, wenn sie freigegeben sind", () => {
    const remote = body('<img src="https://example.org/pixel.png">');
    const csp = (doc: Document) =>
      doc.querySelector("meta[http-equiv]")!.getAttribute("content");

    const blocked = print({ detail: remote });
    expect(mail(blocked).innerHTML).not.toContain("example.org");
    expect(csp(blocked)).toContain("img-src data:;");
    const allowed = print({ detail: remote, allowRemote: true });
    expect(mail(allowed).innerHTML).toContain("https://example.org/pixel.png");
    expect(csp(allowed)).toContain("img-src data: https:");
  });

  it("passt feste Breiten an das Blatt an, schmale bleiben", () => {
    const doc = print({
      detail: body(
        '<table width="1200"><tr><td style="width: 900px; min-width: 800px">A</td></tr></table>' +
          '<table width="600"><tr><td width="50%">B</td></tr></table>',
      ),
    });
    const [wide, narrow] = mail(doc).content.querySelectorAll("table");
    expect(wide.hasAttribute("width")).toBe(false);
    expect(wide.style.width).toBe("100%");
    expect(wide.querySelector("td")!.style.width).toBe("auto");
    expect(wide.querySelector("td")!.style.minWidth).toMatch(/^0/);
    expect(narrow.getAttribute("width")).toBe("600");
    expect(narrow.querySelector("td")!.getAttribute("width")).toBe("50%");
  });

  it("druckt die Farben der Mail, auch wenn sie am Bildschirm dunkel steht", () => {
    const html = '<p style="color: #222222; background-color: #ffffff">Text</p>';
    const shown = mailDocument(
      { contentType: "html", content: html },
      false,
      { dark: true, bg: "#15111d", text: "#f0ecf7", accent: "#cbb8ff" },
    );
    expect(shown.toDarken).toBe(true);

    expect(mail(print({ detail: body(html) })).innerHTML).toContain(html);
  });

  it("erhält bei reinem Text die Zeilen", () => {
    const doc = print({ detail: body("Zeile 1\nZeile <2>", "text") });
    expect(mail(doc).content.querySelector("pre")!.textContent).toBe("Zeile 1\nZeile <2>");
  });
});

describe("printName", () => {
  it("beginnt mit dem Tag in Ortszeit", () => {
    const receivedAt = new Date(2026, 11, 8, 0, 30).toISOString();
    expect(printName(message({ subject: "Rechnung Dezember", receivedAt }))).toBe(
      "2026-12-08 Rechnung Dezember",
    );
    expect(printName(message({ subject: " ", receivedAt: null }))).toBe("Mail");
  });
});

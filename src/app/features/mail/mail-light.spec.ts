import { lightCss } from "./mail-light";

describe("lightCss", () => {
  it.each([
    ["dunkel gilt nie", "@media (prefers-color-scheme: dark) { p { color: #fff } }", "@media (min-width: 1000000px) { p { color: #fff } }"],
    ["hell gilt immer", "@media (prefers-color-scheme: light) { p { color: #222 } }", "@media (min-width: 0) { p { color: #222 } }"],
    ["Schreibweise und Abstände", "@MEDIA ( Prefers-Color-Scheme :DARK ){}", "@MEDIA (min-width: 1000000px){}"],
    [
      "mit weiteren Bedingungen",
      "@media screen and (prefers-color-scheme:dark) and (max-width: 600px) {}",
      "@media screen and (min-width: 1000000px) and (max-width: 600px) {}",
    ],
    ["verneint", "@media not all and (prefers-color-scheme: light) {}", "@media not all and (min-width: 0) {}"],
    [
      "in einer Liste",
      "@media (prefers-color-scheme: dark), (max-width: 600px) {}",
      "@media (min-width: 1000000px), (max-width: 600px) {}",
    ],
    ["allein, wie im Attribut `media`", "(prefers-color-scheme: dark)", "(min-width: 1000000px)"],
  ])("legt die Abfrage des Farbschemas fest: %s", (_, css, expected) => {
    expect(lightCss(css)).toBe(expected);
  });

  it.each([
    ["einfach", "color: light-dark(#222, #fff); margin: 0", "color: #222; margin: 0"],
    ["mit Funktionen", "color: light-dark(rgb(1, 2, 3), rgb(4, 5, 6))", "color: rgb(1, 2, 3)"],
    ["in einer Funktion", "color: color-mix(in srgb, light-dark(red, blue) 50%, white)", "color: color-mix(in srgb, red 50%, white)"],
    ["verschachtelt", "color: light-dark(light-dark(#111, #222), light-dark(#333, #444)); top: 0", "color: #111; top: 0"],
    ["am Ende offen", "color: light-dark(#222, #fff", "color: #222"],
    ["Komma in Zeichenketten", `background: light-dark(url("a,b)"), url('c,d)')); top: 0`, `background: url("a,b)"); top: 0`],
    ["Komma in Adressen", "background: light-dark(url(data:a,b), url(data:c,d)); top: 0", "background: url(data:a,b); top: 0"],
  ])("nimmt von light-dark() die helle Farbe: %s", (_, css, expected) => {
    expect(lightCss(css)).toBe(expected);
  });

  it("nimmt color-scheme die Wirkung", () => {
    expect(lightCss(":root { color-scheme: light dark }")).toBe(":root { --mail-color-scheme: light dark }");
    expect(lightCss("COLOR-SCHEME:dark")).toBe("--mail-color-scheme:dark");
  });

  it.each([
    "@media only screen and (max-width: 600px) { .box { width: 100% !important } }",
    "@media print { a { color: inherit } }",
    "@media (prefers-reduced-motion: reduce) { * { animation: none } }",
    ":root { --color-scheme: dark; --light-dark: 1 } .light-dark { color: #222 }",
    '/* color-scheme: dark, light-dark(a, b) */ p::after { content: "light-dark(a, b) \\" color-scheme: dark" }',
    "p { background: url(https://example.org/light-dark(a,b.png) }",
    ".sm\\:light { color: rgba(0, 0, 0, 0.5) }",
    "p { color: red) } /* offen",
  ])("lässt alles andere stehen: %s", (css) => {
    expect(lightCss(css)).toBe(css);
  });

  it("braucht für absichtlich kaputtes CSS nur einen Durchgang", () => {
    const start = performance.now();
    for (const part of ["light-dark(", "light-dark(a,", "/*", "(", '"\\', "url(", "(prefers-color-scheme"]) {
      lightCss(part.repeat(100_000));
    }
    expect(performance.now() - start).toBeLessThan(2000);
  });
});

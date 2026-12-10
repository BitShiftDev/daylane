import { render, screen } from "@testing-library/angular";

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

describe("isAllowedLink", () => {
  it("lässt nur Web- und Mailadressen zu", () => {
    expect(isAllowedLink("https://example.org")).toBe(true);
    expect(isAllowedLink("mailto:anna@example.org")).toBe(true);
    expect(isAllowedLink("javascript:alert(1)")).toBe(false);
    expect(isAllowedLink("file:///etc/passwd")).toBe(false);
    expect(isAllowedLink("kein link")).toBe(false);
  });
});

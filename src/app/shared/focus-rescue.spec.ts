import { Component, ElementRef, signal, viewChild } from "@angular/core";
import { render, screen } from "@testing-library/angular";

import { rescueFocus } from "./focus-rescue";

@Component({
  template: `
    <h2 #heading tabindex="-1">Liste</h2>
    <button type="button">Draußen</button>
    @if (open()) {
      <button type="button" (click)="open.set(false)">Schließen</button>
    }
  `,
})
class Host {
  readonly open = signal(true);
  readonly restored = signal(0);
  private readonly heading = viewChild.required<ElementRef<HTMLElement>>("heading");

  constructor() {
    rescueFocus(
      () => this.open(),
      () => {
        this.restored.update((n) => n + 1);
        this.heading().nativeElement.focus();
      },
    );
  }
}

describe("rescueFocus", () => {
  it("fängt den Fokus ein, wenn sein Element verschwindet", async () => {
    const { fixture } = await render(Host);
    const close = screen.getByRole("button", { name: "Schließen" });

    close.focus();
    close.click();
    await fixture.whenStable();

    expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Liste" }));
  });

  it("lässt einen Fokus anderswo stehen und greift beim ersten Rendern nicht ein", async () => {
    const { fixture } = await render(Host);
    expect(fixture.componentInstance.restored()).toBe(0);

    const outside = screen.getByRole("button", { name: "Draußen" });
    outside.focus();
    fixture.componentInstance.open.set(false);
    await fixture.whenStable();

    expect(document.activeElement).toBe(outside);
    expect(fixture.componentInstance.restored()).toBe(0);
  });
});

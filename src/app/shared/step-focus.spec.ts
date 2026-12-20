import { Component, signal } from "@angular/core";
import { render, screen } from "@testing-library/angular";

import { StepFocus } from "./step-focus";

@Component({
  imports: [StepFocus],
  template: `
    <button type="button" [disabled]="asking()" (click)="asking.set(true)">Löschen</button>
    @if (asking()) {
      <div dlStep role="group" aria-label="Löschen bestätigen">
        <p>Wirklich löschen?</p>
        <button type="button" (click)="asking.set(false)">Ja, löschen</button>
        <button type="button" (click)="asking.set(false)">Abbrechen</button>
      </div>
    }
    @if (commenting()) {
      <form dlStep aria-label="Antwort">
        <button type="button">Hilfe</button>
        <textarea dlStepFocus aria-label="Kommentar"></textarea>
      </form>
    }
  `,
})
class Host {
  readonly asking = signal(false);
  readonly commenting = signal(false);
}

describe("StepFocus", () => {
  it("setzt den Fokus in die Rückfrage und danach zurück auf den Auslöser", async () => {
    const { fixture } = await render(Host);
    const trigger = screen.getByRole("button", { name: "Löschen" });

    trigger.focus();
    trigger.click();
    await fixture.whenStable();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Ja, löschen" }));

    screen.getByRole("button", { name: "Abbrechen" }).click();
    await fixture.whenStable();
    expect(document.activeElement).toBe(trigger);
  });

  it("bevorzugt das Element mit dlStepFocus", async () => {
    const { fixture } = await render(Host);

    fixture.componentInstance.commenting.set(true);
    await fixture.whenStable();

    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Kommentar" }));
  });
});

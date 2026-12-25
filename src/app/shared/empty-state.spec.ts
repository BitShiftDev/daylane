import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { EmptyState } from "./empty-state";
import { MascotSwitch } from "./mascot";

describe("EmptyState", () => {
  it("zeigt Dayli statt des Symbols, wenn eine Pose angegeben ist", async () => {
    const { container, rerender } = await render(EmptyState, {
      inputs: { view: { icon: "search", pose: "staunt", title: "Keine Treffer" } },
    });
    expect(container.querySelector("img")!.getAttribute("src")).toBe(
      "assets/mascot/dayli-staunt.svg",
    );
    expect(container.querySelector("dl-icon")).toBeNull();

    await rerender({
      inputs: { view: { icon: "check", pose: "freude", variant: "large", title: "Alles erledigt" } },
    });
    expect(container.querySelector("img")!.getAttribute("src")).toBe(
      "assets/mascot/dayli-gross-freude-animiert.svg",
    );

    await rerender({ inputs: { view: { icon: "search", title: "Keine Treffer" } } });
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("dl-icon")).not.toBeNull();
    expect(screen.getByText("Keine Treffer")).toBeTruthy();
  });

  it("zeigt ohne Dayli das Symbol, im Aufbau eines kleinen Bildes", async () => {
    const { container, fixture } = await render(EmptyState, {
      inputs: { view: { icon: "check", pose: "freude", variant: "large", title: "Alles erledigt" } },
    });
    const host: HTMLElement = fixture.nativeElement;
    expect(host.classList).toContain("large");

    TestBed.inject(MascotSwitch).shown.set(false);
    await fixture.whenStable();
    expect(container.querySelector("img")).toBeNull();
    expect(container.querySelector("dl-icon")).not.toBeNull();
    expect(host.classList).not.toContain("large");
    expect(screen.getByText("Alles erledigt")).toBeTruthy();
  });
});

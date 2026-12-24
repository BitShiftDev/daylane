import { inputBinding } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import { EmptyState, EmptyView } from "./empty-state";
import { Mascot } from "./mascot";
import { ReducedMotion } from "./reduced-motion";

const VIEW: EmptyView = { icon: "search", title: "Keine Treffer" };

describe("Mascot", () => {
  function image(container: Element): HTMLImageElement {
    return container.querySelector("img")!;
  }

  it("zeigt eine Pose mit Schleife bewegt und in ganzen Vielfachen des Rasters", async () => {
    const { container } = await render(`<img dlMascot="freude" />`, { imports: [Mascot] });

    expect(image(container).getAttribute("src")).toBe("assets/mascot/dayli-freude-animiert.svg");
    expect(image(container).width).toBe(60);
    expect(image(container).height).toBe(46);
    expect(image(container).alt).toBe("");
  });

  it("steht still, wo die Stelle oder das System keine Bewegung will", async () => {
    const still = await render(`<img dlMascot="denkt" [animate]="false" />`, { imports: [Mascot] });
    expect(image(still.container).getAttribute("src")).toBe("assets/mascot/dayli-denkt.svg");

    TestBed.resetTestingModule();
    const calm = await render(`<img dlMascot="winkt" variant="large" />`, {
      imports: [Mascot],
      providers: [{ provide: ReducedMotion, useValue: { active: () => true } }],
    });
    expect(image(calm.container).getAttribute("src")).toBe("assets/mascot/dayli-gross-winkt.svg");
    expect(image(calm.container).width).toBe(96);
  });
});

describe("EmptyState", () => {
  it("zeigt Dayli nur, wo die Ansicht eine Pose nennt; das Symbol bleibt als Ersatz", async () => {
    const { container } = await render(EmptyState, { bindings: [inputBinding("view", () => VIEW)] });
    expect(screen.getByText("Keine Treffer")).toBeTruthy();
    expect(container.querySelector("img")).toBeNull();

    TestBed.resetTestingModule();
    const posed = await render(EmptyState, {
      bindings: [inputBinding("view", () => ({ ...VIEW, pose: "staunt" as const }))],
    });
    expect(posed.container.querySelector("img")?.getAttribute("src")).toContain("dayli-staunt");
    expect(posed.container.querySelector("dl-icon")).not.toBeNull();
  });
});

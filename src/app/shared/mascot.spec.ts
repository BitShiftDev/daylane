import { TestBed } from "@angular/core/testing";
import { render } from "@testing-library/angular";

import { Mascot } from "./mascot";
import { ReducedMotion } from "./reduced-motion";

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

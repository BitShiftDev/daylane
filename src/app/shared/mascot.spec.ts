import { TestBed } from "@angular/core/testing";
import { render } from "@testing-library/angular";

import { MASCOT_MOTION_MS, Mascot, MascotPose } from "./mascot";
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

  describe("mit der Zeit", () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it("kommt zur Ruhe und bewegt sich bei einer neuen Pose wieder", async () => {
      const { container, fixture, rerender } = await render(`<img [dlMascot]="pose" />`, {
        imports: [Mascot],
        componentProperties: { pose: "freude" as MascotPose },
      });
      const src = () => image(container).getAttribute("src");
      expect(src()).toBe("assets/mascot/dayli-freude-animiert.svg");

      await vi.advanceTimersByTimeAsync(MASCOT_MOTION_MS);
      fixture.detectChanges();
      expect(src()).toBe("assets/mascot/dayli-freude.svg");

      await rerender({ componentProperties: { pose: "schlaeft" as MascotPose } });
      expect(src()).toBe("assets/mascot/dayli-schlaeft-animiert.svg");
    });

    it("denkt, solange sie zu sehen ist", async () => {
      const { container } = await render(`<img dlMascot="denkt" />`, { imports: [Mascot] });
      await vi.advanceTimersByTimeAsync(MASCOT_MOTION_MS * 3);
      expect(image(container).getAttribute("src")).toBe("assets/mascot/dayli-denkt-animiert.svg");
    });
  });
});

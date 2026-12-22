import { TestBed } from "@angular/core/testing";

import { Clock } from "./clock";

describe("Clock", () => {
  beforeEach(() => vi.useFakeTimers({ now: new Date(2026, 11, 22, 23, 58, 30) }));
  afterEach(() => vi.useRealTimers());

  it("rückt zur vollen Minute weiter, auch über Mitternacht", () => {
    const clock = TestBed.inject(Clock);
    expect(clock.now().getMinutes()).toBe(58);

    vi.advanceTimersByTime(29_999);
    expect(clock.now().getMinutes()).toBe(58);
    vi.advanceTimersByTime(1);
    expect(clock.now().getMinutes()).toBe(59);

    vi.advanceTimersByTime(60_000);
    expect(clock.now().getDate()).toBe(23);
  });

  it("hört mit der App auf", () => {
    TestBed.inject(Clock);
    TestBed.resetTestingModule();
    expect(vi.getTimerCount()).toBe(0);
  });
});

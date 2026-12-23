import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { ACCOUNT, MockCommands, pendingChange, signedIn } from "../../testing/mock-commands";
import { PendingChanges } from "./pending-changes";

describe("PendingChanges", () => {
  let commands: MockCommands;
  const settled = vi.fn();

  beforeEach(() => {
    settled.mockClear();
    commands = new MockCommands().returns("pending_changes", [
      pendingChange({ id: "a", status: "failed" }),
      pendingChange({ id: "b", status: "queued", attempts: 2 }),
      pendingChange({ id: "c", status: "queued", attempts: 0 }),
    ]);
  });

  afterEach(() => commands.clear());

  async function create(): Promise<PendingChanges> {
    await signedIn();
    const changes = TestBed.runInInjectionContext(() => new PendingChanges("contacts", settled));
    await TestBed.inject(ApplicationRef).whenStable();
    return changes;
  }

  it("fragt nach seinem Bereich und trennt Abgelehntes von Wartendem", async () => {
    const changes = await create();

    expect(commands.calls.filter((c) => c.cmd === "pending_changes")).toEqual([
      { cmd: "pending_changes", accountId: ACCOUNT.id, args: { area: "contacts" } },
    ]);
    expect(changes.failed().map((c) => c.id)).toEqual(["a"]);
    // Was noch nie versucht wurde, geht gleich raus und zählt nicht.
    expect(changes.deferred()).toBe(1);
  });

  it("merkt sich, woran das Verwerfen scheiterte, und liest trotzdem neu", async () => {
    commands.fails("discard_pending_change", { kind: "network", message: "noch nicht verworfen" });
    const changes = await create();

    await changes.discard(changes.failed()[0]);
    await TestBed.inject(ApplicationRef).whenStable();

    expect(changes.errors.shown()?.message).toBe("noch nicht verworfen");
    expect(settled).toHaveBeenCalledOnce();
    expect(commands.count("pending_changes")).toBe(2);
  });
});

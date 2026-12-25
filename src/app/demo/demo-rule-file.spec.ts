import { inEnglish } from "../testing/language";
import { exportRules } from "./demo-rule-file";

describe("Sicherung der Regeln in der Demo", () => {
  beforeEach(() => {
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockReturnValue();
    vi.stubGlobal("URL", { createObjectURL: () => "blob:demo", revokeObjectURL: () => undefined });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("heißt wie die aus dem Kern", () => {
    expect(exportRules([], []).name).toBe("Daylane-Regeln.json");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("hat einen englischen Namen", () => {
      expect(exportRules([], []).name).toBe("Daylane rules.json");
    });
  });
});

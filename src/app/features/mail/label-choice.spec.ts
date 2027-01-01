import { changeOf, matchingRows, nextState, statesOf } from "./label-choice";
import type { MailLabel } from "./mail-label-store";

const named = (id: string, name: string): MailLabel =>
  ({ id, name, shortName: name.split("/").at(-1), background: "", color: "" }) as MailLabel;
const LABELS = [named("1", "Ärzte"), named("2", "Verein"), named("3", "Verein/Chor")];

describe("Auswahl der Labels", () => {
  it("unterscheidet alle, manche und keine", () => {
    const states = statesOf([["1", "2"], ["2"], ["2", "3"]]);
    expect([...states]).toEqual([
      ["1", "some"],
      ["2", "all"],
      ["3", "some"],
    ]);
    expect(statesOf([])).toEqual(new Map());
  });

  it("führt über die Klicks wieder zum Anfang, auch bei „manche“", () => {
    const clicks = (before: "all" | "some" | "none") => {
      const first = nextState(before, before);
      const second = nextState(first, before);
      return [first, second, nextState(second, before)];
    };
    expect(clicks("some")).toEqual(["all", "none", "some"]);
    expect(clicks("none")).toEqual(["all", "none", "all"]);
    expect(clicks("all")).toEqual(["none", "all", "none"]);
  });

  it("nennt nur, was sich ändert und was es noch gibt", () => {
    const before = statesOf([["1", "2"], ["2"]]);
    const choice = new Map([
      ["1", "all"],
      ["2", "all"],
      ["3", "none"],
      ["weg", "all"],
    ] as const);
    expect(changeOf(before, choice, LABELS)).toEqual({ add: ["1"], remove: [] });
    expect(changeOf(before, new Map([["1", "none"]]), LABELS)).toEqual({ add: [], remove: ["1"] });
    expect(changeOf(before, new Map(), LABELS)).toEqual({ add: [], remove: [] });
  });

  it("findet über den ganzen Namen, ohne auf Akzente zu achten", () => {
    const found = (query: string) => matchingRows(LABELS, query).map((r) => [r.name, r.depth]);
    expect(found("")).toEqual([
      ["Ärzte", 0],
      ["Verein", 0],
      ["Chor", 1],
    ]);
    expect(found(" arzt ")).toEqual([["Ärzte", 0]]);
    expect(found("verein")).toEqual([
      ["Verein", 0],
      ["Verein/Chor", 0],
    ]);
    expect(found("xyz")).toEqual([]);
  });
});

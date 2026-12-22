import { FinderItem, matching } from "./finder-items";

const item = (title: string, also?: string): FinderItem => ({
  id: title,
  icon: "folder",
  title,
  also,
  run: () => undefined,
});
const ITEMS = [item("Gelöschte Elemente"), item("Neue Mail", "schreiben"), item("Projekte Köln")];
const titles = (query: string, limit = 9) => matching(ITEMS, query, limit).map((i) => i.title);

describe("matching", () => {
  it("findet Wortanfänge ohne Rücksicht auf Akzente und Reihenfolge", () => {
    expect(titles("geloschte")).toEqual(["Gelöschte Elemente"]);
    expect(titles("kol proj")).toEqual(["Projekte Köln"]);
    expect(titles("schreib")).toEqual(["Neue Mail"]);
    expect(titles("lemente")).toEqual([]);
  });

  it("zeigt ohne Eingabe alles bis zur Grenze", () => {
    expect(titles("")).toHaveLength(3);
    expect(titles("", 2)).toHaveLength(2);
  });
});

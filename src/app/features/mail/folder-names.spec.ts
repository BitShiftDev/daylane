import { inEnglish } from "../../testing/language";
import { folder } from "../../testing/mock-commands";
import { trashName } from "./folder-names";

const GERMAN = folder({ id: "a", name: "Gelöschte Elemente", role: "deleteditems" });
const ENGLISH = folder({ id: "b", name: "Deleted Items", role: "deleteditems" });

describe("trashName", () => {
  it("nennt den Ordner, wie er in der Ordnerliste heißt", () => {
    expect(trashName([folder(), GERMAN])).toBe("„Gelöschte Elemente“");
    expect(trashName([ENGLISH])).toBe("„Deleted Items“");
  });

  it("nennt bei mehreren Konten jeden Namen einmal", () => {
    expect(trashName([GERMAN, { ...GERMAN, id: "c" }])).toBe("„Gelöschte Elemente“");
    expect(trashName([GERMAN, ENGLISH, GERMAN])).toBe("„Gelöschte Elemente“ und „Deleted Items“");
  });

  it("nimmt vor dem ersten Abgleich den Namen von Microsoft", () => {
    expect(trashName([])).toBe("„Gelöschte Elemente“");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("bleibt beim Namen aus der Ordnerliste", () => {
      expect(trashName([GERMAN])).toBe("“Gelöschte Elemente”");
      expect(trashName([GERMAN, ENGLISH])).toBe("“Gelöschte Elemente” and “Deleted Items”");
      expect(trashName([])).toBe("“Deleted Items”");
    });
  });
});

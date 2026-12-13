import { RecipientSuggestion, mergeSuggestions } from "./suggestions-api";

function suggestion(address: string, source: RecipientSuggestion["source"]): RecipientSuggestion {
  return { name: null, address, source };
}

describe("mergeSuggestions", () => {
  it("stellt lokale Vorschläge vor die des Anbieters, ohne Doppelte und ohne Vorhandene", () => {
    const merged = mergeSuggestions(
      [suggestion("anna@example.org", "contact"), suggestion("andi@example.org", "recent")],
      [
        suggestion("ANNA@example.org", "directory"),
        suggestion("anke@example.org", "directory"),
        suggestion("antje@example.org", "directory"),
      ],
      new Set(["andi@example.org"]),
      3,
    );
    expect(merged.map((s) => [s.address, s.source])).toEqual([
      ["anna@example.org", "contact"],
      ["anke@example.org", "directory"],
      ["antje@example.org", "directory"],
    ]);
  });
});

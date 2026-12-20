import { folder } from "../../testing/mock-commands";
import { EMPTY_FOLDER, NO_SEARCH_HITS, emptyListView } from "./mail-empty";

describe("emptyListView", () => {
  it("nennt den Ordner nach seiner Rolle", () => {
    expect(emptyListView(folder({ role: "inbox" }), false).title).toBe("Keine Mails im Posteingang");
    expect(emptyListView(folder({ role: "drafts" }), false).icon).toBe("draft");
  });

  it("zeigt für eigene Ordner einen allgemeinen Satz", () => {
    expect(emptyListView(folder({ role: null }), false)).toBe(EMPTY_FOLDER);
    expect(emptyListView(null, false)).toBe(EMPTY_FOLDER);
  });

  it("meldet bei der Suche keine Treffer, egal in welchem Ordner", () => {
    expect(emptyListView(folder({ role: "inbox" }), true)).toBe(NO_SEARCH_HITS);
  });
});

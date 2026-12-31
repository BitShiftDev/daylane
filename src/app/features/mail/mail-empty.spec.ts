import { folder } from "../../testing/mock-commands";
import {
  EMPTY_FOLDER,
  EmptyMailState,
  NO_SEARCH_HITS,
  emptyListView,
  noMailSelected,
} from "./mail-empty";

const INBOX: EmptyMailState = {
  folder: folder({ role: "inbox" }),
  search: null,
  listState: "known",
};

describe("emptyListView", () => {
  it("nennt den Ordner nach seiner Rolle", () => {
    expect(emptyListView(INBOX)).toMatchObject({
      title: "Keine Mails im Posteingang",
      pose: "freude",
    });
    expect(emptyListView({ ...INBOX, folder: folder({ role: "drafts" }) }).icon).toBe("draft");
  });

  it("zeigt für eigene Ordner einen allgemeinen Satz", () => {
    expect(emptyListView({ ...INBOX, folder: folder({ role: null }) })).toBe(EMPTY_FOLDER);
    expect(emptyListView({ ...INBOX, folder: null })).toBe(EMPTY_FOLDER);
  });

  it("meldet einen leeren Posteingang erst nach dem Abruf", () => {
    expect(emptyListView({ ...INBOX, listState: "loading" })).toMatchObject({
      title: "Mails werden abgerufen …",
      pose: "denkt",
    });
  });

  it("freut sich nicht, wenn der Abruf nicht geklappt hat", () => {
    expect(emptyListView({ ...INBOX, listState: "unsure" })).toMatchObject({
      title: "Keine Mails im Posteingang",
      pose: "schaut",
    });
  });

  it("meldet bei der Suche keine Treffer, egal in welchem Ordner", () => {
    expect(emptyListView({ ...INBOX, search: { done: true }, listState: "loading" })).toBe(
      NO_SEARCH_HITS,
    );
  });

  it("wartet mit „Keine Treffer“ auf die Suche beim Anbieter", () => {
    expect(emptyListView({ ...INBOX, search: { done: false } })).toMatchObject({
      title: "Noch keine Treffer",
      pose: "denkt",
    });
  });
});

describe("noMailSelected", () => {
  it("überlässt Dayli der leeren Liste", () => {
    expect(noMailSelected(false, true).pose).toBe("schaut");
    expect(noMailSelected(true, true).pose).toBeUndefined();
  });

  it("nennt die Taste für eine neue Mail nur mit einem Konto zum Senden", () => {
    expect(noMailSelected(false, true).hint).toContain("mit N");
    expect(noMailSelected(false, false).hint).toBe("Wähle links eine Mail aus.");
  });
});

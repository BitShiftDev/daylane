import { FOLDERS, folder } from "../../testing/mock-commands";
import { folderRows, moveTargets, trashedFolders } from "./folder-tree";

const names = (rows: ReturnType<typeof folderRows>) =>
  rows.map((r) => `${"  ".repeat(r.depth)}${r.folder.name}`);

describe("folderRows", () => {
  it("stellt Standardordner in fester Reihenfolge vor die übrigen", () => {
    expect(names(folderRows(FOLDERS, new Set()))).toEqual([
      "Posteingang",
      "Gesendete Elemente",
      "Archiv",
      "  Projekte",
      "Newsletter",
    ]);
  });

  it("blendet die Unterordner eines zugeklappten Ordners aus", () => {
    const rows = folderRows(FOLDERS, new Set(["archive-id"]));

    expect(names(rows)).not.toContain("  Projekte");
    const archive = rows.find((r) => r.folder.id === "archive-id");
    expect(archive).toMatchObject({ hasChildren: true, expanded: false });
  });

  it("sortiert Unterordner und eigene Ordner nach Name, Zahlen natürlich", () => {
    const rows = folderRows(
      [
        folder({ id: "a", name: "Projekt 10", role: null }),
        folder({ id: "b", name: "projekt 2", role: null }),
        folder({ id: "c", name: "Ärger", role: null }),
      ],
      new Set(),
    );

    expect(names(rows)).toEqual(["Ärger", "projekt 2", "Projekt 10"]);
  });

  it("wählt das Symbol nach der Rolle", () => {
    const icons = Object.fromEntries(
      folderRows(FOLDERS, new Set()).map((r) => [r.folder.name, r.icon]),
    );

    expect(icons).toEqual({
      Posteingang: "inbox",
      "Gesendete Elemente": "send",
      Archiv: "archive",
      Projekte: "folder",
      Newsletter: "folder",
    });
  });

  it("zeigt Ordner mit unbekanntem Elternordner oben an", () => {
    const rows = folderRows(
      [folder({ id: "x", parentId: "fehlt", name: "Verwaist", role: null })],
      new Set(),
    );

    expect(rows).toMatchObject([{ depth: 0, hasChildren: false }]);
  });
});

describe("gelöschte Ordner", () => {
  const folders = [
    ...FOLDERS,
    folder({ id: "trash-id", name: "Gelöschte Elemente", role: "deleteditems" }),
    folder({ id: "old", parentId: "trash-id", name: "Alt", role: null }),
    folder({ id: "older", parentId: "old", name: "Noch älter", role: null }),
  ];

  it("erkennt sie auch tiefer verschachtelt", () => {
    expect([...trashedFolders(folders)]).toEqual(["old", "older"]);
    expect(trashedFolders(FOLDERS).size).toBe(0);
  });

  it("bietet sie nicht als Ziel an", () => {
    const ids = moveTargets(folders, null).map((t) => t.id);
    expect(ids).toContain("trash-id");
    expect(ids).not.toContain("old");
    expect(ids).not.toContain("older");
  });
});

import { labelRows, labelsAbove } from "./label-tree";
import type { MailLabel } from "./mail-label-store";

/** Ein Label mit seinem Namen als ID. */
function label(name: string, overrides: Partial<MailLabel> = {}): MailLabel {
  return {
    id: name,
    name,
    shortName: name,
    background: "",
    color: "",
    ownColor: null,
    sidebar: "show",
    inLists: true,
    unreadCount: 0,
    olderMissing: false,
    ...overrides,
  };
}

/** Zeilen als Text, je Ebene um zwei Leerzeichen eingerückt. */
function tree(labels: MailLabel[], openId: string | null = null, collapsed: string[] = []) {
  return labelRows(labels, openId, new Set(collapsed)).map((r) => "  ".repeat(r.depth) + r.name);
}

const HIDDEN = { sidebar: "hide" } as const;
const IF_UNREAD = { sidebar: "showIfUnread" } as const;

describe("labelRows", () => {
  it("ordnet nach dem Namen unter, sonst steht der ganze Name oben", () => {
    expect(tree([label("C/D"), label("A/B"), label("A"), label("A/B/C")])).toEqual([
      "A",
      "  B",
      "    C",
      "C/D",
    ]);
  });

  it("hängt ein Label unter das nächste sichtbare", () => {
    expect(tree([label("A"), label("A/B", HIDDEN), label("A/B/C")])).toEqual(["A", "  B/C"]);
    expect(tree([label("A"), label("A/B/C")])).toEqual(["A", "  B/C"]);
    expect(tree([label("A", HIDDEN), label("A/B", HIDDEN), label("A/B/C")])).toEqual(["A/B/C"]);
  });

  it("sortiert nach deutschem Alphabet und Zahlen nach ihrer Größe", () => {
    const names = ["Zoo", "Übung", "Ärzte", "apfel", "Ordner 10", "Ordner 9", "Ärzte/Öl", "Ärzte/Ohr"];
    expect(tree(names.map((name) => label(name)))).toEqual([
      "apfel",
      "Ärzte",
      "  Ohr",
      "  Öl",
      "Ordner 9",
      "Ordner 10",
      "Übung",
      "Zoo",
    ]);
  });

  it("findet das Label darüber auch in anderer Schreibweise", () => {
    expect(tree([label("verein"), label("Verein/Chor")])).toEqual(["verein", "  Chor"]);
    // Dasselbe „Ü“, einmal aus zwei Zeichen.
    expect(tree([label("U\u0308bung"), label("\u00dcbung/Montag")])).toEqual([
      "U\u0308bung",
      "  Montag",
    ]);
    expect(tree([label("Verein"), label("Verein / Chor")])).toEqual(["Verein", "  Chor"]);
  });

  it("nimmt bei gleichen Namen das genau so geschriebene", () => {
    const rows = labelRows(
      [label("Verein"), label("verein"), label("verein/Chor"), label("Verein/Tennis")],
      null,
      new Set(["Verein"]),
    );
    expect(rows.map((r) => [r.label.id, r.hasChildren])).toEqual([
      ["Verein", true],
      ["verein", true],
      ["verein/Chor", false],
    ]);
  });

  it("lässt Namen mit leeren Teilen ganz", () => {
    expect(tree([label("A"), label("A/"), label("/"), label("A//B"), label("/A")])).toEqual([
      "/",
      "/A",
      "A",
      "A/",
      "A//B",
    ]);
  });

  it("klappt zu und behält die Zeile selbst", () => {
    const labels = [label("A"), label("A/B"), label("A/B/C"), label("D")];
    expect(tree(labels, null, ["A"])).toEqual(["A", "D"]);
    expect(tree(labels, null, ["A/B"])).toEqual(["A", "  B", "D"]);
    expect(labelRows(labels, null, new Set(["A"]))[0]).toMatchObject({
      hasChildren: true,
      expanded: false,
    });
  });

  it("zeigt manche Labels nur mit ungelesenen Mails und ausgeblendete gar nicht", () => {
    const labels = (unreadCount: number) => [
      label("A"),
      label("B", { ...IF_UNREAD, unreadCount }),
      label("C", { ...HIDDEN, unreadCount }),
    ];
    expect(tree(labels(0))).toEqual(["A"]);
    expect(tree(labels(2))).toEqual(["A", "B"]);
  });

  it("zeigt das geöffnete Label in jedem Fall", () => {
    const labels = [label("A"), label("A/B", HIDDEN), label("A/B/C"), label("D", IF_UNREAD)];
    expect(tree(labels, "A/B")).toEqual(["A", "  B", "    C"]);
    expect(tree(labels, "D")).toEqual(["A", "  B/C", "D"]);
  });
});

describe("labelsAbove", () => {
  it("nennt die Zeilen, unter denen ein Label steht", () => {
    const labels = [label("A"), label("A/B", HIDDEN), label("A/B/C"), label("A/B/C/D")];
    expect(labelsAbove(labels, "A/B/C/D")).toEqual(["A/B/C", "A"]);
    expect(labelsAbove(labels, "A")).toEqual([]);
    expect(labelsAbove(labels, "INBOX")).toEqual([]);
    expect(labelsAbove(labels, null)).toEqual([]);
  });
});

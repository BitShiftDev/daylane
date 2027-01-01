import { MIN_CONTRAST, contrast, parseHex } from "../../shared/contrast";
import { texts } from "../../texts/texts";
import { LABEL_COLORS } from "./label-colors";
import { editOf, formOf, newForm, parentChoices, toNewLabel } from "./label-form";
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

const LABELS = ["Ablage/", "Reisen", "Verein", "Verein/Chor", "Verein/Chor/Alt", "Vereinsheim", "X/Y"].map(
  (name) => label(name),
);

describe("Formular zu einem Label", () => {
  it("trennt den Namen von dem Label darüber", () => {
    const form = (name: string) => {
      const { parentId, name: rest } = formOf(label(name), [...LABELS, label(name)]);
      return [parentId, rest];
    };
    expect(form("Verein/Chor")).toEqual(["Verein", "Chor"]);
    expect(form("verein/Neu/Tief")).toEqual(["Verein", "Neu/Tief"]);
    expect(form("Vereinsheim")).toEqual([null, "Vereinsheim"]);
    // Ein fehlendes Label darüber bleibt im Namen, und ein leerer Teil gliedert nichts.
    expect(form("X/Y")).toEqual([null, "X/Y"]);
    expect(form("Ablage/")).toEqual([null, "Ablage/"]);
  });

  it("nennt nur, was sich geändert hat", () => {
    const own = { textColor: "#ffffff", backgroundColor: "#a479e2" };
    const before = formOf(label("Verein/Chor", { ownColor: own, sidebar: "showIfUnread" }), LABELS);
    expect(editOf(before, { ...before, name: " Chor ", color: { ...own } }, "Verein/Chor")).toBeNull();
    expect(editOf(before, { ...before, parentId: null }, "Verein/Chor")).toEqual({
      place: { parentId: null, name: "Chor" },
      formerName: "Verein/Chor",
    });
    expect(editOf(before, { ...before, color: null, inLists: false }, "Verein/Chor")).toEqual({
      removesColor: true,
      inLists: false,
    });
    expect(editOf(before, { ...before, color: LABEL_COLORS.red, sidebar: "hide" }, "")).toEqual({
      color: LABEL_COLORS.red,
      sidebar: "hide",
    });
  });

  it("legt ein neues Label sichtbar und ohne Farbe an", () => {
    expect(toNewLabel(newForm("Garten", "Verein"))).toEqual({
      place: { parentId: "Verein", name: "Garten" },
      color: null,
      sidebar: "show",
      inLists: true,
    });
  });

  it("bietet ein Label nicht unter sich selbst an", () => {
    const names = (moving: string | null) => parentChoices(LABELS, moving).map((c) => c.id);
    expect(names(null)).toHaveLength(LABELS.length);
    expect(names("Verein")).toEqual(["Ablage/", "Reisen", "Vereinsheim", "X/Y"]);
    expect(names("Verein/Chor")).toContain("Verein");
    expect(names("Verein/Chor")).not.toContain("Verein/Chor/Alt");
    expect(names("X/Y")).toHaveLength(LABELS.length - 1);
  });
});

describe("LABEL_COLORS", () => {
  it.each(Object.entries(LABEL_COLORS))("%s ist lesbar und hat einen Namen", (name, color) => {
    const ratio = contrast(parseHex(color.textColor)!, parseHex(color.backgroundColor)!);
    expect(ratio).toBeGreaterThanOrEqual(MIN_CONTRAST);
    expect(texts.mail.labels.dialog.colors).toHaveProperty(name);
  });

  it("enthält keine Fläche zweimal", () => {
    const backgrounds = Object.values(LABEL_COLORS).map((c) => c.backgroundColor);
    expect(new Set(backgrounds).size).toBe(backgrounds.length);
  });
});

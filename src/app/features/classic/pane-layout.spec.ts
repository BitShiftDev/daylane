import { PaneInput, layoutPanes } from "./pane-layout";

function panes(overrides: Partial<PaneInput> = {}) {
  return layoutPanes({
    total: 1228,
    sideHidden: false,
    sideWidth: 216,
    listWidth: 360,
    ...overrides,
  });
}

describe("layoutPanes", () => {
  it("nimmt bei genug Platz die eingestellten Breiten", () => {
    expect(panes()).toMatchObject({ narrow: false, side: 216, list: 360 });
  });

  it("nimmt sie auch, solange nicht gemessen ist", () => {
    expect(panes({ total: null })).toMatchObject({ narrow: false, side: 216, list: 360 });
  });

  it("macht erst die Liste schmaler, damit der Lesebereich 480 Pixel behält", () => {
    const layout = panes({ total: 1024 });
    expect(layout).toMatchObject({ narrow: false, list: 304 });
    expect(1024 - 3 * 8 - layout.side - layout.list).toBe(480);
  });

  it("zeigt im kleinsten Fenster nur eine Spalte, ohne Seitenleiste wieder beide", () => {
    expect(panes({ total: 844 }).narrow).toBe(true);
    expect(panes({ total: 844, sideHidden: true })).toMatchObject({
      narrow: false,
      side: 0,
      list: 340,
    });
  });

  it("begrenzt das Ziehen so, dass die breite Ansicht erhalten bleibt", () => {
    const { ranges } = panes({ total: 1024 });
    expect(panes({ total: 1024, sideWidth: ranges.side.max }).narrow).toBe(false);
    expect(panes({ total: 1024, sideWidth: ranges.side.max + 1 }).narrow).toBe(true);
    expect(panes({ total: 3000 }).ranges.list).toEqual({ min: 280, max: 560 });
  });
});

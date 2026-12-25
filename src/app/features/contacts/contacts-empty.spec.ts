import { emptyContactsView, noContactSelected } from "./contacts-empty";

const IDLE = { searching: false, firstSync: false, inFolder: false };

describe("emptyContactsView", () => {
  it("meldet bei der Suche keine Treffer, auch während des Abgleichs", () => {
    expect(emptyContactsView({ ...IDLE, searching: true, firstSync: true }).title).toBe("Keine Treffer");
  });

  it("zeigt den ersten Abgleich an", () => {
    expect(emptyContactsView({ ...IDLE, firstSync: true }).title).toBe("Kontakte werden abgeglichen …");
  });

  it("unterscheidet leeren Ordner und leeres Adressbuch", () => {
    expect(emptyContactsView({ ...IDLE, inFolder: true }).title).toBe("Keine Kontakte in diesem Ordner");
    expect(emptyContactsView(IDLE)).toMatchObject({ title: "Noch keine Kontakte", icon: "contacts" });
  });
});

describe("noContactSelected", () => {
  it("überlässt Dayli der leeren Liste", () => {
    expect(noContactSelected(false).pose).toBe("schaut");
    expect(noContactSelected(true).pose).toBeUndefined();
  });
});

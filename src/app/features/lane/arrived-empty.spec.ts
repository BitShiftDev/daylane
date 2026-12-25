import { emptyArrivedView } from "./arrived-empty";

describe("emptyArrivedView", () => {
  it("feiert groß, was nach einem geglückten Abruf geschafft ist", () => {
    const joy = { pose: "freude", variant: "large" };
    expect(emptyArrivedView("known", 0)).toMatchObject({ title: "Alles erledigt", ...joy });
    expect(emptyArrivedView("known", 2)).toMatchObject({ title: "Alles hat seinen Platz", ...joy });
  });

  it("wartet auf den ersten Abruf, auch wenn schon Mails eingeplant sind", () => {
    const waiting = { title: "Mails werden abgerufen …", pose: "denkt" };
    expect(emptyArrivedView("loading", 0)).toMatchObject(waiting);
    expect(emptyArrivedView("loading", 2)).toMatchObject(waiting);
  });

  it("freut sich ohne geglückten Abruf nicht", () => {
    expect(emptyArrivedView("unsure", 0)).toMatchObject({ title: "Alles erledigt", pose: "schaut" });
    expect(emptyArrivedView("unsure", 2).pose).toBe("schaut");
  });
});

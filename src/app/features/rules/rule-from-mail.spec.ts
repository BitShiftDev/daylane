import { message } from "../../testing/mock-commands";
import { draftProblem, newGroup, newTest, toDefinition } from "./rule-draft";
import {
  canMakeRule,
  draftFromMail,
  draftFromSuggestion,
  hasOffer,
  lastingSubject,
  offersFromMail,
  takeOffer,
} from "./rule-from-mail";

const MAIL = message({
  id: "m",
  fromAddress: "bestellung@shop.example",
  subject: "AW: Rechnung 4711 vom 12.12.",
  hasAttachments: true,
});

describe("Regel aus einer Mail", () => {
  it("füllt Absender und Ordner aus", () => {
    const draft = draftFromMail(MAIL, "news-id");
    expect(draftProblem(draft)).toBeNull();
    expect(toDefinition(draft)).toMatchObject({
      when: {
        items: [
          {
            items: [
              {
                type: "from",
                matching: "equals",
                values: ["bestellung@shop.example"],
              },
            ],
          },
        ],
      },
      actions: [{ action: "move", folderId: "news-id" }],
    });
  });

  it("übernimmt einen Vorschlag samt Ziel", () => {
    const suggestion = {
      address: "a@shop.example",
      name: null,
      folderId: "x",
      count: 5,
    };
    const definition = toDefinition(draftFromSuggestion({ ...suggestion, place: "trash" }));
    expect(definition?.actions).toEqual([{ action: "trash" }]);
  });

  it("gibt es nicht für eigene Mails und ohne Absender", () => {
    expect(canMakeRule(MAIL, "ich@example.org")).toBe(true);
    expect(canMakeRule(MAIL, "Bestellung@shop.example")).toBe(false);
    expect(canMakeRule({ ...MAIL, fromAddress: null }, null)).toBe(false);
  });

  it("lässt am Betreff weg, was sich ändert", () => {
    expect(lastingSubject(MAIL.subject)).toBe("Rechnung");
    expect(lastingSubject("[Team-7] Wochenbericht, KW 51")).toBe("Wochenbericht, KW");
    expect(lastingSubject("Re: 12345")).toBe("");
    expect(lastingSubject(null)).toBe("");
  });

  it("bietet die Domain nur an, wenn sie zu einem Absender gehört", () => {
    const labels = (fromAddress: string) =>
      offersFromMail({ ...MAIL, fromAddress }).map((o) => o.label);
    expect(labels("a@shop.example")).toContain("Alle von shop.example");
    expect(labels("a@mail.shop.example")).toContain("Alle von mail.shop.example");
    for (const shared of ["gmail.com", "gmx.de", "web.de", "yahoo.co.uk"]) {
      expect(labels(`a@${shared}`)).not.toContain(`Alle von ${shared}`);
    }
  });

  it("ersetzt den Absender und ergänzt anderes", () => {
    const [address, domain, subject, attachment] = offersFromMail(MAIL);
    const start = draftFromMail(MAIL, null).conditions;
    expect(hasOffer(start, address)).toBe(true);

    const wider = takeOffer(start, domain);
    expect(wider.items).toHaveLength(1);
    expect(hasOffer(wider, domain)).toBe(true);
    expect(hasOffer(wider, address)).toBe(false);

    const more = takeOffer(takeOffer(wider, subject), attachment);
    expect(more.items).toHaveLength(3);
    expect(new Set(more.items.map((i) => i.key)).size).toBe(3);
    expect(hasOffer(newGroup("all", [newTest()]), subject)).toBe(false);
  });
});

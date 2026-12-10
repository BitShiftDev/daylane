import { conversationSubject } from "./subject";

describe("conversationSubject", () => {
  it.each([
    ["AW: Projektplan", "Projektplan"],
    ["Re: AW: WG: Projektplan", "Projektplan"],
    ["RE[2]: Projektplan", "Projektplan"],
    ["Fwd:Projektplan", "Projektplan"],
    ["  aw : Projektplan ", "Projektplan"],
    ["Antw: Projektplan", "Projektplan"],
  ])("entfernt Vorsilben aus „%s“", (subject, expected) => {
    expect(conversationSubject(subject)).toBe(expected);
  });

  it("lässt Wörter stehen, die nur so anfangen", () => {
    expect(conversationSubject("Reise nach Hamburg")).toBe("Reise nach Hamburg");
    expect(conversationSubject("Award: Bestes Team")).toBe("Award: Bestes Team");
  });

  it("liefert für fehlende Betreffs eine leere Zeichenkette", () => {
    expect(conversationSubject(null)).toBe("");
    expect(conversationSubject("AW:")).toBe("");
  });
});

import type { AutoReply } from "./auto-reply-api";
import { describeReply, formProblem, isActive, toForm, toReply } from "./auto-reply-form";

const NOW = new Date(2026, 11, 23, 10, 20);

function reply(overrides: Partial<AutoReply> = {}): AutoReply {
  return {
    mode: "off",
    start: null,
    end: null,
    internalMessage: "",
    externalMessage: "",
    externalAudience: "all",
    ...overrides,
  };
}

function utc(...local: [number, number, number, number]): string {
  return new Date(...local).toISOString().replace(".000Z", "Z");
}

const SCHEDULED = reply({
  mode: "scheduled",
  start: utc(2026, 11, 24, 12),
  end: utc(2027, 0, 4, 8),
  internalMessage: "<p>Bin weg</p>",
  externalMessage: "<p>Bin weg</p>",
});

describe("Formular der Abwesenheitsnotiz", () => {
  it("schlägt beim ersten Mal die nächste volle Stunde und eine Woche vor", () => {
    expect(toForm(reply(), NOW)).toMatchObject({
      on: false,
      scheduled: true,
      startDate: "2026-12-23",
      startTime: "11:00",
      endDate: "2026-12-30",
      endTime: "08:00",
    });
  });

  it("gibt einen geladenen Zeitraum unverändert zurück", () => {
    expect(toReply(toForm(SCHEDULED, NOW))).toEqual(SCHEDULED);
  });

  it("erkennt einen eigenen Text für Absender von außerhalb", () => {
    expect(toForm(SCHEDULED, NOW).ownExternal).toBe(false);
    const own = { ...SCHEDULED, externalMessage: "<p>Nicht da</p>" };
    expect(toForm(own, NOW).ownExternal).toBe(true);
    expect(toReply(toForm(own, NOW)).externalMessage).toBe("<p>Nicht da</p>");
  });

  it("schickt allen denselben Text, wenn es keinen eigenen gibt", () => {
    const form = { ...toForm(SCHEDULED, NOW), message: "<p>Neu</p>" };
    expect(toReply(form)).toMatchObject({
      internalMessage: "<p>Neu</p>",
      externalMessage: "<p>Neu</p>",
    });
  });

  it("schaltet ohne Zeitraum dauerhaft ein und beim Ausschalten den Text nicht weg", () => {
    const form = toForm(SCHEDULED, NOW);
    expect(toReply({ ...form, scheduled: false })).toMatchObject({ mode: "always", start: null });
    expect(toReply({ ...form, on: false })).toMatchObject({
      mode: "off",
      end: null,
      internalMessage: "<p>Bin weg</p>",
    });
  });

  it("nennt, was fehlt", () => {
    const form = toForm(SCHEDULED, NOW);
    expect(formProblem(form, NOW)).toBeNull();
    expect(formProblem({ ...form, startDate: "" }, NOW)).toContain("Beginn und Ende");
    expect(formProblem({ ...form, endDate: "2026-12-24", endTime: "12:00" }, NOW)).toContain("nach dem Beginn");
    expect(formProblem(form, new Date(2027, 1, 1))).toContain("schon vorbei");
    expect(formProblem({ ...form, message: "<html><body><p>&nbsp;</p></body></html>" }, NOW)).toContain("Text");
    const own = { ...form, ownExternal: true, externalMessage: "" };
    expect(formProblem(own, NOW)).toContain("alle anderen");
    expect(formProblem({ ...own, audience: "none" }, NOW)).toBeNull();
    expect(formProblem({ ...form, on: false, message: "" }, NOW)).toBeNull();
  });

  it("weiß, wann Antworten hinausgehen", () => {
    expect(isActive(SCHEDULED, NOW)).toBe(false);
    expect(describeReply(SCHEDULED, NOW)).toBe(
      "Deine Abwesenheitsnotiz beginnt morgen um 12:00 und endet am 4. Januar um 08:00.",
    );
    const during = new Date(2026, 11, 28);
    expect(isActive(SCHEDULED, during)).toBe(true);
    expect(describeReply(SCHEDULED, during)).toContain("ist an");
    const after = new Date(2027, 0, 4, 8);
    expect(isActive(SCHEDULED, after)).toBe(false);
    expect(describeReply(SCHEDULED, after)).toContain("ist aus");
    expect(isActive(reply({ mode: "always" }), NOW)).toBe(true);
  });
});

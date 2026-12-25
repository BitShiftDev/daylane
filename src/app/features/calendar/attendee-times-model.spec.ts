import {
  Invitee,
  OriginalEvent,
  Span,
  barPlace,
  commonTimes,
  dayScale,
  describeAvailability,
  inviteeTimes,
  queryWindow,
  summarize,
} from "./attendee-times-model";
import type { BusyTime } from "./calendar-api";

const BERLIN = "Europe/Berlin";
const ME: Invitee = { address: "alex@example.org", name: "Du", self: true };
const JANA: Invitee = { address: "Jana@example.org", name: "Jana Köhler", self: false };
const MAREK: Invitee = { address: "marek@example.org", name: "Marek Nowak", self: false };

/** Zeiten in UTC; im April liegt Berlin zwei Stunden davor. */
function span(start: string, end: string): Span {
  return { start: new Date(`2027-04-${start}:00Z`), end: new Date(`2027-04-${end}:00Z`) };
}

function busy(start: string, end: string, status: BusyTime["status"] = "busy"): BusyTime {
  return { start: `2027-04-${start}:00Z`, end: `2027-04-${end}:00Z`, status };
}

function times(answers: Record<string, BusyTime[] | null>, event: Span, original: OriginalEvent | null = null) {
  const people = [ME, JANA, MAREK].filter((p) => p.address.toLowerCase() in answers);
  return inviteeTimes(
    people,
    Object.entries(answers).map(([address, b]) => ({ address, busy: b })),
    event,
    original,
  );
}

/** Montag, 5. April 2027, 9 bis 10 Uhr in Berlin. */
const EVENT = span("05T07:00", "05T08:00");

describe("queryWindow", () => {
  it("fragt ganze Tage ab, über die Zeitumstellung hinweg", () => {
    const window = queryWindow(
      { start: new Date("2027-03-26T09:00:00Z"), end: new Date("2027-03-26T10:00:00Z") },
      BERLIN,
    )!;
    expect(window.start.toISOString()).toBe("2027-03-25T23:00:00.000Z");
    expect(window.end.toISOString()).toBe("2027-04-02T22:00:00.000Z");
  });

  it("reicht bei langen Terminen bis zum Ende, aber nicht über das hinaus, was Graph beantwortet", () => {
    expect(queryWindow(span("01T08:00", "20T08:00"), BERLIN)!.end.toISOString()).toBe(
      "2027-04-20T22:00:00.000Z",
    );
    const long = { start: new Date("2027-04-01T08:00:00Z"), end: new Date("2027-06-10T08:00:00Z") };
    expect(queryWindow(long, BERLIN)).toBeNull();
    expect(queryWindow({ start: long.end, end: long.start }, BERLIN)).toBeNull();
  });
});

describe("inviteeTimes", () => {
  it("nennt das Störendste und lässt angrenzende Termine gelten", () => {
    const [jana, marek] = times(
      {
        "jana@example.org": [
          busy("05T07:00", "05T07:30", "tentative"),
          busy("05T07:30", "05T09:00"),
        ],
        "marek@example.org": [busy("05T06:00", "05T07:00"), busy("05T08:00", "05T09:00")],
      },
      EVENT,
    );
    expect(jana.availability).toBe("busy");
    expect(describeAvailability(jana, EVENT, BERLIN)).toBe("beschäftigt 09:30–11:00");
    expect(marek.availability).toBe("free");
  });

  it("hält fehlende Antworten nicht für frei", () => {
    const people = inviteeTimes([JANA, MAREK], [{ address: "jana@example.org", busy: null }], EVENT, null);
    expect(people.map((p) => p.availability)).toEqual(["hidden", "hidden"]);
  });

  it("zählt den Termin selbst beim Ändern nicht mit, einen zweiten zur selben Zeit schon", () => {
    const original = { ...EVENT, addresses: new Set(["jana@example.org"]) };
    const own = busy("05T07:00", "05T08:00");
    const states = (answers: Record<string, BusyTime[]>) =>
      times(answers, EVENT, original).map((p) => p.availability);
    expect(
      states({ "alex@example.org": [own], "jana@example.org": [own], "marek@example.org": [own] }),
    ).toEqual(["free", "free", "busy"]);
    expect(states({ "jana@example.org": [own, own] })).toEqual(["busy"]);
  });

  it("zählt in der eigenen Zeile auch, was in anderen eigenen Konten belegt ist", () => {
    const own = [{ address: "alex@privat.example", busy: [busy("05T07:30", "05T08:30")] }];
    const answers = [ME, JANA].map(({ address }) => ({ address, busy: [] }));
    const result = inviteeTimes([ME, JANA], answers, EVENT, null, own);
    expect(result.map((p) => p.availability)).toEqual(["busy", "free"]);

    // Ist das andere Konto selbst eingeladen, steht der Termin dort noch einmal.
    const original = { ...EVENT, addresses: new Set(["alex@privat.example"]) };
    const twice = [{ address: "alex@privat.example", busy: [busy("05T07:00", "05T08:00")] }];
    expect(inviteeTimes([ME], answers, EVENT, original, twice)[0].availability).toBe("free");
  });

  it("beschreibt ganze und mehrere Tage", () => {
    const text = (b: BusyTime) =>
      describeAvailability(times({ "jana@example.org": [b] }, EVENT)[0], EVENT, BERLIN);
    expect(text(busy("04T22:00", "05T22:00", "oof"))).toBe("abwesend ganztägig");
    expect(text(busy("04T22:00", "09T22:00", "oof"))).toBe("abwesend bis Fr., 9.4.");
    expect(text(busy("05T06:00", "06T10:00"))).toBe("beschäftigt bis Di., 6.4., 12:00");
  });
});

describe("summarize", () => {
  const all = (jana: BusyTime[] | null, marek: BusyTime[] | null, me: BusyTime[] = []) =>
    summarize(
      times({ "alex@example.org": me, "jana@example.org": jana, "marek@example.org": marek }, EVENT),
    );
  const meeting = busy("05T07:00", "05T08:00");
  const maybe = busy("05T07:00", "05T08:00", "tentative");

  it("sagt in einem Satz, ob es passt", () => {
    expect(all([], [])).toBe("Alle haben Zeit.");
    expect(all([meeting], [maybe])).toBe("Jana Köhler hat keine Zeit.");
    expect(all([meeting], [meeting])).toBe("Jana Köhler und Marek Nowak haben keine Zeit.");
    expect(all([], [], [meeting])).toBe("Du hast keine Zeit.");
    expect(all([meeting], [], [meeting])).toBe("2 Personen haben keine Zeit.");
    expect(all([maybe], [])).toBe("Jana Köhler kann vielleicht nicht.");
  });

  it("verschweigt nicht, wenn Zeiten fehlen", () => {
    expect(all([], null)).toBe("Alle, deren Zeiten sichtbar sind, haben Zeit.");
    expect(all(null, null)).toBe("Der Anbieter zeigt von den Teilnehmenden keine Zeiten.");
  });
});

describe("commonTimes", () => {
  const before = new Date("2027-04-01T00:00:00Z");
  const starts = (answers: Record<string, BusyTime[]>, event = EVENT, now = before) =>
    commonTimes(times(answers, event), event, BERLIN, now).map((s) => s.start.toISOString().slice(5, 16));

  it("findet Lücken aller, höchstens zwei am Tag", () => {
    expect(
      starts({
        "jana@example.org": [busy("05T06:00", "05T08:00")],
        "marek@example.org": [busy("05T08:15", "05T10:00", "tentative")],
      }),
    ).toEqual(["04-05T10:00", "04-05T11:00", "04-06T06:00"]);
  });

  it("überspringt Vergangenes und das Wochenende", () => {
    const friday = span("09T07:00", "09T08:00");
    expect(starts({ "jana@example.org": [] }, friday, new Date("2027-04-09T14:10:00Z"))).toEqual([
      "04-09T14:30",
      "04-12T06:00",
      "04-12T07:00",
    ]);
  });

  it("findet nichts für Termine, die länger sind als der Arbeitstag", () => {
    expect(starts({ "jana@example.org": [] }, span("05T04:00", "05T16:00"))).toEqual([]);
  });
});

describe("dayScale", () => {
  it("zeigt 8 bis 18 Uhr und weitet sich für frühe und späte Termine", () => {
    const scale = dayScale(EVENT, BERLIN);
    expect(barPlace(EVENT, scale)).toEqual({ left: 10, width: 10 });
    expect(barPlace(span("05T03:00", "05T05:00"), scale)).toBeNull();
    expect(scale.hours.map((h) => h.label)).toEqual(["8", "10", "12", "14", "16"]);

    const late = dayScale(span("05T18:00", "05T23:00"), BERLIN);
    expect(late.end.toISOString()).toBe("2027-04-05T22:00:00.000Z");
  });
});

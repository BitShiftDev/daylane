import { sendTimes } from "./send-times";

const labels = (now: string) => sendTimes(new Date(now)).map((t) => t.label);

describe("sendTimes", () => {
  it("schlägt heute Abend, morgen und Montag vor", () => {
    // Ein Mittwoch.
    expect(labels("2026-12-09T10:00")).toEqual([
      "Heute um 18:00",
      "Morgen um 08:00",
      "Am Montag um 08:00",
    ]);
  });

  it("lässt den Abend weg, wenn er bald beginnt oder vorbei ist", () => {
    expect(labels("2026-12-09T17:30")).toEqual(["Morgen um 08:00", "Am Montag um 08:00"]);
    expect(labels("2026-12-09T22:00")).toHaveLength(2);
  });

  it("nennt den Montag am Sonntag nicht doppelt und am Montag den nächsten", () => {
    expect(labels("2026-12-13T20:00")).toEqual(["Morgen um 08:00"]);
    expect(sendTimes(new Date("2026-12-14T20:00")).at(-1)?.at).toEqual(
      new Date("2026-12-21T08:00"),
    );
  });
});

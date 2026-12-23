import { ACCOUNT, detail, message } from "../../testing/mock-commands";
import { draftFor, forwardSubject, replyRecipients, replySubject } from "./compose-draft";

const OWN = ACCOUNT.email;

describe("Betreff", () => {
  it("setzt AW: und WG: nur einmal", () => {
    expect(replySubject("Termin")).toBe("AW: Termin");
    expect(replySubject("Re: Termin")).toBe("Re: Termin");
    expect(replySubject(null)).toBe("AW: ");
    expect(forwardSubject("AW: Termin")).toBe("WG: AW: Termin");
    expect(forwardSubject("FW: Termin")).toBe("FW: Termin");
  });
});

describe("replyRecipients", () => {
  const source = message();
  const withOthers = detail({
    toRecipients: [
      { name: "Alex Neumann", address: "Alex.Neumann@example.org" },
      { name: "Ben Hoff", address: "ben@example.org" },
    ],
    ccRecipients: [
      { name: "Anna", address: "anna.berger@example.org" },
      { name: "Carla", address: "carla@example.org" },
    ],
  });

  it("antwortet dem Absender", () => {
    expect(replyRecipients("reply", source, withOthers, OWN)).toEqual({
      to: [{ name: "Anna Berger", address: "anna.berger@example.org" }],
      cc: [],
    });
  });

  it("antwortet allen ohne das eigene Konto und ohne doppelte Adressen", () => {
    expect(replyRecipients("replyAll", source, withOthers, OWN)).toEqual({
      to: [
        { name: "Anna Berger", address: "anna.berger@example.org" },
        { name: "Ben Hoff", address: "ben@example.org" },
      ],
      cc: [{ name: "Carla", address: "carla@example.org" }],
    });
  });

  it("antwortet auf eine eigene Mail an deren Empfänger", () => {
    const own = message({ fromName: "Alex Neumann", fromAddress: OWN });
    const sent = detail({ toRecipients: [{ name: "Ben Hoff", address: "ben@example.org" }] });
    expect(replyRecipients("reply", own, sent, OWN).to).toEqual([
      { name: "Ben Hoff", address: "ben@example.org" },
    ]);
  });
});

describe("draftFor", () => {
  it("lässt bei Weiterleitungen die Empfänger leer", () => {
    const draft = draftFor(ACCOUNT, "forward", message(), detail());
    expect([draft.to, draft.cc, draft.subject]).toEqual(["", "", "WG: Abstimmung Projektplan Q1"]);
  });

  it("schreibt Antwortempfänger als Zeile", () => {
    const draft = draftFor(ACCOUNT, "reply", message(), detail());
    expect(draft.to).toBe("Anna Berger <anna.berger@example.org>");
    expect(draft.subject).toBe("AW: Abstimmung Projektplan Q1");
  });

  it("vergibt jedem Formular eine neue ID", () => {
    expect(draftFor(ACCOUNT, "reply", message(), null).id).not.toBe(
      draftFor(ACCOUNT, "reply", message(), null).id,
    );
  });
});

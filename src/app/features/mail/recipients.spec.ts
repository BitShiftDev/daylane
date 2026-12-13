import {
  formatRecipients,
  insertRecipient,
  isPlausibleAddress,
  otherAddresses,
  parseRecipients,
  recipientSegment,
} from "./recipients";

describe("parseRecipients", () => {
  it("liest Namen mit Adresse, nackte Adressen und beide Trennzeichen", () => {
    expect(
      parseRecipients("Anna Berger <anna@example.org>; ben@example.org,  "),
    ).toEqual({
      recipients: [
        { name: "Anna Berger", address: "anna@example.org" },
        { name: null, address: "ben@example.org" },
      ],
      invalid: [],
    });
  });

  it("trennt nicht innerhalb von Anführungszeichen", () => {
    expect(parseRecipients('"Berger, Anna" <anna@example.org>').recipients).toEqual([
      { name: "Berger, Anna", address: "anna@example.org" },
    ]);
  });

  it("meldet unverständliche Teile", () => {
    expect(parseRecipients("anna, ben@example.org, Carla <carla>").invalid).toEqual([
      "anna",
      "Carla <carla>",
    ]);
  });

  it("liest zurück, was formatRecipients schreibt", () => {
    const recipients = [
      { name: "Berger, Anna", address: "anna@example.org" },
      { name: null, address: "ben@example.org" },
      { name: "Carla", address: "carla@example.org" },
    ];
    const line = formatRecipients(recipients);
    expect(line).toBe('"Berger, Anna" <anna@example.org>, ben@example.org, Carla <carla@example.org>');
    expect(parseRecipients(line).recipients).toEqual(recipients);
  });
});

describe("isPlausibleAddress", () => {
  it("prüft grob wie der Rust-Kern", () => {
    expect(isPlausibleAddress("anna@example.org")).toBe(true);
    for (const bad of ["anna", "anna@localhost", "@example.org", "anna @example.org", "anna@example.", "a@b@example.org"]) {
      expect(isPlausibleAddress(bad), bad).toBe(false);
    }
  });
});

describe("recipientSegment", () => {
  it("findet den Empfänger am Cursor zwischen den Trennern", () => {
    const line = "anna@example.org, Ben K; ca";
    expect(recipientSegment(line, line.length)).toEqual({ start: 25, end: 27, text: "ca" });
    expect(recipientSegment(line, 21)).toEqual({ start: 18, end: 23, text: "Ben" });
    expect(recipientSegment(line, 0)).toEqual({ start: 0, end: 16, text: "" });
    expect(recipientSegment("", 5)).toEqual({ start: 0, end: 0, text: "" });
  });

  it("trennt nicht in Anführungszeichen oder spitzen Klammern", () => {
    const line = '"Berger, Anna" <anna@example.org>, jo';
    expect(recipientSegment(line, 10).start).toBe(0);
    expect(recipientSegment(line, 10).end).toBe(33);
    expect(recipientSegment(line, line.length).text).toBe("jo");
  });
});

describe("insertRecipient", () => {
  const anna = { name: "Anna Berger", address: "anna@example.org" };

  it("ersetzt den getippten Anfang und hängt einen Trenner an", () => {
    const line = "ben@example.org, an";
    expect(insertRecipient(line, recipientSegment(line, line.length), anna)).toEqual({
      line: "ben@example.org, Anna Berger <anna@example.org>, ",
      caret: 49,
    });
    expect(insertRecipient("an", recipientSegment("an", 2), anna).line).toBe(
      "Anna Berger <anna@example.org>, ",
    );
  });

  it("lässt die Empfänger dahinter stehen", () => {
    const line = "an, ben@example.org";
    const { line: next, caret } = insertRecipient(line, recipientSegment(line, 2), anna);
    expect(next).toBe("Anna Berger <anna@example.org>, ben@example.org");
    expect(next.slice(0, caret)).toBe("Anna Berger <anna@example.org>, ");
  });

  it("setzt Namen mit Komma in Anführungszeichen", () => {
    const line = "ber";
    expect(
      insertRecipient(line, recipientSegment(line, 3), { name: "Berger, Anna", address: "a@x.de" })
        .line,
    ).toBe('"Berger, Anna" <a@x.de>, ');
  });
});

describe("otherAddresses", () => {
  it("nennt die übrigen Adressen der Zeile kleingeschrieben", () => {
    const line = "Anna <Anna@Example.org>, be, ben@example.org";
    expect(otherAddresses(line, recipientSegment(line, 27))).toEqual(
      new Set(["anna@example.org", "ben@example.org"]),
    );
  });
});

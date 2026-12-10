import { formatRecipients, isPlausibleAddress, parseRecipients } from "./recipients";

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

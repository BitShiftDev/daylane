import { adminConsentUrl } from "./admin-consent";

const CLIENT_ID = "0b6f2c1e-1d2a-4c3b-9e8f-123456789abc";

describe("adminConsentUrl", () => {
  it.each([null, "common", "organizations", "consumers"])(
    "überlässt ohne Organisation (%s) die Wahl der Anmeldung",
    (tenant) => {
      expect(adminConsentUrl(CLIENT_ID, tenant)).toBe(
        `https://login.microsoftonline.com/organizations/adminconsent?client_id=${CLIENT_ID}`,
      );
    },
  );

  it("nennt die Organisation, wenn sie feststeht", () => {
    expect(adminConsentUrl(CLIENT_ID, "firma.example")).toBe(
      `https://login.microsoftonline.com/firma.example/adminconsent?client_id=${CLIENT_ID}`,
    );
  });
});

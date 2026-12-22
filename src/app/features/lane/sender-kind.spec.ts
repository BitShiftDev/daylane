import { looksLikePerson } from "./sender-kind";

describe("looksLikePerson", () => {
  it.each([
    "anna.berger@example.org",
    "info@example.org",
    "support@example.org",
    "newsom@example.org",
    "Ben.Hoff+projekt@example.org",
  ])("hält %s für einen Menschen", (address) => {
    expect(looksLikePerson(address)).toBe(true);
  });

  it.each([
    "noreply@example.org",
    "No-Reply.shop@example.org",
    "do_not_reply@example.org",
    "nicht-antworten@example.org",
    "team-newsletter@example.org",
    "Buchhaltung@example.org",
    "notifications+42@example.org",
    "",
    null,
  ])("hält %s für automatisch", (address) => {
    expect(looksLikePerson(address)).toBe(false);
  });
});

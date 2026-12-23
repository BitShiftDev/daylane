import type { Account } from "./account-api";
import { accountMarks } from "./account-marks";

function account(id: string, email: string, displayName: string | null = null): Account {
  return { id, email, displayName };
}

const initials = (...accounts: Account[]) =>
  [...accountMarks(accounts).values()].map((mark) => mark.initials);

describe("accountMarks", () => {
  it("nimmt den Namen, sonst die Adresse", () => {
    expect(
      initials(
        account("1", "alex@example.org", "Alex Neumann"),
        account("2", "mira.vogt@example.com"),
        account("3", "post@example.net"),
      ),
    ).toEqual(["AN", "MV", "P"]);
  });

  it("unterscheidet Konten derselben Person an der Domain", () => {
    expect(
      initials(
        account("1", "alex@firma.example", "Alex Neumann"),
        account("2", "alex@privat.example", "Alex Neumann"),
        account("3", "vorstand@verein.example", "Mira Vogt"),
      ),
    ).toEqual(["AF", "AP", "MV"]);
  });

  it("gibt jedem Konto eine andere Farbe", () => {
    const marks = accountMarks([account("1", "a@example.org"), account("2", "b@example.org")]);
    expect(marks.get("1")!.hue).not.toBe(marks.get("2")!.hue);
  });
});

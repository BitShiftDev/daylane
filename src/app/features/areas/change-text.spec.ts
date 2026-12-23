import { pendingChange } from "../../testing/mock-commands";
import { describeChange } from "./change-text";

describe("describeChange", () => {
  it("nennt Löschen und Archivieren statt des Zielordners", () => {
    const subject = "Jour fixe";
    expect(describeChange(pendingChange({ subject, folderRole: "deleteditems" }))).toBe(
      "Löschen von „Jour fixe“",
    );
    expect(describeChange(pendingChange({ subject, folderRole: "archive" }))).toBe(
      "Archivieren von „Jour fixe“",
    );
    expect(describeChange(pendingChange({ subject, folderName: null }))).toBe(
      "Verschieben von „Jour fixe“ nach „unbekannter Ordner“",
    );
  });

  it("unterscheidet das endgültige Löschen einer Mail vom Löschen eines Termins", () => {
    const change = pendingChange({ action: "delete", subject: "Jour fixe" });
    expect(describeChange(change)).toBe("Endgültiges Löschen von „Jour fixe“");
    expect(describeChange({ ...change, area: "calendar" })).toBe("Löschen von „Jour fixe“");
  });

  it("sagt je Bereich, wenn der Name fehlt", () => {
    const change = pendingChange({ action: "update", subject: "" });
    expect(describeChange(change)).toBe("Änderung von „(kein Betreff)“");
    expect(describeChange({ ...change, area: "calendar" })).toBe("Änderung von „(Ohne Titel)“");
    expect(describeChange({ ...change, area: "contacts" })).toBe("Änderung von „(Ohne Namen)“");
  });
});

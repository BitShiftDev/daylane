import { pendingChange } from "../../testing/mock-commands";
import { inEnglish } from "../../testing/language";
import { describeRejection } from "./change-text";
import type { PendingChange } from "./pending-changes-api";

/** Der Satz bis „abgelehnt“: was die Änderung tut. */
function describeChange(change: PendingChange): string {
  return describeRejection({ ...change, lastError: "Grund" }).replace(/ abgelehnt: Grund$/, "");
}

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

  it("ergibt mit dem Grund einen ganzen Satz", () => {
    const change = pendingChange({ action: "markRead", subject: "Jour fixe", lastError: "HTTP 403" });
    expect(describeRejection(change)).toBe("Markieren von „Jour fixe“ als gelesen abgelehnt: HTTP 403");
    expect(describeRejection({ ...change, action: "flag", lastError: null })).toBe(
      "Kennzeichnen von „Jour fixe“ abgelehnt: unbekannter Fehler",
    );
  });

  it("nennt bei Labels, welche dazukamen und welche weg sind", () => {
    const change = pendingChange({
      subject: "Jour fixe",
      action: "label",
      folderName: null,
      addedLabels: ["Verein", "Reisen"],
      removedLabels: ["Umzug"],
    });
    expect(describeChange(change)).toBe(
      "Ändern der Labels von „Jour fixe“ („Verein“ und „Reisen“ dazu, „Umzug“ weg)",
    );
    expect(describeChange({ ...change, addedLabels: [] })).toBe(
      "Ändern der Labels von „Jour fixe“ („Umzug“ weg)",
    );
    // Gibt es die Labels nicht mehr, hat auch der Kern keinen Namen.
    expect(describeChange({ ...change, addedLabels: [], removedLabels: [] })).toBe(
      "Ändern der Labels von „Jour fixe“",
    );
  });

  it("nennt das Label als Ziel, wenn eine Mail dorthin verschoben wurde", () => {
    const change = pendingChange({
      subject: "Jour fixe",
      action: "label",
      folderRole: "archive",
      addedLabels: ["Verein"],
      removedLabels: ["Umzug"],
    });
    expect(describeChange(change)).toBe("Verschieben von „Jour fixe“ nach „Verein“");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("nennt auch Labels", () => {
      const change = pendingChange({
        subject: "Jour fixe",
        action: "label",
        folderName: null,
        addedLabels: ["Verein"],
        removedLabels: ["Umzug"],
        lastError: "HTTP 403",
      });
      expect(describeRejection(change)).toBe(
        "Changing the labels of “Jour fixe” (adding “Verein”, removing “Umzug”) was rejected: HTTP 403",
      );
    });

    it("stellt den Satz um", () => {
      const change = pendingChange({ subject: "Jour fixe", lastError: "HTTP 403" });
      expect(describeRejection(change)).toBe("Moving “Jour fixe” to “Projekte” was rejected: HTTP 403");
      expect(describeRejection({ ...change, action: "markRead" })).toBe(
        "Marking “Jour fixe” as read was rejected: HTTP 403",
      );
      expect(describeRejection({ ...change, action: "respond", area: "calendar", subject: "" })).toBe(
        "Your response to “(No title)” was rejected: HTTP 403",
      );
    });
  });
});

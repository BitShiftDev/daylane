import { contactDetail, contactSummary } from "../../testing/mock-commands";
import {
  addressLines,
  avatarHue,
  birthdayLabel,
  folderName,
  initials,
  phoneEntries,
  roleLine,
  secondaryLine,
  webLink,
} from "./contact-format";

describe("initials", () => {
  it("nimmt erstes und letztes Wort, ohne Titel", () => {
    expect(initials("Anna Berger")).toBe("AB");
    expect(initials("Dr. Renée Müller")).toBe("RM");
    expect(initials("Hans Peter von Wedel")).toBe("HW");
    expect(initials("Mama")).toBe("M");
  });

  it("liest „Nachname, Vorname“ richtig herum", () => {
    expect(initials("Müller, Renée")).toBe("RM");
  });

  it("nimmt bei Mailadressen und ohne Namen nur einen Buchstaben", () => {
    expect(initials("it-service@example.org")).toBe("I");
    expect(initials("ärger@example.org")).toBe("Ä");
    expect(initials(null)).toBe("?");
    expect(initials("  ")).toBe("?");
    expect(initials("(Zahnarzt) 030")).toBe("Z0");
  });
});

describe("avatarHue", () => {
  it("ist je ID fest und liegt im Farbkreis", () => {
    expect(avatarHue("ct-anna")).toBe(avatarHue("ct-anna"));
    expect(avatarHue("ct-anna")).not.toBe(avatarHue("ct-jonas"));
    for (const id of ["", "a", "ct-anna", "AAMkAGI2…="]) {
      expect(avatarHue(id)).toBeGreaterThanOrEqual(0);
      expect(avatarHue(id)).toBeLessThan(360);
    }
  });
});

describe("addressLines", () => {
  it("schreibt Straße, PLZ und Ort, Land", () => {
    expect(
      addressLines({
        street: "Lindenstraße 5\nHinterhaus",
        postalCode: "21335",
        city: "Lüneburg",
        countryOrRegion: "Deutschland",
      }),
    ).toEqual(["Lindenstraße 5", "Hinterhaus", "21335 Lüneburg", "Deutschland"]);
  });

  it("lässt leere Teile weg", () => {
    expect(addressLines({ city: "Köln", street: " " })).toEqual(["Köln"]);
    expect(addressLines({})).toEqual([]);
    expect(addressLines(null)).toEqual([]);
  });
});

describe("birthdayLabel", () => {
  it("schreibt den Tag mit Jahr", () => {
    expect(birthdayLabel("1985-04-12")).toBe("12. April 1985");
    expect(birthdayLabel("1938-11-30")).toBe("30. November 1938");
  });

  it("lässt das Platzhalterjahr von Outlook weg", () => {
    expect(birthdayLabel("1604-07-21")).toBe("21. Juli");
  });

  it("ignoriert Unsinn", () => {
    expect(birthdayLabel(null)).toBeNull();
    expect(birthdayLabel("12.04.1985")).toBeNull();
    expect(birthdayLabel("1985-02-30")).toBeNull();
  });
});

describe("webLink", () => {
  it("ergänzt https und lehnt fremde Schemata ab", () => {
    expect(webLink("www.example.org")).toBe("https://www.example.org");
    expect(webLink("http://example.org/a")).toBe("http://example.org/a");
    expect(webLink("javascript:alert(1)")).toBeNull();
    expect(webLink("file:///etc/passwd")).toBeNull();
    expect(webLink("  ")).toBeNull();
  });
});

describe("phoneEntries", () => {
  it("nennt Mobil zuerst, dann geschäftlich und privat", () => {
    const phones = phoneEntries(
      contactDetail({ mobilePhone: "0171", businessPhones: ["030 1", " "], homePhones: ["040 2"] }),
    );
    expect(phones).toEqual([
      { label: "Mobil", number: "0171" },
      { label: "Geschäftlich", number: "030 1" },
      { label: "Privat", number: "040 2" },
    ]);
  });
});

describe("roleLine und folderName", () => {
  it("setzt Position, Abteilung und Firma zusammen", () => {
    expect(roleLine({ jobTitle: "Vertrieb", department: "Nord", companyName: "Krämer" })).toBe(
      "Vertrieb, Nord · Krämer",
    );
    expect(roleLine({ jobTitle: null, companyName: "Krämer" })).toBe("Krämer");
    expect(roleLine({ jobTitle: null, companyName: null })).toBe("");
  });

  it("nennt den Standardordner „Kontakte“", () => {
    expect(folderName({ id: "a", name: null, isDefault: true, contactCount: 0 })).toBe("Kontakte");
    expect(folderName({ id: "b", name: "Familie", isDefault: false, contactCount: 0 })).toBe("Familie");
  });
});

describe("secondaryLine", () => {
  it("nimmt die Mailadresse, sonst Position und Firma, nie den Namen doppelt", () => {
    expect(secondaryLine(contactSummary())).toBe("anna.berger@example.org");
    expect(secondaryLine(contactSummary({ email: null }))).toBe(
      "Projektleiterin · Nordlicht Planung GmbH",
    );
    expect(
      secondaryLine(
        contactSummary({ name: "Praxis", email: null, jobTitle: null, companyName: "Praxis" }),
      ),
    ).toBe("");
    expect(
      secondaryLine(contactSummary({ name: "a@example.org", email: "a@example.org", jobTitle: null, companyName: null })),
    ).toBe("");
  });
});

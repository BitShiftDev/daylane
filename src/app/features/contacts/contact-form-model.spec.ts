import { contactDetail } from "../../testing/mock-commands";
import {
  automaticDisplayName,
  emailError,
  initialModel,
  isPlausibleAddress,
  toContactInput,
} from "./contact-form-model";

describe("Kontaktformular-Modell", () => {
  it("beginnt beim Anlegen leer im gewählten Ordner", () => {
    const model = initialModel({ mode: "create", folderId: "cf-family" });
    expect(model.folderId).toBe("cf-family");
    expect(model.givenName).toBe("");
    expect(initialModel({ mode: "create", folderId: null }).folderId).toBe("");
  });

  it.each([
    { name: "Anna Maria Berger", givenName: "Anna Maria", surname: "Berger" },
    { name: "Berger, Anna", givenName: "Anna", surname: "Berger" },
    { name: "Anna", givenName: "Anna", surname: "" },
    { name: "anna@example.org", givenName: "", surname: "" },
    { name: null, givenName: "", surname: "" },
  ])("beginnt für jemanden aus einer Mail mit Name und Adresse: $name", ({ name, givenName, surname }) => {
    const model = initialModel({
      mode: "create",
      folderId: null,
      prefill: { name, address: "anna@example.org" },
    });
    expect(model).toMatchObject({ givenName, surname, email1: "anna@example.org" });
  });

  it("übernimmt beim Bearbeiten Adressen, Nummern und Anschriften", () => {
    const model = initialModel({
      mode: "edit",
      contact: contactDetail({
        emailAddresses: [
          { name: "Anna Berger", address: "anna@example.org" },
          { name: null, address: "a.berger@example.org" },
        ],
        businessPhones: ["030 1", "030 2"],
        homeAddress: { city: "Köln" },
        birthday: "1990-02-28",
      }),
    });
    expect([model.email1, model.email2, model.email3]).toEqual([
      "anna@example.org",
      "a.berger@example.org",
      "",
    ]);
    expect([model.businessPhone1, model.businessPhone2]).toEqual(["030 1", "030 2"]);
    expect(model.homeAddress).toEqual({ street: "", postalCode: "", city: "Köln", state: "", countryOrRegion: "" });
    expect(model.birthday).toBe("1990-02-28");
  });

  it("lässt den Anzeigenamen dem Namen folgen, wenn er ihm entspricht", () => {
    const follows = initialModel({ mode: "edit", contact: contactDetail({ displayName: "Anna Berger" }) });
    expect(follows.displayName).toBe("");
    const own = initialModel({ mode: "edit", contact: contactDetail({ displayName: "Anni (Büro)" }) });
    expect(own.displayName).toBe("Anni (Büro)");
  });

  it("ergibt den Anzeigenamen aus Name, Firma oder Mailadresse", () => {
    const empty = initialModel({ mode: "create", folderId: null });
    expect(automaticDisplayName({ ...empty, givenName: " Anna ", surname: "Berger" })).toBe("Anna Berger");
    expect(automaticDisplayName({ ...empty, companyName: "Praxis am Ring" })).toBe("Praxis am Ring");
    expect(automaticDisplayName({ ...empty, email2: "b@example.org" })).toBe("b@example.org");
    expect(automaticDisplayName(empty)).toBe("");
  });

  it("schickt nur gefüllte Adressen und Nummern und den Ordner nur beim Anlegen", () => {
    const model = {
      ...initialModel({ mode: "create", folderId: "cf-family" }),
      givenName: " Lena ",
      email1: "",
      email2: " lena@example.org ",
      homePhone2: "0221 1",
      businessAddress: { street: "", postalCode: "50667", city: " Köln ", state: "", countryOrRegion: "" },
    };
    const input = toContactInput(model, "create");
    expect(input.folderId).toBe("cf-family");
    expect(input.givenName).toBe("Lena");
    expect(input.emailAddresses).toEqual(["lena@example.org"]);
    expect(input.homePhones).toEqual(["0221 1"]);
    expect(input.businessPhones).toEqual([]);
    expect(input.businessAddress).toEqual({ postalCode: "50667", city: "Köln" });
    expect(toContactInput(model, "edit").folderId).toBeNull();
  });

  it("prüft Mailadressen wie der Kern", () => {
    expect(isPlausibleAddress("a@example.org")).toBe(true);
    for (const bad of ["a@example", "@example.org", "a b@example.org", "a@.org", "a@b@c.org"]) {
      expect(isPlausibleAddress(bad)).toBe(false);
    }
    expect(emailError("  ")).toBeUndefined();
    expect(emailError("kein-at")).toBe("„kein-at“ ist keine gültige Mailadresse.");
  });
});

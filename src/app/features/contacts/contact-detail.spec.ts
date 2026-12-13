import { render, screen } from "@testing-library/angular";

import { contactDetail } from "../../testing/mock-commands";
import { ContactDetailPanel } from "./contact-detail";

describe("ContactDetailPanel", () => {
  it("zeigt Name, Position, Mail, Telefon, Arbeit, Anschrift, Geburtstag und Notizen", async () => {
    await render(ContactDetailPanel, {
      inputs: {
        contact: contactDetail({
          title: "Dr.",
          officeLocation: "Berlin, 3. OG",
          businessAddress: { street: "Friedrichstraße 112", postalCode: "10117", city: "Berlin" },
          birthday: "1985-04-12",
          categories: ["Kundin"],
          personalNotes: "Erste Zeile\nZweite Zeile",
        }),
        folderName: "Kontakte",
      },
    });

    expect(screen.getByRole("heading", { name: "Anna Berger" })).toBeTruthy();
    expect(screen.getByText("Dr. Anna Berger")).toBeTruthy();
    expect(screen.getByText("Projektleiterin, Projektleitung · Nordlicht Planung GmbH")).toBeTruthy();
    expect(screen.getByRole("button", { name: "anna.berger@example.org" })).toBeTruthy();
    expect(screen.getByText("+49 171 5550123").nextElementSibling?.textContent).toBe("Mobil");
    expect(screen.getByText("+49 30 1234567-12").nextElementSibling?.textContent).toBe(
      "Geschäftlich",
    );
    expect(screen.getByText("Berlin, 3. OG")).toBeTruthy();
    expect(screen.getByText("10117 Berlin")).toBeTruthy();
    expect(screen.getByText("12. April 1985")).toBeTruthy();
    expect(screen.getByText("Kundin")).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Notizen" })).toBeTruthy();
    expect(screen.getByText(/Erste Zeile/).textContent).toBe("Erste Zeile\nZweite Zeile");
  });

  it("lässt leere Abschnitte weg", async () => {
    await render(ContactDetailPanel, {
      inputs: {
        contact: contactDetail({
          name: "Zahnarztpraxis Sonnenweg",
          givenName: null,
          surname: null,
          emailAddresses: [],
          businessPhones: [],
          mobilePhone: null,
          companyName: null,
          department: null,
          jobTitle: null,
        }),
      },
    });

    expect(screen.queryByRole("button", { name: /Mail schreiben/ })).toBeNull();
    expect(screen.queryByRole("img", { name: "Telefon" })).toBeNull();
    expect(screen.queryByRole("img", { name: "Arbeit" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Notizen" })).toBeNull();
  });

  it("schreibt eine Mail an die erste oder die angeklickte Adresse", async () => {
    const compose = vi.fn();
    await render(ContactDetailPanel, {
      inputs: {
        contact: contactDetail({
          emailAddresses: [
            { name: "Anna Berger", address: "anna.berger@example.org" },
            { name: null, address: "anna@privat.example" },
          ],
        }),
      },
      on: { compose },
    });

    screen.getByRole("button", { name: /Mail schreiben/ }).click();
    screen.getByRole("button", { name: "anna@privat.example" }).click();

    expect(compose.mock.calls).toEqual([
      [{ name: "Anna Berger", address: "anna.berger@example.org" }],
      [{ name: "Anna Berger", address: "anna@privat.example" }],
    ]);
  });

  it("öffnet nur Webseiten mit http oder https", async () => {
    const linkOpened = vi.fn();
    const { rerender } = await render(ContactDetailPanel, {
      inputs: { contact: contactDetail({ businessHomePage: "www.nordlicht.example" }) },
      on: { linkOpened },
    });

    screen.getByRole("button", { name: "www.nordlicht.example" }).click();
    expect(linkOpened).toHaveBeenCalledWith("https://www.nordlicht.example");

    await rerender({
      inputs: { contact: contactDetail({ businessHomePage: "javascript:alert(1)" }) },
    });
    expect(screen.queryByRole("button", { name: "javascript:alert(1)" })).toBeNull();
    expect(screen.getByText("javascript:alert(1)")).toBeTruthy();
  });

  it("zeigt den Geburtstag ohne Platzhalterjahr", async () => {
    await render(ContactDetailPanel, {
      inputs: { contact: contactDetail({ birthday: "1604-07-21" }) },
    });
    expect(screen.getByText("21. Juli")).toBeTruthy();
  });
});

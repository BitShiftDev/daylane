import { render, screen } from "@testing-library/angular";

import { message } from "../../testing/mock-commands";
import { InboxList } from "./inbox-list";

describe("InboxList", () => {
  it("zeigt einen Hinweis, solange keine Mails da sind", async () => {
    await render(InboxList, { inputs: { messages: [] } });

    expect(screen.getByText("Noch keine Mails abgerufen.")).toBeTruthy();
  });

  it("zeigt Absender, Betreff, Vorschau und Empfangszeit", async () => {
    await render(InboxList, { inputs: { messages: [message()] } });

    expect(screen.getByText("Anna Berger")).toBeTruthy();
    expect(screen.getByText("Abstimmung Projektplan Q1")).toBeTruthy();
    expect(screen.getByText("Hallo zusammen, anbei der Entwurf.")).toBeTruthy();
    const time = screen.getByText((_, el) => el?.tagName === "TIME");
    expect(time.getAttribute("datetime")).toBe("2026-12-08T07:42:10Z");
    expect(time.textContent).toContain("2026");
  });

  it("hebt ungelesene Mails hervor", async () => {
    await render(InboxList, {
      inputs: {
        messages: [
          message({ id: "neu", subject: "Neu", isRead: false }),
          message({ id: "alt", subject: "Gelesen", isRead: true }),
        ],
      },
    });

    expect(screen.getByText("Neu").closest("li")?.classList).toContain("unread");
    expect(screen.getByText("Gelesen").closest("li")?.classList).not.toContain(
      "unread",
    );
  });

  it("ersetzt fehlende Angaben durch Platzhalter", async () => {
    await render(InboxList, {
      inputs: {
        messages: [
          message({ fromName: null, fromAddress: "nur@adresse.example", subject: "" }),
          message({ id: "leer", fromName: null, fromAddress: null, receivedAt: null }),
        ],
      },
    });

    expect(screen.getByText("nur@adresse.example")).toBeTruthy();
    expect(screen.getByText("(kein Betreff)")).toBeTruthy();
    expect(screen.getByText("Unbekannter Absender")).toBeTruthy();
  });
});

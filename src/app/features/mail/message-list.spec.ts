import { render, screen } from "@testing-library/angular";

import { message } from "../../testing/mock-commands";
import { MessageList } from "./message-list";

const NOW = new Date("2026-12-10T12:00:00Z");

describe("MessageList", () => {
  it("zeigt einen Hinweis bei leerem Ordner", async () => {
    await render(MessageList, { inputs: { messages: [], now: NOW } });

    expect(screen.getByText("Keine Mails in diesem Ordner.")).toBeTruthy();
  });

  it("zeigt Absender, Betreff, Vorschau und Empfangszeit", async () => {
    await render(MessageList, { inputs: { messages: [message()], now: NOW } });

    expect(await screen.findByText("Anna Berger")).toBeTruthy();
    expect(screen.getByText(/Abstimmung Projektplan Q1/)).toBeTruthy();
    expect(screen.getByText("Hallo zusammen, anbei der Entwurf.")).toBeTruthy();
    const time = screen.getByText((_, el) => el?.tagName === "TIME");
    expect(time.getAttribute("datetime")).toBe("2026-12-08T07:42:10Z");
    expect(time.textContent).toMatch(/^Di\.?$/);
  });

  it("hebt ungelesene Mails hervor und benennt sie für Screenreader", async () => {
    await render(MessageList, {
      inputs: {
        messages: [
          message({ id: "neu", subject: "Neu", isRead: false }),
          message({ id: "alt", subject: "Gelesen", isRead: true }),
        ],
        now: NOW,
      },
    });

    const unread = (await screen.findByText(/Neu/)).closest("button");
    const read = screen.getByText(/Gelesen/).closest("button");
    expect(unread?.classList).toContain("unread");
    expect(unread?.textContent).toContain("Ungelesen:");
    expect(read?.classList).not.toContain("unread");
  });

  it("zeigt Anhang und Markierung als benannte Symbole", async () => {
    await render(MessageList, {
      inputs: {
        messages: [message({ hasAttachments: true, isFlagged: true })],
        now: NOW,
      },
    });

    expect(await screen.findByRole("img", { name: "Mit Anhang" })).toBeTruthy();
    expect(screen.getByRole("img", { name: "Markiert" })).toBeTruthy();
  });

  it("ersetzt fehlende Angaben durch Platzhalter", async () => {
    await render(MessageList, {
      inputs: {
        messages: [
          message({ fromName: null, fromAddress: null, subject: null, receivedAt: null }),
        ],
        now: NOW,
      },
    });

    expect(await screen.findByText("Unbekannter Absender")).toBeTruthy();
    expect(screen.getByText(/\(kein Betreff\)/)).toBeTruthy();
  });

  it("meldet die gewählte Mail und markiert sie", async () => {
    const selected = vi.fn();
    await render(MessageList, {
      inputs: { messages: [message()], selectedId: "msg-1", now: NOW },
      on: { selected },
    });

    const button = (await screen.findByText("Anna Berger")).closest("button")!;
    button.click();

    expect(selected).toHaveBeenCalledWith("msg-1");
    expect(button.getAttribute("aria-current")).toBe("true");
  });
});

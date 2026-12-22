import { render, screen } from "@testing-library/angular";

import { entry, message } from "../../testing/mock-commands";
import { MessageList } from "./message-list";

const NOW = new Date("2026-12-10T12:00:00Z");

describe("MessageList", () => {
  it("zeigt einen Hinweis bei leerem Ordner", async () => {
    await render(MessageList, { inputs: { entries: [], now: NOW } });

    expect(screen.getByText("Keine Mails in diesem Ordner")).toBeTruthy();
  });

  it("zeigt Absender, Betreff, Vorschau und Empfangszeit", async () => {
    await render(MessageList, { inputs: { entries: [entry()], now: NOW } });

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
        entries: [
          entry(message({ id: "neu", subject: "Neu", isRead: false })),
          entry(message({ id: "alt", subject: "Gelesen", isRead: true })),
        ],
        now: NOW,
      },
    });

    const unread = (await screen.findByText(/Neu/)).closest<HTMLElement>('[role="option"]');
    const read = screen.getByText(/Gelesen/).closest<HTMLElement>('[role="option"]');
    expect(unread?.classList).toContain("unread");
    expect(unread?.textContent).toContain("Ungelesen:");
    expect(read?.classList).not.toContain("unread");
  });

  it("zeigt Anhang und Markierung als benannte Symbole", async () => {
    await render(MessageList, {
      inputs: {
        entries: [entry(message({ hasAttachments: true, isFlagged: true }))],
        now: NOW,
      },
    });

    expect(await screen.findByRole("img", { name: "Mit Anhang" })).toBeTruthy();
    expect(screen.getByRole("img", { name: "Markiert" })).toBeTruthy();
  });

  it("ersetzt fehlende Angaben durch Platzhalter", async () => {
    await render(MessageList, {
      inputs: {
        entries: [
          entry(message({ fromName: null, fromAddress: null, subject: null, receivedAt: null })),
        ],
        now: NOW,
      },
    });

    expect(await screen.findByText("Unbekannter Absender")).toBeTruthy();
    expect(screen.getByText(/\(kein Betreff\)/)).toBeTruthy();
  });

  it("zeigt bei Konversationen die Zahl der Mails und den Betreff ohne „AW:“", async () => {
    await render(MessageList, {
      inputs: {
        entries: [
          entry(message({ subject: "AW: Abstimmung Projektplan Q1", isRead: true }), {
            key: "conv-1",
            messageCount: 3,
            unreadCount: 1,
            hasAttachments: true,
          }),
        ],
        now: NOW,
      },
    });

    const row = (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!;
    expect(row.querySelector(".count")?.textContent).toBe("3 Mails");
    expect(row.querySelector(".subject")?.textContent).toContain("Abstimmung Projektplan Q1");
    expect(row.querySelector(".subject")?.textContent).not.toContain("AW:");
    expect(row.classList).toContain("unread");
    expect(screen.getByRole("img", { name: "Mit Anhang" })).toBeTruthy();
  });

  it("zeigt bei einzelnen Mails weder Zahl noch gekürzten Betreff", async () => {
    await render(MessageList, {
      inputs: { entries: [entry(message({ subject: "AW: Frage" }))], now: NOW },
    });

    const row = (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!;
    expect(row.querySelector(".count")).toBeNull();
    expect(row.querySelector(".subject")?.textContent).toContain("AW: Frage");
  });

  it("meldet die gewählte Mail und markiert sie", async () => {
    const selected = vi.fn();
    await render(MessageList, {
      inputs: { entries: [entry()], selectedKey: "msg-1", now: NOW },
      on: { selected },
    });

    const button = (await screen.findByText("Anna Berger")).closest<HTMLElement>('[role="option"]')!;
    button.click();

    expect(selected).toHaveBeenCalledWith("msg-1");
    expect(button.getAttribute("aria-selected")).toBe("true");
  });

  it("ist eine Listbox mit Mehrfachauswahl, benannt durch die Überschrift", async () => {
    const { container } = await render(
      `<h2 id="titel">Posteingang</h2>
       <app-message-list [entries]="entries" [now]="now" labelledBy="titel" />`,
      {
        imports: [MessageList],
        componentProperties: {
          entries: [
            entry(message({ id: "a", fromName: "Anna Berger" })),
            entry(message({ id: "b", fromName: "Bernd Ott" })),
          ],
          now: NOW,
        },
      },
    );

    const listbox = await screen.findByRole("listbox", { name: "Posteingang" });
    expect(listbox.getAttribute("aria-multiselectable")).toBe("true");
    const options = screen.getAllByRole("option");
    expect(options.map((o) => o.getAttribute("aria-posinset"))).toEqual(["1", "2"]);
    expect(options.every((o) => o.getAttribute("aria-setsize") === "2")).toBe(true);
    // Keine Knöpfe in den Zeilen: Eine Option darf nichts Bedienbares enthalten.
    expect(container.querySelectorAll("[role=option] button")).toHaveLength(0);
  });

  it("markiert die offene Zeile oder die Mehrfachauswahl als ausgewählt", async () => {
    const entries = [
      entry(message({ id: "a", fromName: "Anna Berger" })),
      entry(message({ id: "b", fromName: "Bernd Ott" })),
      entry(message({ id: "c", fromName: "Carla Diaz" })),
    ];
    const { rerender } = await render(MessageList, {
      inputs: { entries, selectedKey: "b", now: NOW },
    });

    const selected = () =>
      screen
        .getAllByRole("option")
        .filter((o) => o.getAttribute("aria-selected") === "true")
        .map((o) => o.dataset["key"]);
    await screen.findAllByRole("option");
    expect(selected()).toEqual(["b"]);

    await rerender({ inputs: { checkedKeys: new Set(["a", "c"]) }, partialUpdate: true });
    expect(selected()).toEqual(["a", "c"]);
  });

  it("lässt per Tab genau eine Zeile erreichen, die offene bzw. zuletzt fokussierte", async () => {
    const entries = [
      entry(message({ id: "a", fromName: "Anna Berger" })),
      entry(message({ id: "b", fromName: "Bernd Ott" })),
      entry(message({ id: "c", fromName: "Carla Diaz" })),
    ];
    const { fixture, rerender } = await render(MessageList, { inputs: { entries, now: NOW } });

    const tabbable = () =>
      screen
        .getAllByRole("option")
        .filter((o) => o.getAttribute("tabindex") === "0")
        .map((o) => o.dataset["key"]);
    await screen.findAllByRole("option");
    expect(tabbable()).toEqual(["a"]);

    await rerender({ inputs: { selectedKey: "b" }, partialUpdate: true });
    expect(tabbable()).toEqual(["b"]);

    screen.getByText("Carla Diaz").closest<HTMLElement>('[role="option"]')!.focus();
    await fixture.whenStable();
    expect(tabbable()).toEqual(["c"]);

    // Bei einer Mehrfachauswahl gibt es keine offene Zeile; die fokussierte bleibt erreichbar.
    await rerender({ inputs: { selectedKey: null }, partialUpdate: true });
    expect(tabbable()).toEqual(["c"]);
  });

  describe("Abschnitte", () => {
    const entries = [
      entry(message({ id: "a", fromName: "Anna Berger", receivedAt: "2026-12-10T08:00:00Z" })),
      entry(message({ id: "b", fromName: "Bernd Ott", receivedAt: "2026-12-10T07:00:00Z" })),
      entry(message({ id: "c", fromName: "Carla Diaz", receivedAt: "2026-12-09T10:00:00Z" })),
      entry(message({ id: "d", fromName: "Dora Klein", receivedAt: "2026-12-01T10:00:00Z" })),
    ];

    it("gliedert nach Heute, Gestern und Älter, ohne die Überschriften mitzuzählen", async () => {
      const { container } = await render(MessageList, {
        inputs: { entries, now: NOW, sectioned: true },
      });
      await screen.findByText("Anna Berger");

      expect([...container.querySelectorAll("li")].map((li) => li.dataset["key"] ?? li.textContent)).toEqual([
        "Heute", "a", "b", "Gestern", "c", "Älter", "d",
      ]);
      const options = screen.getAllByRole("option");
      expect(options.map((o) => o.getAttribute("aria-posinset"))).toEqual(["1", "2", "3", "4"]);
      // Unter „Gestern“ steht die Uhrzeit statt des Wochentags.
      expect(options[2].querySelector("time")?.textContent).toMatch(/^\d\d:\d\d$/);
    });

    it("verzichtet auf Überschriften, wenn alles älter ist oder die Reihenfolge nicht passt", async () => {
      const { container, rerender } = await render(MessageList, {
        inputs: { entries: [entries[3]], now: NOW, sectioned: true },
      });
      await screen.findByText("Dora Klein");
      expect(container.querySelector(".section")).toBeNull();

      await rerender({ inputs: { entries, sectioned: false }, partialUpdate: true });
      expect(container.querySelector(".section")).toBeNull();
    });
  });

  it("bietet Schnellaktionen nur an, wo sie gehen", async () => {
    const { container, rerender } = await render(MessageList, {
      inputs: { entries: [entry()], now: NOW, archiveId: "archive-id", trashId: "trash-id" },
    });
    await screen.findByText("Anna Berger");
    const titles = () => [...container.querySelectorAll<HTMLElement>(".quick > span")].map((q) => q.title);
    expect(titles()).toEqual(["Kennzeichnen (Einfg)", "Archivieren (E)", "Löschen (Entf)"]);

    await rerender({ inputs: { archiveId: null, trashId: "inbox-id" }, partialUpdate: true });
    expect(titles()).toEqual(["Kennzeichnen (Einfg)"]);

    await rerender({ inputs: { checkedKeys: new Set(["x", "y"]) }, partialUpdate: true });
    expect(titles()).toEqual([]);
  });
});

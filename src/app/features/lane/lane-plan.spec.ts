import { DeferBlockBehavior } from "@angular/core/testing";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  detail,
  message,
  status,
} from "../../testing/mock-commands";
import { LaneMail } from "./lane-mail";
import type { MailPlan } from "./plan-api";

const at = (day: number, hour: number, minute = 0) => new Date(2026, 11, day, hour, minute);
const utc = (date: Date) => date.toISOString().replace(".000Z", "Z");

const mail = (id: string, name: string, subject: string) =>
  conversation(
    message({
      id,
      conversationId: `conv-${id}`,
      subject,
      fromName: name,
      fromAddress: `${name.toLowerCase()}@example.org`,
      receivedAt: "2026-12-21T09:00:00Z",
      isRead: true,
    }),
  );
const PLAN = mail("plan", "Anna", "Projektplan");
const LUNCH = mail("lunch", "Carla", "Mittagessen");

/** Einplanen von der Liste bis zum Zettel auf der Spur, mit nachgebautem Rust-Kern. */
describe("Mails einplanen", () => {
  let commands: MockCommands;
  let plans: Map<string, string>;
  let inbox: (typeof PLAN)[];

  beforeEach(() => {
    vi.useFakeTimers({ now: at(22, 10, 20), toFake: ["Date"] });
    localStorage.clear();
    plans = new Map();
    inbox = [PLAN, LUNCH];
    commands = new MockCommands()
      .returns("auth_status", status({ account: ACCOUNT }))
      .returns("mail_folders", FOLDERS)
      .handles("folder_conversations", () => inbox)
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("message_detail", detail())
      .returns("outbox_items", [])
      .returns("mail_changes", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendar_changes", [])
      .returns("calendars", [
        { id: "cal", name: "Kalender", color: "auto", hexColor: null, isDefault: true, canEdit: true, teamsMeetings: true },
      ])
      .returns("calendar_events", {
        events: [
          {
            id: "evt-1",
            calendarId: "cal",
            subject: "Kundentermin",
            start: at(22, 11).toISOString(),
            end: at(22, 12).toISOString(),
            isAllDay: false,
            location: null,
            showAs: "busy",
            responseStatus: "organizer",
            isCancelled: false,
            isRecurring: false,
            isOnlineMeeting: false,
            isOrganizer: true,
            isPrivate: false,
            isPending: false,
          },
        ],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      })
      .handles("mail_plans", () =>
        [...plans].flatMap(([messageId, start]): MailPlan[] => {
          const latest = inbox.find((c) => c.latest.id === messageId)?.latest;
          return latest ? [{ ...latest, messageId, start }] : [];
        }),
      )
      .handles("plan_mail", (args) => {
        plans.set(args["messageId"] as string, args["start"] as string);
        return null;
      })
      .handles("unplan_mail", (args) => {
        plans.delete(args["messageId"] as string);
        return null;
      })
      .handles("apply_mail_action", (args) => {
        const ids = args["messageIds"] as string[];
        const back = (args["action"] as { folderId?: string }).folderId === "inbox-id";
        if (back) {
          inbox = [PLAN, LUNCH];
        } else {
          inbox = inbox.filter((c) => !ids.includes(c.latest.id));
          ids.forEach((id) => plans.delete(id));
        }
        return ids.length;
      });
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
    vi.useRealTimers();
  });

  async function open() {
    const { fixture } = await render(LaneMail, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await screen.findByRole("button", { name: /^Kundentermin/ });
    await fixture.whenStable();
    return fixture;
  }

  const row = (subject: string) =>
    [...document.querySelectorAll<HTMLElement>("[data-key]")].find((el) =>
      el.textContent!.includes(subject),
    );
  const slip = (name: string | RegExp) => screen.queryByRole("button", { name });
  const press = (key: string) =>
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }),
    );

  /** Zieht `source` auf die Stelle `share` (0 bis 1) der Spur. */
  function dragTo(source: Element, share: number) {
    const track = document.querySelector(".track")!;
    vi.spyOn(track, "getBoundingClientRect").mockReturnValue({ left: 0, width: 1200 } as DOMRect);
    const store = new Map<string, string>();
    const dataTransfer = {
      setData: (type: string, value: string) => store.set(type, value),
      getData: (type: string) => store.get(type) ?? "",
      setDragImage: () => undefined,
      get types() {
        return [...store.keys()];
      },
    };
    // jsdom kennt kein `DragEvent`; Zeiger und Daten kommen deshalb von Hand dazu.
    const send = (target: Element, type: string) => {
      const event = new Event(type, { bubbles: true, cancelable: true });
      fireEvent(target, Object.assign(event, { clientX: share * 1200, dataTransfer }));
      return event;
    };
    send(source, "dragstart");
    const over = send(track, "dragover");
    send(track, "drop");
    return over.defaultPrevented;
  }

  it("schlägt Lücken vor und legt die Mail mit einer Ziffer dorthin", async () => {
    const fixture = await open();
    row("Projektplan")!.click();
    await fixture.whenStable();

    const list = screen.getByRole("list", { name: "Wann kümmerst du dich darum?" });
    expect(within(list).getAllByRole("button").map((b) => b.querySelector("b")!.textContent)).toEqual([
      "Heute, 10:30",
      "Heute, 12:00",
      "Morgen, 08:00",
      "Donnerstag, 08:00",
    ]);
    expect(list.textContent).toContain("nach „Kundentermin“, 6 Std. frei");

    press("2");
    await fixture.whenStable();

    expect(commands.calls.find((c) => c.cmd === "plan_mail")?.args).toEqual({
      messageId: "plan",
      start: utc(at(22, 12)),
    });
    expect(screen.queryByRole("article")).toBeNull();
    expect(row("Projektplan")).toBeUndefined();
    expect(document.activeElement).toBe(row("Mittagessen"));
    expect(slip("Mail von Anna: Projektplan, eingeplant für 12:00 Uhr")).toBeTruthy();
    expect(screen.getByText("„Projektplan“ liegt heute um 12:00")).toBeTruthy();

    press("z");
    await fixture.whenStable();
    expect(row("Projektplan")).toBeTruthy();
    expect(slip(/^Mail von Anna/)).toBeNull();
  });

  it("nimmt eine Zeile und einen Zettel an, die man auf die Spur zieht", async () => {
    const fixture = await open();
    // Die Spur reicht von 7 bis 19 Uhr: Die Mitte ist 13 Uhr.
    expect(dragTo(row("Mittagessen")!.closest("li")!, 0.5)).toBe(true);
    await fixture.whenStable();
    expect(plans.get("lunch")).toBe(utc(at(22, 13)));

    dragTo(slip(/^Mail von Carla/)!.closest(".slip")!, 0.75);
    await fixture.whenStable();
    expect(plans.get("lunch")).toBe(utc(at(22, 16)));
    await screen.findByText("„Mittagessen“ liegt heute um 16:00");
    // „Rückgängig“ führt zum vorigen Platz, nicht zurück in die Liste.
    press("z");
    await fixture.whenStable();
    expect(plans.get("lunch")).toBe(utc(at(22, 13)));

    // In die Vergangenheit geht es nicht; es wird die nächste Viertelstunde.
    dragTo(slip(/^Mail von Carla/)!.closest(".slip")!, 0.1);
    await fixture.whenStable();
    expect(plans.get("lunch")).toBe(utc(at(22, 10, 30)));
  });

  it("öffnet einen Zettel, erledigt die Mail und gibt ihr mit „Rückgängig“ den Platz zurück", async () => {
    plans.set("plan", utc(at(22, 9)));
    const fixture = await open();
    slip("Mail von Anna: Projektplan, eingeplant für 09:00 Uhr, fällig")!.click();
    await fixture.whenStable();
    expect(screen.getByText("Liegt heute um 09:00.")).toBeTruthy();
    press("Escape");
    await fixture.whenStable();
    expect(document.activeElement).toBe(slip(/^Mail von Anna/));

    slip(/^Mail von Anna/)!.click();
    await fixture.whenStable();
    press("e");
    await fixture.whenStable();
    expect(slip(/^Mail von Anna/)).toBeNull();
    expect(plans.size).toBe(0);

    press("z");
    await fixture.whenStable();
    expect(plans.get("plan")).toBe(utc(at(22, 9)));
    expect(row("Projektplan")).toBeUndefined();
  });

  it("legt eine Mail zurück zu „Angekommen“", async () => {
    plans.set("plan", utc(at(23, 9)));
    const fixture = await open();
    expect(row("Projektplan")).toBeUndefined();
    plans.set("plan", utc(at(22, 15)));
    await commands.emit("mail-changes", null);
    await fixture.whenStable();
    slip(/^Mail von Anna/)!.click();
    await fixture.whenStable();
    screen.getByRole("button", { name: "Zurück zu „Angekommen“" }).click();
    await fixture.whenStable();
    expect(plans.size).toBe(0);
    press("Escape");
    await fixture.whenStable();
    expect(row("Projektplan")).toBeTruthy();
  });

  it("holt am nächsten Tag zurück, was nicht erledigt wurde", async () => {
    plans.set("plan", utc(at(21, 15)));
    await open();
    expect(row("Projektplan")).toBeTruthy();
    expect(slip(/^Mail von Anna/)).toBeNull();
  });

  it("nimmt auch eine andere Zeit, aber keine vergangene", async () => {
    const fixture = await open();
    row("Projektplan")!.click();
    await fixture.whenStable();
    const [day, time] = [screen.getByLabelText("Tag"), screen.getByLabelText("Uhrzeit")] as HTMLInputElement[];
    expect([day.value, time.value]).toEqual(["2026-12-23", "09:00"]);
    day.value = "2026-12-22";
    screen.getByRole("button", { name: "Einplanen", hidden: true }).click();
    await fixture.whenStable();
    expect(screen.getByText("Dieser Zeitpunkt ist schon vorbei.")).toBeTruthy();
    expect(plans.size).toBe(0);

    time.value = "20:15";
    screen.getByRole("button", { name: "Einplanen", hidden: true }).click();
    await fixture.whenStable();
    expect(plans.get("plan")).toBe(utc(at(22, 20, 15)));
    // Die Spur reicht dafür weiter in den Abend.
    expect(slip(/20:15 Uhr/)).toBeTruthy();
  });

  it("zeigt die Mail wieder, wenn das Einplanen scheitert", async () => {
    const fixture = await open();
    commands.fails("plan_mail", { kind: "other", message: "kaputt" });
    row("Projektplan")!.click();
    await fixture.whenStable();
    press("1");
    await fixture.whenStable();
    expect(row("Projektplan")).toBeTruthy();
    expect(slip(/^Mail von Anna/)).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("kaputt");
  });

  it("fügt freie Zeiten in die Antwort ein", async () => {
    commands.returns("suggest_recipients", []).returns("save_draft", "draft-1");
    const fixture = await open();
    row("Projektplan")!.click();
    await fixture.whenStable();
    press("r");
    (await screen.findByRole("button", { name: "Freie Zeiten einfügen" })).click();
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Text der Mail" }).textContent).toBe(
        "Mir passt es am Dienstag, 22. Dezember, um 12:00 Uhr oder am Mittwoch, 23. Dezember, um 08:00 Uhr.",
      ),
    );
  });

  it("sagt, dass alles seinen Platz hat", async () => {
    inbox = [PLAN];
    plans.set("plan", utc(at(22, 15)));
    await open();
    expect(screen.getByText("Alles hat seinen Platz")).toBeTruthy();
    expect(screen.getByText(/^1 Mail liegt auf deiner Zeitspur/)).toBeTruthy();
  });
});

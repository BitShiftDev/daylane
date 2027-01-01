import { DeferBlockBehavior, TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  GOOGLE_ACCOUNT,
  MockCommands,
  folder,
  outboxItem,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { planLabel } from "../lane/plan-format";
import type { Layout } from "../settings/settings-api";
import { SettingsStore } from "../settings/settings-store";
import { Workspace } from "../workspace/workspace";
import type { OutboxItem } from "./mail-api";

describe.each<Layout>(["classic", "lane"])("Postausgang mit einem Google-Konto (%s)", (layout) => {
  let commands: MockCommands;

  async function open(items: Record<string, OutboxItem[]>) {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [GOOGLE_ACCOUNT, ACCOUNT] }))
      .returns("settings", settingsState({ general: { layout, introSeen: true } }))
      .returns("mail_folders", [folder({ id: "INBOX", name: "Posteingang", role: "inbox" })])
      .returns("mail_labels", [])
      .returns("folder_conversations", [])
      .returns("joint_conversations", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("sync_folder", 0)
      .returns("drafts", [])
      .handles("outbox_items", (_, id) => items[id!] ?? [])
      .returns("pending_changes", [])
      .returns("mail_plans", [])
      .returns("arrived_state", { since: "2026-12-01T00:00:00Z", doneFolderId: null, senders: [] })
      .returns("sync_calendar", { calendarsChanged: 0, eventsChanged: 0 })
      .returns("calendars", [])
      .returns("calendar_events", {
        events: [],
        syncedFrom: "2026-09-01T00:00:00Z",
        syncedUntil: "2028-01-01T00:00:00Z",
      });
    const { fixture } = await render(Workspace, {
      deferBlockBehavior: DeferBlockBehavior.Playthrough,
    });
    await TestBed.inject(SettingsStore).load();
    TestBed.inject(SessionStore).showAll();
    await fixture.whenStable();
  }

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  async function textOf(subject: string): Promise<HTMLElement> {
    const list = await screen.findByRole("list", { name: /^(Postausgang|Outbox)/ });
    return within(list).getByText(subject).closest("li")!;
  }

  const inHours = (hours: number) => {
    const at = new Date(Date.now() + hours * 3_600_000);
    at.setSeconds(20, 0);
    return at;
  };
  const limited = (at: Date) =>
    outboxItem({ attempts: 1, atSendLimit: true, lastError: "Limit", nextAttemptAt: at.toISOString() });

  it("nennt am Sendelimit den Grund und ab wann es weitergeht", async () => {
    const at = inHours(30);
    await open({ [GOOGLE_ACCOUNT.id]: [limited(at)] });
    const when = planLabel(new Date(at.getTime() + 40_000), new Date());
    const item = await textOf("Termin am Dienstag");
    expect(item.textContent).toContain(
      `Gmail nimmt gerade keine weiteren Mails an. Daylane sendet ${when} weiter.`,
    );
    expect(item.textContent).not.toContain("Wartet auf Verbindung");
    expect(item.querySelector("[title]")).toBeNull();
  });

  it("fragt bei offenem Ausgang je nach Anbieter", async () => {
    await open({
      [GOOGLE_ACCOUNT.id]: [outboxItem({ id: "g", subject: "Bei Gmail", status: "unclear" })],
      [ACCOUNT.id]: [outboxItem({ id: "m", subject: "Woanders", status: "unclear" })],
    });
    expect((await textOf("Bei Gmail")).textContent).toContain("Sieh in Gmail");
    const other = (await textOf("Woanders")).textContent;
    expect(other).toContain("bevor der Mailserver antwortete");
    expect(other).not.toContain("Gmail");
  });

  describe("auf Englisch", () => {
    inEnglish();

    it("steht beides auf Englisch da", async () => {
      await open({
        [GOOGLE_ACCOUNT.id]: [
          { ...limited(inHours(2)), id: "a", subject: "One" },
          outboxItem({ id: "b", subject: "Two", status: "unclear" }),
        ],
      });
      expect((await textOf("One")).textContent).toMatch(/Daylane will continue sending (today|tomorrow) at /);
      expect((await textOf("Two")).textContent).toContain("Check “Sent” in Gmail");
      expect(germanIn(await textOf("Two"))).toEqual([]);
    });
  });
});

import { ACCOUNT, OTHER_ACCOUNT, message } from "../../testing/mock-commands";
import type { EventSummary } from "../calendar/calendar-api";
import { PersonContext, personSections } from "./person-sections";

const NOW = new Date("2026-12-22T10:00:00Z");
const event = (id: string, start: string, end: string, overrides: Partial<EventSummary> = {}) =>
  ({ id, calendarId: "cal", start, end, isAllDay: false, ...overrides }) as EventSummary;
const context = (overrides: Partial<PersonContext> = {}): PersonContext => ({
  now: NOW,
  inInbox: (m) => m.folderId === "inbox-id",
  isRecent: (m) => m.receivedAt! >= "2026-12-15",
  planOf: () => undefined,
  colors: new Map([["cal", "#123456"]]),
  ...overrides,
});
const mail = (id: string, receivedAt: string, folderId = "inbox-id", conversationId: string | null = id) =>
  message({ id, receivedAt, folderId, conversationId });

describe("personSections", () => {
  it("nennt offen, was im Posteingang wartet, und fasst Konversationen zusammen", () => {
    const { open, past } = personSections(
      {
        messages: [
          mail("answer", "2026-12-21T09:00:00Z", "sent-id", "c1"),
          mail("question", "2026-12-20T09:00:00Z", "inbox-id", "c1"),
          mail("filed", "2026-12-19T09:00:00Z", "archive-id"),
          mail("old", "2026-11-01T09:00:00Z"),
        ],
        events: [],
      },
      context(),
    );
    expect(open.map((m) => [m.message.id, m.count])).toEqual([["question", 2]]);
    expect(past.map((p) => p.at.slice(0, 10))).toEqual(["2026-12-19", "2026-11-01"]);
  });

  it("zählt eine eingeplante Mail auch dann als offen, wenn sie älter ist", () => {
    const plan = { messageId: "old", start: "2026-12-23T08:00:00Z" } as never;
    const { open } = personSections(
      { messages: [mail("old", "2026-11-01T09:00:00Z")], events: [] },
      context({ planOf: (m) => (m.id === "old" ? plan : undefined) }),
    );
    expect(open[0].plan).toBe(plan);
  });

  it("hält Konversationen zweier Konten auseinander, auch bei gleicher ID", () => {
    const twin = { ...mail("same", "2026-12-20T09:00:00Z"), accountId: OTHER_ACCOUNT.id };
    const { open } = personSections(
      { messages: [mail("same", "2026-12-20T09:00:00Z"), twin], events: [] },
      context(),
    );
    expect(open.map((m) => [m.message.accountId, m.count])).toEqual([
      [ACCOUNT.id, 1],
      [OTHER_ACCOUNT.id, 1],
    ]);
  });

  it("trennt Termine nach ihrem Ende und lässt ausgeblendete Kalender weg", () => {
    const { upcoming, past } = personSections(
      {
        messages: [],
        events: [
          event("over", "2026-12-22T08:00:00Z", "2026-12-22T09:00:00Z"),
          event("running", "2026-12-22T09:30:00Z", "2026-12-22T10:30:00Z"),
          event("allday", "2026-12-22T00:00:00Z", "2026-12-23T00:00:00Z", { isAllDay: true }),
          event("hidden", "2026-12-24T09:00:00Z", "2026-12-24T10:00:00Z", { calendarId: "other" }),
        ],
      },
      context(),
    );
    expect(upcoming.map((e) => e.key)).toEqual(["running", "allday"]);
    expect(past.map((e) => e.key)).toEqual(["over"]);
  });
});

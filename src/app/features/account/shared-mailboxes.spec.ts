import { ApplicationRef } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { render, screen, within } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MAILBOX,
  MockCommands,
  OTHER_ACCOUNT as OTHER,
  conversation,
  message,
  status,
} from "../../testing/mock-commands";
import { CALENDAR_SYNCED_EVENT, CalendarStore } from "../calendar/calendar-store";
import { ContactsStore } from "../contacts/contacts-store";
import { AutoReplyStore } from "../auto-reply/auto-reply-store";
import { MailActionsStore } from "../mail/mail-actions-store";
import { MailNotices } from "../mail/mail-notices";
import { MAIL_SYNCED_EVENT, MAIL_SYNC_FAILED_EVENT, MailStore } from "../mail/mail-store";
import { RuleSuggestionStore } from "../rules/rule-suggestion-store";
import { RulesPaused } from "../rules/rules-paused";
import type { MailboxOptions, SignedInAccount } from "./account-api";
import { AccountList } from "./account-list";
import { AccountOverview } from "./account-overview";
import { SessionNotice } from "./session-notice";
import { SessionStore } from "./session-store";

const CONSENT = { kind: "consentRequired", message: "Zustimmung fehlt" } as const;
const NO_ACCESS = { kind: "noAccess", message: "Kein Zugriff auf dieses Postfach" } as const;

/** Ein geteiltes Postfach neben zwei Konten. Es kam zuletzt dazu und läuft über das erste. */
describe("Geteilte Postfächer", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER, MAILBOX] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("mail_changes", [])
      .returns("outbox_items", [])
      .returns("calendars", [])
      .returns("calendar_changes", [])
      .returns("contact_folders", [])
      .returns("contacts", [])
      .returns("contact_changes", [])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("apply_mail_action", 1)
      .returns("allow_shared_mailboxes", null)
      .returns("set_mailbox_options", null)
      .returns("sign_in", ACCOUNT)
      .returns("sign_out", null);
  });

  afterEach(() => {
    commands.clear();
    localStorage.clear();
  });

  const settle = () => TestBed.inject(ApplicationRef).whenStable();
  const callsOf = (cmd: string) => commands.calls.filter((c) => c.cmd === cmd);
  const accountsOf = (cmd: string) => new Set(callsOf(cmd).map((c) => c.accountId));

  async function showMailbox(options: Partial<MailboxOptions> = {}): Promise<SessionStore> {
    const mailbox: SignedInAccount = { ...MAILBOX, mailbox: { ...MAILBOX.mailbox!, ...options } };
    commands.returns("auth_status", status({ accounts: [ACCOUNT, OTHER, mailbox] }));
    const session = TestBed.inject(SessionStore);
    await settle();
    session.show(MAILBOX.id);
    await settle();
    return session;
  }

  it("stehen direkt unter ihrem Konto", async () => {
    const session = TestBed.inject(SessionStore);
    await settle();
    expect(session.accountIds()).toEqual([ACCOUNT.id, MAILBOX.id, OTHER.id]);
    expect(session.ownAccounts()).toEqual([ACCOUNT, OTHER]);
  });

  it("zeigen ihre Mails, aber Kalender, Kontakte und Notiz des Kontos", async () => {
    await showMailbox();
    TestBed.inject(MailStore);
    const calendar = TestBed.inject(CalendarStore);
    TestBed.inject(ContactsStore);
    void TestBed.inject(AutoReplyStore).load();
    await settle();

    expect(accountsOf("folder_conversations")).toEqual(new Set([MAILBOX.id]));
    for (const cmd of ["calendars", "calendar_changes", "contacts", "contact_folders", "auto_reply"]) {
      expect(accountsOf(cmd), cmd).toEqual(new Set([ACCOUNT.id]));
    }

    await commands.emit(CALENDAR_SYNCED_EVENT, { calendarsChanged: 1, eventsChanged: 0 }, ACCOUNT.id);
    expect(calendar.lastSync()).not.toBeNull();
  });

  it.each([
    { markRead: false, applied: 0 },
    { markRead: true, applied: 1 },
  ])("markieren beim Öffnen nur mit eigenem Schalter ($markRead)", async ({ markRead, applied }) => {
    commands.returns("folder_conversations", [
      conversation(message({ accountId: MAILBOX.id })),
    ]);
    await showMailbox({ markRead });
    const actions = TestBed.inject(MailActionsStore);
    await settle();
    commands.returns("conversation_messages", [message()]);
    actions.open("conv-1");
    await settle();
    expect(callsOf("apply_mail_action")).toHaveLength(applied);
  });

  it("schlagen keine Regeln vor, solange die Regeln ruhen", async () => {
    const { fixture } = await render(RulesPaused);
    await showMailbox();
    commands.calls.length = 0;
    TestBed.inject(RuleSuggestionStore);
    await settle();
    expect(callsOf("rule_suggestion")).toEqual([]);

    screen.getByRole("button", { name: "Regeln anwenden" }).click();
    await fixture.whenStable();
    expect(callsOf("set_mailbox_options")).toMatchObject([
      { accountId: MAILBOX.id, args: { options: { notify: false, markRead: false, rules: true } } },
    ]);
  });

  describe("in der Kontenliste", () => {
    async function renderList() {
      const { fixture } = await render(AccountList);
      await fixture.whenStable();
      return fixture;
    }

    const row = () => screen.getByText(MAILBOX.email).closest("app-mailbox-row") as HTMLElement;

    function enter(address: string): void {
      const input = screen.getByLabelText<HTMLInputElement>("Adresse des Postfachs");
      input.value = address;
      input.dispatchEvent(new Event("input"));
      input.dispatchEvent(new Event("blur"));
      screen.getByRole("button", { name: "Hinzufügen", hidden: true }).click();
    }

    it("lassen sich nur über Konten hinzufügen, die welche haben können", async () => {
      await renderList();
      // `OTHER` ist ein privates Konto.
      expect(screen.getAllByText("Geteiltes Postfach hinzufügen")).toHaveLength(1);
    });

    it("kommen nach der Zustimmung ohne weiteren Klick dazu", async () => {
      commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
      let allowed = false;
      commands.handles("allow_shared_mailboxes", () => {
        allowed = true;
        return null;
      });
      commands.handles("add_shared_mailbox", () =>
        allowed ? MAILBOX.id : Promise.reject(CONSENT),
      );
      const fixture = await renderList();
      commands.returns("auth_status", status({ accounts: [ACCOUNT, MAILBOX] }));
      enter(` ${MAILBOX.email} `);
      await fixture.whenStable();

      expect(callsOf("allow_shared_mailboxes")).toHaveLength(1);
      expect(callsOf("add_shared_mailbox").map((c) => [c.accountId, c.args])).toEqual([
        [ACCOUNT.id, { address: MAILBOX.email }],
        [ACCOUNT.id, { address: MAILBOX.email }],
      ]);
      expect(row()).toBeTruthy();
      expect(screen.getByText(/ist hinzugefügt/)).toBeTruthy();
      // Angesehen wird weiter das Konto.
      expect(TestBed.inject(SessionStore).account()?.id).toBe(ACCOUNT.id);
    });

    it("fragen Microsoft nicht nach einer unvollständigen Adresse", async () => {
      const fixture = await renderList();
      enter("info");
      await fixture.whenStable();
      expect(callsOf("add_shared_mailbox")).toEqual([]);
      expect(screen.getByText("Das ist keine vollständige Mailadresse.").hidden).toBe(false);
    });

    it("behalten die Adresse im Feld, wenn der Zugriff fehlt", async () => {
      commands.fails("add_shared_mailbox", NO_ACCESS);
      const fixture = await renderList();
      enter("chefin@example.org");
      await fixture.whenStable();
      expect(TestBed.inject(SessionStore).error()).toEqual(NO_ACCESS);
      const input = screen.getByLabelText<HTMLInputElement>("Adresse des Postfachs");
      expect(input.value).toBe("chefin@example.org");
    });

    it("schalten einzeln ein, was Daylane von selbst tut", async () => {
      const fixture = await renderList();
      const [notify, ...others] = within(row()).getAllByRole<HTMLInputElement>("switch");
      expect([notify, ...others].some((s) => s.checked)).toBe(false);
      notify.click();
      await fixture.whenStable();
      expect(callsOf("set_mailbox_options")).toMatchObject([
        { accountId: MAILBOX.id, args: { options: { notify: true, markRead: false, rules: false } } },
      ]);
    });

    it("verschwinden erst nach Rückfrage, und das Konto bleibt", async () => {
      const fixture = await renderList();
      within(row()).getByRole("button", { name: "Entfernen" }).click();
      await fixture.whenStable();
      expect(callsOf("sign_out")).toEqual([]);
      const question = screen.getByRole("group", { name: "Entfernen bestätigen" });
      expect(question.textContent).toContain("dein Konto bleibt angemeldet");
      within(question).getByRole("button", { name: "Entfernen" }).click();
      await fixture.whenStable();
      expect(accountsOf("sign_out")).toEqual(new Set([MAILBOX.id]));
    });

    it("nennt das Abmelden mit", async () => {
      const fixture = await renderList();
      screen.getAllByRole("button", { name: "Abmelden" })[0].click();
      await fixture.whenStable();
      const question = screen.getByRole("group", { name: "Abmelden bestätigen" });
      expect(question.textContent).toContain("Seine geteilten Postfächer verschwinden");
    });
  });

  describe("mit einem Problem", () => {
    it("melden das Konto dahinter neu an und bleiben offen", async () => {
      const session = await showMailbox();
      await session.renew();
      expect(callsOf("sign_in").map((c) => c.args["accountId"])).toEqual([ACCOUNT.id]);
      expect(session.account()?.id).toBe(MAILBOX.id);
    });

    it("holen die Zustimmung nach und gleichen dann ab", async () => {
      const { fixture } = await render(MailNotices);
      await showMailbox();
      await commands.emit(MAIL_SYNC_FAILED_EVENT, CONSENT, MAILBOX.id);
      await fixture.whenStable();
      const overview = TestBed.inject(AccountOverview);
      commands.calls.length = 0;
      screen.getByRole("button", { name: "Zustimmen" }).click();
      await fixture.whenStable();
      expect(accountsOf("allow_shared_mailboxes")).toEqual(new Set([ACCOUNT.id]));
      expect(accountsOf("sync_mail")).toEqual(new Set([MAILBOX.id]));
      expect(TestBed.inject(MailStore).error()).toBeNull();
      expect(overview.problem(MAILBOX.id)).toBeNull();
    });

    it("sagen, dass der Zugriff fehlt, bis der Abgleich wieder klappt", async () => {
      const overview = TestBed.inject(AccountOverview);
      const session = await showMailbox();
      const mail = TestBed.inject(MailStore);
      await settle();
      await commands.emit(MAIL_SYNC_FAILED_EVENT, NO_ACCESS, MAILBOX.id);
      expect(overview.problem(MAILBOX.id)).toBe("Kein Zugriff mehr");
      expect(overview.problem(ACCOUNT.id)).toBeNull();
      expect(mail.error()).toEqual(NO_ACCESS);
      session.show(ACCOUNT.id);
      await settle();
      expect(overview.attention()).toBe(true);

      const synced = { foldersChanged: 0, messagesChanged: 0 };
      await commands.emit(MAIL_SYNCED_EVENT, synced, MAILBOX.id);
      expect(overview.problem(MAILBOX.id)).toBeNull();
      session.show(MAILBOX.id);
      await settle();
      expect(mail.error()).toBeNull();
    });

    it("versuchen nach der Freigabe durch die IT dasselbe noch einmal", async () => {
      commands.fails("add_shared_mailbox", CONSENT);
      commands.fails("allow_shared_mailboxes", {
        kind: "adminConsentRequired",
        message: "Freigabe fehlt",
      });
      const { fixture } = await render(SessionNotice);
      await fixture.whenStable();
      await TestBed.inject(SessionStore).addMailbox(ACCOUNT.id, "neu@example.org");
      await fixture.whenStable();
      commands.returns("add_shared_mailbox", "shared-2");
      screen.getByRole("button", { name: "Noch einmal versuchen" }).click();
      await fixture.whenStable();
      expect(callsOf("add_shared_mailbox").at(-1)?.args).toEqual({ address: "neu@example.org" });
      expect(callsOf("sign_in")).toEqual([]);
      expect(screen.queryByRole("alert")).toBeNull();
    });
  });
});

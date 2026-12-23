import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  OTHER_ACCOUNT,
  status,
} from "../../testing/mock-commands";
import { WorkspaceStore } from "../workspace/workspace-store";
import { AccountSwitcher } from "./account-switcher";
import { SessionStore } from "./session-store";

describe("AccountSwitcher", () => {
  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }))
      .handles("mail_folders", () => FOLDERS);
  });

  afterEach(() => commands.clear());

  async function open() {
    const { fixture } = await render(AccountSwitcher);
    await fixture.whenStable();
    screen.getByRole("button", { name: /Konto wechseln/ }).click();
    await fixture.whenStable();
    return fixture;
  }

  const item = (name: RegExp) => screen.getByRole("menuitem", { name, hidden: true });

  it("ist mit einem Konto nicht zu sehen", async () => {
    commands.returns("auth_status", status({ accounts: [ACCOUNT] }));
    const { fixture } = await render(AccountSwitcher);
    await fixture.whenStable();
    expect(screen.queryByRole("button")).toBeNull();
    // Ohne Knopf hielte sich das Menü für dauerhaft offen.
    expect(screen.queryByRole("menu", { hidden: true })).toBeNull();
  });

  it("nennt das gezeigte Konto und wechselt zum gewählten", async () => {
    const fixture = await open();
    const session = TestBed.inject(SessionStore);
    expect(screen.getByRole("button").textContent).toContain(ACCOUNT.email);
    expect(item(/post@example\.com/).textContent).toContain("2 ungelesen");

    item(/post@example\.com/).click();
    await fixture.whenStable();

    expect(session.account()).toEqual(OTHER_ACCOUNT);
    expect(commands.savedSettings()?.general.lastAccount).toBe(OTHER_ACCOUNT.id);
  });

  it("führt zur Verwaltung der Konten", async () => {
    const fixture = await open();
    item(/Konten verwalten/).click();
    await fixture.whenStable();
    expect(TestBed.inject(WorkspaceStore).area()).toBe("settings");
  });
});

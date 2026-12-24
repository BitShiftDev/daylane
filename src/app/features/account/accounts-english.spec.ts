import { render, screen } from "@testing-library/angular";

import { germanIn, inEnglish } from "../../testing/language";
import {
  ACCOUNT,
  FOLDERS,
  MAILBOX,
  MockCommands,
  OTHER_ACCOUNT,
  status,
} from "../../testing/mock-commands";
import { AccountList } from "./account-list";
import { AccountSwitcher } from "./account-switcher";

describe("Konten auf Englisch", () => {
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    localStorage.clear();
    commands = new MockCommands()
      .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT, MAILBOX] }))
      .returns("mail_folders", FOLDERS)
      .returns("rules", []);
  });

  afterEach(() => commands.clear());

  it("nennt im Umschalter Konten, Postfächer und Ungelesenes", async () => {
    const { container, fixture } = await render(AccountSwitcher);
    await fixture.whenStable();
    const button = screen.getByRole("button", { name: /^Switch account, showing alex/ });
    expect(button.textContent).toContain("There’s something new in another account");
    button.click();
    await fixture.whenStable();
    const item = (name: RegExp) => screen.getByRole("menuitem", { name, hidden: true });
    expect(item(/post@example\.com/).textContent).toContain("2 unread");
    expect(item(/info@example\.org/).textContent).toContain("Shared mailbox");
    expect(item(/Manage accounts/)).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });

  it("sagt vor dem Abmelden und Entfernen, was verschwindet", async () => {
    const { container, fixture } = await render(AccountList);
    await fixture.whenStable();

    screen.getAllByRole("button", { name: "Sign out" })[0].click();
    const signOut = await screen.findByRole("group", { name: "Confirm signing out" });
    expect(signOut.textContent).toContain(`Signing out removes ${ACCOUNT.email} and all of its messages`);
    expect(signOut.textContent).toContain("Its shared mailboxes and their rules");

    screen.getByRole("button", { name: "Remove" }).click();
    const remove = await screen.findByRole("group", { name: "Confirm removal" });
    expect(remove.textContent).toContain(`stored on this computer for ${MAILBOX.email}`);
    expect(screen.getByRole("switch", { name: "Apply rules" })).toBeTruthy();
    expect(germanIn(container)).toEqual([]);
  });
});

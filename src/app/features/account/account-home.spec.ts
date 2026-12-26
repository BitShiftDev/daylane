import { TestBed } from "@angular/core/testing";
import { render, screen } from "@testing-library/angular";

import {
  ACCOUNT,
  FOLDERS,
  MockCommands,
  conversation,
  settingsState,
  status,
} from "../../testing/mock-commands";
import { SettingsStore } from "../settings/settings-store";
import { AccountHome } from "./account-home";

describe("AccountHome", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
  });

  afterEach(() => commands.clear());

  it("erklärt ohne Client-ID, wo sie einzutragen ist", async () => {
    commands.returns(
      "auth_status",
      status({ configured: false, problem: "Keine Client-ID eingerichtet" }),
    );

    await render(AccountHome);

    expect(await screen.findByRole("heading", { name: "Client-ID fehlt" })).toBeTruthy();
    expect(screen.getByText(/io\.github\.BitShiftDev\.daylane\/config\.json/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Mit Microsoft anmelden" })).toBeNull();
  });

  it("sagt, wo die alte Datenbank liegt, wenn sie sich nicht öffnen ließ", async () => {
    commands.returns("auth_status", status({ setAside: "/home/test/daylane-alt-20261223.sqlite" }));

    await render(AccountHome);

    expect(
      await screen.findByRole("region", { name: "Daylane beginnt mit leeren Daten" }),
    ).toBeTruthy();
    expect(screen.getByText("/home/test/daylane-alt-20261223.sqlite")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mit Microsoft anmelden" })).toBeTruthy();
  });

  it("meldet nach Klick an und zeigt dann „Angekommen“", async () => {
    commands.returns("auth_status", status()).returns("sign_in", ACCOUNT);
    const { fixture } = await render(AccountHome);

    const button = await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    commands
      .returns("auth_status", status({ accounts: [ACCOUNT] }))
      .returns("mail_folders", FOLDERS)
      .returns("folder_conversations", [conversation()])
      .returns("sync_mail", { foldersChanged: 0, messagesChanged: 0 })
      .returns("arrived_state", { since: "2000-01-01T00:00:00Z", doneFolderId: null, senders: [] });
    button.click();
    await fixture.whenStable();

    expect(await screen.findByRole("heading", { name: "Angekommen" })).toBeTruthy();
    expect(screen.getByText("Abstimmung Projektplan Q1")).toBeTruthy();
    expect(commands.count("sign_in")).toBe(1);
  });

  it("nimmt auch ohne Client-ID ein Konto über IMAP auf, wenn es das schon gibt", async () => {
    commands.returns("auth_status", status({ configured: false, problem: "keine Client-ID" }));
    const { fixture } = await render(AccountHome);
    (await screen.findByRole("button", { name: "Anderes Mailkonto" })).click();
    await fixture.whenStable();
    expect(screen.getByRole("dialog", { name: "Mailkonto hinzufügen" })).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByLabelText("Mailadresse"));

    screen.getByRole("button", { name: "Abbrechen" }).click();
    await fixture.whenStable();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("verschweigt Konten über IMAP, solange es sie nicht gibt", async () => {
    commands.returns("auth_status", status({ mailAccountsAllowed: false }));
    await render(AccountHome);
    await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    expect(screen.queryByRole("button", { name: "Anderes Mailkonto" })).toBeNull();
  });

  it("sperrt die Anmeldung, wenn der Schlüsselbund fehlt", async () => {
    commands.returns(
      "auth_status",
      status({ problem: "Schlüsselbund nicht verfügbar: kein Secret Service" }),
    );

    await render(AccountHome);

    const button = await screen.findByRole("button", { name: "Mit Microsoft anmelden" });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/kein Secret Service/)).toBeTruthy();
  });

  describe("Dayli", () => {
    const WAVES = "assets/mascot/dayli-gross-winkt-animiert.svg";
    const WAITS = "assets/mascot/dayli-denkt-animiert.svg";

    async function open(layout: "lane" | "classic", showMascot = true) {
      commands
        .returns("auth_status", status())
        .returns("settings", settingsState({ general: { layout, showMascot } }));
      const { container, fixture } = await render(AccountHome);
      await TestBed.inject(SettingsStore).load();
      await fixture.whenStable();
      const click = async (name: string) => {
        screen.getByRole("button", { name }).click();
        await fixture.whenStable();
      };
      const poses = () =>
        [...container.querySelectorAll("img[dlMascot]")].map((i) => i.getAttribute("src"));
      return { container, click, poses, stable: () => fixture.whenStable() };
    }

    it("winkt auf der Tagesspur und wartet während der Anmeldung neben dem Text", async () => {
      const { click, poses, stable } = await open("lane");
      expect(poses()).toEqual([WAVES]);

      const waiting = commands.waits("sign_in");
      await click("Mit Microsoft anmelden");
      expect(screen.getByText("Warte auf Microsoft …")).toBeTruthy();
      expect(poses()).toEqual([WAITS]);

      waiting.resolve(Promise.reject({ kind: "cancelled", message: "Abgebrochen" }));
      await stable();
      await vi.waitFor(() => expect(poses()).toEqual([WAVES]));
    });

    it("erscheint in der klassischen Oberfläche nur beim Warten", async () => {
      const { container, click, poses } = await open("classic");
      expect(poses()).toEqual([]);

      commands.waits("sign_in");
      await click("Mit Microsoft anmelden");
      expect(poses()).toEqual([WAITS]);
      expect(container.querySelector(".spinner")).toBeNull();
    });

    it("überlässt das Warten dem Kreisel, wenn sie ausgeschaltet ist", async () => {
      const { container, click, poses } = await open("lane", false);
      expect(poses()).toEqual([]);

      commands.waits("sign_in");
      await click("Mit Microsoft anmelden");
      expect(poses()).toEqual([]);
      expect(container.querySelector(".waiting .spinner")).not.toBeNull();
    });

    it("bleibt weg, solange der Hinweis zur Freigabe durch die IT steht", async () => {
      const { click, poses } = await open("lane");
      commands.fails("sign_in", { kind: "adminConsentRequired", message: "AADSTS90094" });
      await click("Mit Microsoft anmelden");
      expect(
        await screen.findByRole("heading", { name: "Deine Organisation muss Daylane erst freigeben" }),
      ).toBeTruthy();
      expect(poses()).toEqual([]);

      await click("Meldung schließen");
      expect(poses()).toEqual([WAVES]);
    });
  });
});

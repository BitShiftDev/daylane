import { DOCUMENT } from "@angular/core";
import { TestBed } from "@angular/core/testing";

import { UnsavedQuestion } from "../../shared/unsaved-question";
import {
  ACCOUNT,
  MockCommands,
  OTHER_ACCOUNT,
  message,
  settingsState,
  signedIn,
  status,
} from "../../testing/mock-commands";
import { SessionStore } from "../account/session-store";
import { AutoReplyStore } from "../auto-reply/auto-reply-store";
import { CalendarStore } from "../calendar/calendar-store";
import { initialModel } from "../contacts/contact-form-model";
import { ContactsStore } from "../contacts/contacts-store";
import { ComposeStore } from "../mail/compose-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { LanguageSwitch } from "./language-switch";
import { SettingsStore } from "./settings-store";

describe("LanguageSwitch", () => {
  let commands: MockCommands;
  const reload = vi.fn();

  beforeEach(() => {
    commands = new MockCommands();
    reload.mockReset();
    // jsdom lädt nicht neu und lässt `location` nicht ersetzen.
    TestBed.overrideProvider(DOCUMENT, { useValue: { location: { reload } } });
  });

  afterEach(() => {
    commands.clear();
    sessionStorage.clear();
  });

  it("speichert die Wahl und lädt erst danach neu", async () => {
    const saving = commands.waits("update_settings");
    const switching = TestBed.inject(LanguageSwitch).switchTo("en");
    await vi.waitFor(() => expect(commands.savedSettings()?.general.language).toBe("en"));
    expect(reload).not.toHaveBeenCalled();

    saving.resolve(commands.savedSettings());
    await switching;
    expect(reload).toHaveBeenCalledOnce();
  });

  it("lädt nicht neu, wenn sich die Wahl nicht speichern lässt", async () => {
    commands.fails("update_settings", { kind: "other", message: "Platte voll" });
    await TestBed.inject(LanguageSwitch).switchTo("en");
    expect(reload).not.toHaveBeenCalled();
    expect(TestBed.inject(SettingsStore).error()?.message).toBe("Platte voll");
  });

  it("nimmt eine Wahl zurück, die sich nicht speichern ließ", async () => {
    commands
      .returns("settings", settingsState({ general: { language: "de" } }))
      .fails("update_settings", { kind: "other", message: "Platte voll" });
    await TestBed.inject(SettingsStore).load();
    const language = TestBed.inject(LanguageSwitch);
    await language.switchTo("en");
    expect(language.choice()).toBe("de");
    expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
    expect(sessionStorage.length).toBe(0);
  });

  it("zeigt Deutsch, wenn die Einstellungen keine Sprache nennen", () => {
    expect(TestBed.inject(LanguageSwitch).choice()).toBe("de");
  });

  describe("mit angemeldeten Konten", () => {
    beforeEach(async () => {
      commands
        .returns("auth_status", status({ accounts: [ACCOUNT, OTHER_ACCOUNT] }))
        .returns("calendars", [])
        .returns("calendar_events", { events: [], syncedFrom: null, syncedUntil: null })
        .returns("contact_folders", [])
        .returns("contacts", [])
        .returns("pending_changes", []);
      await signedIn();
    });

    function question() {
      return TestBed.inject(UnsavedQuestion).question();
    }

    async function request(): Promise<void> {
      await TestBed.inject(LanguageSwitch).request("en");
    }

    /** Ein offenes Terminformular, in dem schon etwas steht. */
    function startEvent(): void {
      const calendar = TestBed.inject(CalendarStore);
      calendar.startCreate(
        new Date("2027-04-05T07:00:00Z"),
        new Date("2027-04-05T08:00:00Z"),
        false,
      );
      const editor = calendar.editor()!;
      const typed = { subject: "Kundentermin" } as Parameters<typeof calendar.formDraft.update>[1];
      calendar.formDraft.update(editor, typed, { ...typed, subject: "" });
    }

    it("macht nach dem Neuladen in den Einstellungen weiter, aber nur einmal", async () => {
      await TestBed.inject(LanguageSwitch).switchTo("en");

      TestBed.resetTestingModule();
      const reloaded = TestBed.inject(WorkspaceStore);
      expect(reloaded.area()).toBe("settings");
      expect(reloaded.settingsRequest()).toEqual({ section: "settings-general" });

      TestBed.resetTestingModule();
      expect(TestBed.inject(WorkspaceStore).area()).toBe("mail");
    });

    it("wechselt ohne Rückfrage, wenn nichts offen ist", async () => {
      TestBed.inject(CalendarStore);
      TestBed.inject(ContactsStore);
      TestBed.inject(ComposeStore).openNew();
      await request();
      expect(question()).toBeNull();
      await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());
    });

    it("fragt nach einem Termin, auch wenn inzwischen ein anderes Konto zu sehen ist", async () => {
      startEvent();
      TestBed.inject(SessionStore).show(OTHER_ACCOUNT.id);
      await request();
      expect(question()?.what).toBe("Der Termin");
      expect(commands.savedSettings()?.general.language).toBeNull();

      TestBed.inject(UnsavedQuestion).keep();
      expect(TestBed.inject(LanguageSwitch).choice()).toBe("de");
      expect(reload).not.toHaveBeenCalled();
    });

    it("wechselt nach „Verwerfen“", async () => {
      startEvent();
      await request();
      TestBed.inject(UnsavedQuestion).discard();
      await vi.waitFor(() => expect(reload).toHaveBeenCalledOnce());
      expect(commands.savedSettings()?.general.language).toBe("en");
    });

    it("nennt alles auf einmal", async () => {
      startEvent();
      const contacts = TestBed.inject(ContactsStore);
      contacts.startCreate();
      const editor = contacts.editor()!;
      const empty = initialModel(editor);
      contacts.formDraft.update(editor, { ...empty, givenName: "Anna" }, empty);
      await request();
      expect(question()?.what).toBe("Der Termin und der Kontakt");
    });

    it("wartet auf eine Mail, die noch gespeichert wird, und fragt, wenn es scheitert", async () => {
      const compose = TestBed.inject(ComposeStore);
      compose.openFor("reply", message(), null);
      const draft = compose.draft()!;
      let failed!: () => void;
      compose.settle(
        new Promise<void>((resolve) => (failed = resolve)).then(() =>
          compose.keep({ ...draft, unsaved: true }),
        ),
      );
      const asking = request();
      await Promise.resolve();
      expect(question()).toBeNull();
      failed();
      await asking;
      expect(question()?.what).toBe("Die Mail");
    });

    it("wechselt nicht, solange eine Anmeldung im Browser wartet", async () => {
      const waiting = commands.waits("sign_in");
      const signingIn = TestBed.inject(SessionStore).signIn();
      const language = TestBed.inject(LanguageSwitch);
      expect(language.blocked()).toBe(true);
      await request();
      expect(commands.count("update_settings")).toBe(0);

      waiting.resolve(ACCOUNT);
      await signingIn;
      expect(language.blocked()).toBe(false);
    });

    it("wechselt nicht, solange die Zustimmung zur Abwesenheitsnotiz aussteht", async () => {
      const waiting = commands.waits("allow_auto_reply");
      const allowing = TestBed.inject(AutoReplyStore).allow();
      await vi.waitFor(() => expect(TestBed.inject(LanguageSwitch).blocked()).toBe(true));
      waiting.resolve(null);
      await allowing;
      expect(TestBed.inject(LanguageSwitch).blocked()).toBe(false);
    });
  });
});

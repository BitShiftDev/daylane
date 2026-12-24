import { MockCommands } from "../testing/mock-commands";
import { inEnglish } from "../testing/language";
import { coreLanguage, loadLanguage } from "./load-language";
import { locale, texts } from "./texts";

const GERMAN = { language: "de", locale: "de-DE" };

describe("Sprache beim Start", () => {
  // Stellt nach jedem Test wieder Deutsch ein.
  inEnglish();

  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands();
    vi.spyOn(console, "error").mockImplementation(() => {});
  });

  afterEach(() => {
    commands.clear();
    vi.restoreAllMocks();
    document.documentElement.lang = "de";
  });

  it("kommt vom Kern", async () => {
    commands.returns("language", { language: "en", locale: "en-US" });
    expect(await coreLanguage()).toEqual({ language: "en", locale: "en-US" });
    expect(console.error).not.toHaveBeenCalled();
  });

  it("ist Deutsch, wenn der Kern nicht antwortet oder die Sprache unbekannt ist", async () => {
    commands.fails("language", { kind: "other", message: "kaputt" });
    expect(await coreLanguage()).toEqual(GERMAN);
    commands.returns("language", { language: "fr", locale: "fr-FR" });
    expect(await coreLanguage()).toEqual(GERMAN);
    commands.returns("language", null);
    expect(await coreLanguage()).toEqual(GERMAN);
    expect(console.error).toHaveBeenCalledTimes(3);
  });

  it("nimmt statt einer ungültigen Region die übliche", async () => {
    commands.returns("language", { language: "en", locale: "en_US.UTF-8" });
    expect(await coreLanguage()).toEqual({ language: "en", locale: "en-GB" });
  });

  it("gilt nach dem Laden für Texte, Formate und die Seite", async () => {
    await loadLanguage({ language: "de", locale: "de-DE" });
    expect(texts.signIn.title).toBe("Anmelden");
    await loadLanguage({ language: "en", locale: "en-IE" });
    expect(texts.signIn.title).toBe("Sign in");
    expect(locale()).toBe("en-IE");
    expect(document.documentElement.lang).toBe("en");
  });
});

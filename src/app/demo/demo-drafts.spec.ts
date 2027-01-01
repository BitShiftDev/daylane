import type { DraftInput, DraftItem } from "../features/mail/mail-api";
import { settingsState } from "../testing/mock-commands";
import { DemoAccountBackend } from "./demo-account-backend";
import { clubAccount, privateAccount } from "./demo-accounts";

describe("Entwürfe in der Demo", () => {
  const backend = (account: ReturnType<typeof privateAccount>) =>
    new DemoAccountBackend(account, false, () => settingsState().settings.mail);
  const save = (at: DemoAccountBackend, subject: string) => {
    const draft: DraftInput = {
      id: null,
      kind: "new",
      sourceMessageId: null,
      subject,
      to: [],
      cc: [],
      bcc: [],
      bodyHtml: "",
    };
    return at.handle("save_draft", { draft, uploadNow: false }) as string;
  };
  const subjects = (at: DemoAccountBackend) =>
    (at.handle("drafts", {}) as DraftItem[]).map((d) => d.subject).sort();

  it("haben über alle Konten eindeutige IDs", () => {
    const [mine, club] = [backend(privateAccount()), backend(clubAccount())];
    const ids = [save(mine, "Erster"), save(club, "Zweiter"), save(mine, "Dritter")];
    expect(new Set(ids).size).toBe(3);
  });

  it("verdrängen beim Umzug in ein anderes Konto keinen dort", () => {
    const [mine, club] = [backend(privateAccount()), backend(clubAccount())];
    const moving = save(mine, "Zieht um");
    save(club, "War schon da");
    club.takeDraft(mine.giveDraft(moving)!);
    expect(subjects(mine)).toEqual([]);
    expect(subjects(club)).toEqual(["War schon da", "Zieht um"]);
  });
});

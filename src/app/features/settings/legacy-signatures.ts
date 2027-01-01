import { texts } from "../../texts/texts";
import type { SignedInAccount } from "../account/account-api";
import type { Settings, Signature, SignatureDefaults } from "./settings-api";

type MailSettings = Settings["mail"];

/** Was nach dem Umzug in den Einstellungen steht, samt der leeren alten Felder. */
type Moved = Pick<
  MailSettings,
  "signatureList" | "signatureDefaults" | "signatures" | "signature" | "signatureOnReplies"
>;

/**
 * Macht aus den Signaturen bis 0.5.0, je Konto eine, Einträge der Liste und die
 * Vorgaben ihrer Konten; jede Mail sieht danach aus wie vorher. Gleiche Texte
 * bleiben getrennt, sonst änderte eine Bearbeitung zwei Konten.
 *
 * `null`, wenn nichts umzuziehen ist oder die Konten noch fehlen: Ohne sie steht
 * nicht fest, wem die Signatur aus der Zeit mit nur einem Konto gehört.
 */
export function moveLegacySignatures(
  mail: MailSettings,
  accounts: readonly SignedInAccount[],
): Moved | null {
  const { signature, signatures = {}, signatureOnReplies = true } = mail;
  const first = accounts[0]?.id;
  if (first === undefined || (!signature && Object.keys(signatures).length === 0)) {
    return null;
  }
  const html = new Map(Object.entries({ ...(signature && { [first]: signature }), ...signatures }));
  // Erst die angemeldeten Konten in ihrer Reihenfolge, dann die übrigen.
  const order = new Set([...accounts.map((a) => a.id), ...html.keys()]);
  const owners = [...order].filter((id) => html.get(id));

  const list: Signature[] = [];
  const defaults: Record<string, SignatureDefaults> = {};
  for (const [i, accountId] of owners.entries()) {
    const id = crypto.randomUUID();
    const address = accounts.find((a) => a.id === accountId)?.email;
    const name = owners.length > 1 && address ? address : numberedName(i + 1);
    list.push({ id, name, html: html.get(accountId)! });
    defaults[accountId] = { newMail: id, replies: signatureOnReplies ? id : null };
  }
  return {
    signatureList: [...mail.signatureList, ...list],
    signatureDefaults: { ...defaults, ...mail.signatureDefaults },
    signatures: undefined,
    signature: undefined,
    signatureOnReplies: undefined,
  };
}

/** „Signatur“, „Signatur 2“ und so weiter. */
function numberedName(place: number): string {
  const { movedName } = texts.settings.signatures;
  return place === 1 ? movedName : `${movedName} ${place}`;
}

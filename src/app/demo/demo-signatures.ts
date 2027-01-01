import type { Settings } from "../features/settings/settings-api";
import { COMPANY, WORK_ACCOUNT } from "./demo-data";
import { PRIVATE_ACCOUNT } from "./demo-private-data";
import { say } from "./demo-text";

const WORK = "signatur-arbeit";
const SHORT = "signatur-kurz";
const PRIVATE = "signatur-privat";

/** Drei Signaturen und die Vorgaben für das Arbeits- und das private Konto; die übrigen haben keine. */
export const DEMO_SIGNATURES: Pick<Settings["mail"], "signatureList" | "signatureDefaults"> = {
  signatureList: [
    {
      id: WORK,
      name: say({ de: "Arbeit", en: "Work" }),
      html: say({
        de: `<p>Viele Grüße<br>${WORK_ACCOUNT.displayName}</p><p><strong>${COMPANY}</strong><br>Projektleitung</p>`,
        en: `<p>Kind regards<br>${WORK_ACCOUNT.displayName}</p><p><strong>${COMPANY}</strong><br>Project lead</p>`,
      }),
    },
    {
      id: SHORT,
      name: say({ de: "Kurz", en: "Short" }),
      html: say({ de: "<p>Viele Grüße<br>Alex</p>", en: "<p>Best<br>Alex</p>" }),
    },
    {
      id: PRIVATE,
      name: say({ de: "Privat", en: "Personal" }),
      html: say({ de: "<p>Liebe Grüße<br>Alex</p>", en: "<p>All the best<br>Alex</p>" }),
    },
  ],
  signatureDefaults: {
    [WORK_ACCOUNT.id]: { newMail: WORK, replies: SHORT },
    [PRIVATE_ACCOUNT.id]: { newMail: PRIVATE, replies: PRIVATE },
  },
};

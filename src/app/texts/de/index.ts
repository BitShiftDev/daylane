import calendarLocale from "fullcalendar/locales/de";

import type { LanguagePack } from "../texts";
import type { TextsLike } from "../texts-like";
import { accounts } from "./accounts";
import { autoReply } from "./auto-reply";
import { changes } from "./changes";
import { common } from "./common";
import { compose } from "./compose";
import { finder } from "./finder";
import { mail } from "./mail";
import { settings } from "./settings";
import { shortcuts } from "./shortcuts";
import { signIn } from "./sign-in";
import { workspace } from "./workspace";

/** Deutsch ist die Vorlage: Seine Form gibt vor, was jede Sprache enthalten muss. */
const texts = {
  accounts,
  autoReply,
  changes,
  common,
  compose,
  finder,
  mail,
  settings,
  shortcuts,
  signIn,
  workspace,
};

export type Texts = TextsLike<typeof texts>;

export const german: LanguagePack = { texts, calendarLocale };

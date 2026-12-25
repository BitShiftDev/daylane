import calendarLocale from "fullcalendar/locales/de";

import type { LanguagePack } from "../texts";
import type { TextsLike } from "../texts-like";
import { accounts } from "./accounts";
import { autoReply } from "./auto-reply";
import { calendar } from "./calendar";
import { changes } from "./changes";
import { common } from "./common";
import { compose } from "./compose";
import { contacts } from "./contacts";
import { finder } from "./finder";
import { lane } from "./lane";
import { mail } from "./mail";
import { ruleSentences } from "./rule-sentences";
import { rules } from "./rules";
import { settings } from "./settings";
import { shortcuts } from "./shortcuts";
import { signIn } from "./sign-in";
import { workspace } from "./workspace";

/** Deutsch ist die Vorlage: Seine Form gibt vor, was jede Sprache enthalten muss. */
const texts = {
  accounts,
  autoReply,
  calendar,
  changes,
  common,
  compose,
  contacts,
  finder,
  lane,
  mail,
  ruleSentences,
  rules,
  settings,
  shortcuts,
  signIn,
  workspace,
};

export type Texts = TextsLike<typeof texts>;

export const german: LanguagePack = { texts, calendarLocale };

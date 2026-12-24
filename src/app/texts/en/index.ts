import calendarLocale from "fullcalendar/locales/en-gb";

import type { LanguagePack } from "../texts";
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

export const english: LanguagePack = { texts, calendarLocale };

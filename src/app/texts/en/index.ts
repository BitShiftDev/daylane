import calendarLocale from "fullcalendar/locales/en-gb";

import type { LanguagePack } from "../texts";
import { accounts } from "./accounts";
import { changes } from "./changes";
import { common } from "./common";
import { finder } from "./finder";
import { settings } from "./settings";
import { shortcuts } from "./shortcuts";
import { signIn } from "./sign-in";
import { workspace } from "./workspace";

const texts = { accounts, changes, common, finder, settings, shortcuts, signIn, workspace };

export const english: LanguagePack = { texts, calendarLocale };

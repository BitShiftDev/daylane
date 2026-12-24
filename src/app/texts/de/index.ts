import calendarLocale from "fullcalendar/locales/de";

import type { LanguagePack } from "../texts";
import type { TextsLike } from "../texts-like";
import { accounts } from "./accounts";
import { changes } from "./changes";
import { common } from "./common";
import { finder } from "./finder";
import { settings } from "./settings";
import { shortcuts } from "./shortcuts";
import { signIn } from "./sign-in";
import { workspace } from "./workspace";

/** Deutsch ist die Vorlage: Seine Form gibt vor, was jede Sprache enthalten muss. */
const texts = { accounts, changes, common, finder, settings, shortcuts, signIn, workspace };

export type Texts = TextsLike<typeof texts>;

export const german: LanguagePack = { texts, calendarLocale };

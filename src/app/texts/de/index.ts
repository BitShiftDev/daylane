import calendarLocale from "fullcalendar/locales/de";

import type { LanguagePack } from "../texts";
import type { TextsLike } from "../texts-like";
import { common } from "./common";
import { signIn } from "./sign-in";

/** Deutsch ist die Vorlage: Seine Form gibt vor, was jede Sprache enthalten muss. */
const texts = { common, signIn };

export type Texts = TextsLike<typeof texts>;

export const german: LanguagePack = { texts, calendarLocale };

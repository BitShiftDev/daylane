import calendarLocale from "fullcalendar/locales/en-gb";

import type { LanguagePack } from "../texts";
import { common } from "./common";
import { signIn } from "./sign-in";

export const english: LanguagePack = { texts: { common, signIn }, calendarLocale };

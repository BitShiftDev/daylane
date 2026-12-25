import { EmptyView } from "../../shared/empty-state";
import { texts } from "../../texts/texts";
import type { MailListState } from "../mail/mail-store";

const t = texts.lane.arrived;

/** Was „Angekommen“ ohne offene Mails zeigt; `planned` Mails liegen auf der Zeitspur. */
export function emptyArrivedView(state: MailListState, planned: number): EmptyView {
  if (state === "loading") {
    return { icon: "refresh", pose: "denkt", title: t.loading };
  }
  const view: EmptyView =
    planned > 0
      ? { icon: "check", title: t.allPlanned, hint: t.allPlannedHint(planned) }
      : { icon: "check", title: t.empty, hint: t.emptyHint };
  // Ohne geglückten Abruf kann noch etwas fehlen; gefeiert wird dann nicht.
  return state === "known"
    ? { ...view, pose: "freude", variant: "large" }
    : { ...view, pose: "schaut" };
}

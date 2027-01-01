import { LabelRow, allLabelRows } from "./label-tree";
import type { MailLabel } from "./mail-label-store";

/** Ob alle gewählten Mails ein Label tragen, nur manche oder keine. */
export type LabelState = "all" | "some" | "none";

/** Was jemand in der Auswahl geändert hat, nach ID des Labels. */
export type LabelChoice = ReadonlyMap<string, Exclude<LabelState, "some">>;

/** Zustand der Labels, die mindestens eine der Mails trägt; `carried` nennt sie je Mail. */
export function statesOf(carried: readonly (readonly string[])[]): ReadonlyMap<string, LabelState> {
  const counts = new Map<string, number>();
  for (const id of carried.flat()) {
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  return new Map(
    [...counts].map(([id, count]) => [id, count === carried.length ? "all" : "some"]),
  );
}

/** Zustand nach dem nächsten Klick. Wo ihn nur manche trugen, führt der Weg dorthin zurück. */
export function nextState(state: LabelState, before: LabelState): LabelState {
  switch (state) {
    case "some":
      return "all";
    case "all":
      return "none";
    case "none":
      return before === "some" ? "some" : "all";
  }
}

/** Welche der Labels die Mails bekommen und welche sie verlieren. */
export function changeOf(
  before: ReadonlyMap<string, LabelState>,
  choice: LabelChoice,
  labels: readonly MailLabel[],
): { add: string[]; remove: string[] } {
  const changed = (to: LabelState) =>
    labels
      .map(({ id }) => id)
      .filter((id) => choice.get(id) === to && (before.get(id) ?? "none") !== to);
  return { add: changed("all"), remove: changed("none") };
}

/** Klein und ohne Akzente, damit „arzt“ auch „Ärzte“ findet. */
const fold = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Ohne Suche der Baum aller Labels, sonst die Treffer mit ihrem ganzen Namen. */
export function matchingRows(labels: readonly MailLabel[], query: string): LabelRow[] {
  const rows = allLabelRows(labels);
  const wanted = fold(query.trim());
  return wanted
    ? rows
        .filter(({ label }) => fold(label.name).includes(wanted))
        .map((row) => ({ ...row, name: row.label.name, depth: 0 }))
    : rows;
}

import type { IconName } from "../../shared/icons/icons";

/** Ein Eintrag im Suchfeld. */
export interface FinderItem {
  id: string;
  icon: IconName;
  title: string;
  detail?: string;
  /** Konto, aus dem der Treffer stammt; unter „Alle Konten“ steht es dabei. */
  accountId?: string;
  /** Weitere Wörter, unter denen der Eintrag zu finden ist. */
  also?: string;
  /** Führt nirgendwohin; der Fokus gehört danach wieder dorthin, wo er war. */
  stays?: boolean;
  run: () => void;
}

export interface FinderGroup {
  label: string;
  items: FinderItem[];
}

/** Klein und ohne Akzente, damit „kohler“ auch „Köhler“ findet. */
function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Einträge, in denen jedes Wort von `query` ein Wort beginnt; ohne `query` alle. */
export function matching(items: readonly FinderItem[], query: string, limit: number): FinderItem[] {
  const typed = fold(query).split(/\s+/).filter(Boolean);
  return items
    .filter((item) => {
      const words = fold(`${item.title} ${item.also ?? ""}`).split(/[^\p{L}\p{N}]+/u);
      return typed.every((t) => words.some((w) => w.startsWith(t)));
    })
    .slice(0, limit);
}

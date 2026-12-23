/** Etwas, das zu genau einem Konto gehört. */
export interface Owned {
  accountId: string;
}

/** Eine ID samt dem Konto, in dem sie gilt. */
export interface OwnedId extends Owned {
  id: string;
}

/**
 * Beides in einer Zeichenkette, für Schlüssel unter „Alle Konten“; Konto-IDs
 * enthalten keine Leerzeichen.
 */
export function ownedKey(accountId: string, id: string): string {
  return `${accountId} ${id}`;
}

/** Liest für jedes Konto und hält fest, wem was gehört; in der Reihenfolge von `accountIds`. */
export async function loadOwned<T extends object>(
  accountIds: readonly string[],
  load: (accountId: string) => Promise<readonly T[]>,
): Promise<(T & Owned)[]> {
  const lists = await Promise.all(
    accountIds.map(async (accountId) =>
      (await load(accountId)).map((item) => ({ ...item, accountId })),
    ),
  );
  return lists.flat();
}

/** Gruppiert nach `key`; die Reihenfolge bleibt. */
export function groupBy<T>(items: readonly T[], key: (item: T) => string): T[][] {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const group = groups.get(key(item));
    if (group) {
      group.push(item);
    } else {
      groups.set(key(item), [item]);
    }
  }
  return [...groups.values()];
}

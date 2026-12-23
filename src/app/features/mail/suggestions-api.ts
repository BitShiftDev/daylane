import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Herkunft eines Vorschlags, Spiegel von `SuggestionSource` in `src-tauri/src/commands/recipients.rs`. */
export type SuggestionSource = "contact" | "recent" | "directory";

/** Ein Adressvorschlag, Spiegel von `RecipientSuggestion` in Rust. */
export interface RecipientSuggestion {
  name: string | null;
  address: string;
  source: SuggestionSource;
}

/** Zugriff auf die Adressvorschläge des Rust-Kerns. */
@Service()
export class SuggestionsApi {
  /** Vorschläge aus Kontakten und Mails, beste zuerst; geht offline. */
  suggestRecipients(
    accountId: string,
    query: string,
    limit: number,
  ): Promise<RecipientSuggestion[]> {
    return invoke("suggest_recipients", { accountId, query, limit });
  }

  /** Vorschläge vom Anbieter (`/me/people`); leer, wenn nicht eingeschaltet. */
  suggestPeople(accountId: string, query: string, limit: number): Promise<RecipientSuggestion[]> {
    return invoke("suggest_people", { accountId, query, limit });
  }
}

/**
 * Lokale Vorschläge, danach die vom Anbieter, ohne Doppelte und ohne
 * Adressen, die schon in der Zeile stehen (`exclude`, kleingeschrieben).
 */
export function mergeSuggestions(
  local: readonly RecipientSuggestion[],
  directory: readonly RecipientSuggestion[],
  exclude: ReadonlySet<string>,
  limit: number,
): RecipientSuggestion[] {
  const seen = new Set(exclude);
  const merged: RecipientSuggestion[] = [];
  for (const suggestion of [...local, ...directory]) {
    const key = suggestion.address.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      merged.push(suggestion);
    }
  }
  return merged.slice(0, limit);
}

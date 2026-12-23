import type { Account } from "./account-api";

export interface AccountMarkStyle {
  initials: string;
  /** Farbton in Grad. */
  hue: number;
}

/** Weit auseinanderliegende Farbtöne, in der Reihenfolge der Konten. */
const HUES = [222, 158, 18, 288, 42, 196, 336, 96];

/**
 * Kürzel und Farbe je Konto. Wer mehrere Konten unter demselben Namen hat,
 * bekäme überall dasselbe Kürzel; dann zählt die Adresse samt Domain.
 */
export function accountMarks(accounts: readonly Account[]): Map<string, AccountMarkStyle> {
  const byName = accounts.map((a) => initials(a.displayName ?? localPart(a.email)));
  return new Map(
    accounts.map((account, i) => {
      const unique = byName.every((other, j) => j === i || other !== byName[i]);
      return [
        account.id,
        { initials: unique ? byName[i] : addressInitials(account.email), hue: HUES[i % HUES.length] },
      ];
    }),
  );
}

function initials(name: string): string {
  const words = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const [first = "?", last = ""] = [words[0], words.length > 1 ? words[words.length - 1] : ""];
  return (first.charAt(0) + last.charAt(0)).toUpperCase();
}

function addressInitials(email: string): string {
  return (email.charAt(0) + (email.split("@")[1] ?? "").charAt(0)).toUpperCase();
}

function localPart(email: string): string {
  return email.split("@")[0];
}

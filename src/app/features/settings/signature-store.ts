import { Service, computed, effect, inject } from "@angular/core";

import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import { moveLegacySignatures } from "./legacy-signatures";
import type { Signature, SignatureDefaults } from "./settings-api";
import { SettingsStore } from "./settings-store";

/** Wofür ein Konto eine Vorgabe hat; `replies` gilt auch für Weiterleitungen. */
export type SignatureUse = keyof SignatureDefaults;

const NO_DEFAULTS: SignatureDefaults = { newMail: null, replies: null };

/** So heißt eine Signatur in der Oberfläche, auch ohne Namen. */
export function signatureName({ name }: Signature): string {
  return name.trim() || texts.common.unnamed;
}

/**
 * Alle Signaturen und welche davon ein Konto von selbst einsetzt. Die Signaturen
 * gehören keinem Konto, und die Vorgaben überstehen das Abmelden.
 */
@Service()
export class SignatureStore {
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  private readonly moved = computed(() =>
    moveLegacySignatures(this.settings.settings().mail, this.session.accounts()),
  );
  /** Schon mit den umgezogenen, auch wenn sie noch nicht gespeichert sind. */
  private readonly current = computed(() => this.moved() ?? this.settings.settings().mail);

  /** In der Reihenfolge, in der sie dazukamen. */
  readonly list = computed(() => this.current().signatureList);
  /** Signaturen, die einen Text haben. */
  readonly usable = computed(() => this.list().filter(({ html }) => html !== ""));

  constructor() {
    // Liste, Vorgaben und die leeren alten Felder kommen zusammen in die Datei, in einem Schritt.
    effect(() => {
      const moved = this.moved();
      if (moved) {
        this.settings.update("mail", moved);
      }
    });
  }

  /** Signatur, die unter einer Mail aus diesem Konto steht; `null` bei „Keine“ und ohne Text. */
  defaultFor(accountId: string, use: SignatureUse): Signature | null {
    const id = this.defaultsOf(accountId)[use];
    return this.usable().find((s) => s.id === id) ?? null;
  }

  defaultsOf(accountId: string): SignatureDefaults {
    return this.current().signatureDefaults[accountId] ?? NO_DEFAULTS;
  }

  /** IDs der Konten, auch abgemeldeter, bei denen die Signatur Vorgabe ist. */
  accountsWith(id: string): string[] {
    return Object.entries(this.current().signatureDefaults)
      .filter(([, { newMail, replies }]) => newMail === id || replies === id)
      .map(([accountId]) => accountId);
  }

  /** Legt eine leere Signatur an. Gibt es noch keine, wird sie für `accountId` gleich beide Vorgaben. */
  add(accountId: string): Signature {
    const signature = { id: crypto.randomUUID(), name: texts.settings.signatures.add, html: "" };
    const list = this.list();
    if (list.length === 0) {
      this.save([signature], {
        ...this.current().signatureDefaults,
        [accountId]: { newMail: signature.id, replies: signature.id },
      });
    } else {
      this.save([...list, signature]);
    }
    return signature;
  }

  /** Eine inzwischen gelöschte Signatur bleibt gelöscht. */
  change(id: string, change: Partial<Omit<Signature, "id">>): void {
    this.save(this.list().map((s) => (s.id === id ? { ...s, ...change } : s)));
  }

  /** `null` steht für „Keine“. */
  setDefault(accountId: string, use: SignatureUse, id: string | null): void {
    this.save(this.list(), {
      ...this.current().signatureDefaults,
      [accountId]: { ...this.defaultsOf(accountId), [use]: id },
    });
  }

  /** Wo sie Vorgabe war, gilt danach „Keine“. */
  remove(id: string): void {
    const without = (value: string | null) => (value === id ? null : value);
    const defaults = Object.entries(this.current().signatureDefaults).map(
      ([accountId, { newMail, replies }]) =>
        [accountId, { newMail: without(newMail), replies: without(replies) }] as const,
    );
    this.save(
      this.list().filter((s) => s.id !== id),
      Object.fromEntries(defaults),
    );
  }

  private save(
    signatureList: readonly Signature[],
    signatureDefaults = this.current().signatureDefaults,
  ): void {
    this.settings.update("mail", { ...this.moved(), signatureList, signatureDefaults });
  }
}

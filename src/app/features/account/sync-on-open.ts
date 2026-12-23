import { Signal, effect, inject, untracked } from "@angular/core";

import type { ShownAccount } from "./own-account";
import { SessionStore } from "./session-store";

interface SyncedStore {
  /** `null`, solange für das gezeigte Konto noch nichts abgeglichen ist. */
  readonly lastSync: Signal<unknown>;
  syncAll(): Promise<void>;
}

/**
 * Gleicht beim Öffnen einer Ansicht ab, falls das gezeigte Konto noch nicht
 * abgeglichen ist, und wieder, wenn ein anderes an seine Stelle tritt. Sonst
 * genügt der Abruf im Hintergrund. Aufruf im Konstruktor.
 */
export function syncOnOpen(
  store: SyncedStore,
  session: ShownAccount = inject(SessionStore),
): void {
  effect(() => {
    if (session.view()) {
      untracked(() => {
        if (!store.lastSync()) {
          void store.syncAll();
        }
      });
    }
  });
}

import { DestroyRef, inject } from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import { SessionStore } from "./session-store";

/** Ereignis des Rust-Kerns zu einem Konto; Spiegel von `AccountEvent` in `commands/accounts.rs`. */
export type AccountEvent<T = unknown> = T & { accountId: string };

/**
 * Hört auf ein Ereignis des Rust-Kerns, solange der aufrufende Dienst lebt.
 * Der Kern gleicht jedes angemeldete Konto ab; `handle` bekommt nur, was zum
 * gezeigten gehört. Aufruf im Konstruktor.
 */
export function onAccountEvent<T>(name: string, handle: (payload: T) => void): void {
  const session = inject(SessionStore);
  const listener = listen<AccountEvent<T>>(name, ({ payload: { accountId, ...content } }) => {
    if (session.shows(accountId)) {
      handle(content as T);
    }
  });
  inject(DestroyRef).onDestroy(() => {
    void listener.then((unlisten) => unlisten()).catch(() => undefined);
  });
}

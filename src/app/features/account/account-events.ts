import { DestroyRef, inject } from "@angular/core";
import { listen } from "@tauri-apps/api/event";

import type { ShownAccount } from "./own-account";
import { SessionStore } from "./session-store";

/** Ereignis des Rust-Kerns zu einem Konto; Spiegel von `AccountEvent` in `commands/accounts.rs`. */
export type AccountEvent<T = unknown> = T & { accountId: string };

/**
 * Hört auf ein Ereignis des Rust-Kerns, solange der aufrufende Dienst lebt.
 * Der Kern gleicht jedes angemeldete Konto ab; `handle` bekommt nur, was zum
 * gezeigten gehört. Aufruf im Konstruktor.
 */
export function onAccountEvent<T>(
  name: string,
  handle: (payload: T) => void,
  session: ShownAccount = inject(SessionStore),
): void {
  onAnyAccountEvent<T>(name, (payload, accountId) => {
    if (session.shows(accountId)) {
      handle(payload);
    }
  });
}

/** Wie `onAccountEvent`, aber für alle Konten, auch die gerade nicht gezeigten. */
export function onAnyAccountEvent<T>(
  name: string,
  handle: (payload: T, accountId: string) => void,
): void {
  const listener = listen<AccountEvent<T>>(name, ({ payload: { accountId, ...content } }) =>
    handle(content as T, accountId),
  );
  inject(DestroyRef).onDestroy(() => {
    void listener.then((unlisten) => unlisten()).catch(() => undefined);
  });
}

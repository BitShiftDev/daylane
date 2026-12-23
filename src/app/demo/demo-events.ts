import { emit } from "@tauri-apps/api/event";

import { DEMO_ACCOUNT } from "./demo-data";

/** Ereignis zum Konto der Demo, wie `emit_for` im Rust-Kern. */
export function emitForAccount(event: string, content: object = {}): void {
  void emit(event, { ...content, accountId: DEMO_ACCOUNT.id });
}

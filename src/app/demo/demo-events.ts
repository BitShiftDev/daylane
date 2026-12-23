import { emit } from "@tauri-apps/api/event";

/** Ereignis zu einem Konto der Demo, wie `emit_for` im Rust-Kern. */
export function emitForAccount(accountId: string, event: string, content: object = {}): void {
  void emit(event, { ...content, accountId });
}

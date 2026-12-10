import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";

import type {
  Account,
  AuthStatus,
  CommandError,
  MessageSummary,
} from "../features/account/account-api";

/** Antwort auf ein Kommando: Wert, Fehler oder eine Funktion der Argumente. */
type Handler = (args: Record<string, unknown>) => unknown;

/**
 * Ersetzt die Rust-Kommandos im Test. Unbekannte Kommandos schlagen fehl,
 * damit kein Aufruf unbemerkt bleibt. `calls` hält alle Aufrufe fest.
 */
export class MockCommands {
  readonly calls: { cmd: string; args: Record<string, unknown> }[] = [];
  private readonly handlers = new Map<string, Handler>();

  constructor() {
    mockIPC((cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      this.calls.push({ cmd, args });
      const handler = this.handlers.get(cmd);
      if (!handler) {
        throw new Error(`Kein Testverhalten für Kommando ${cmd}`);
      }
      return handler(args);
    });
  }

  /** Kommando liefert `value`. */
  returns(cmd: string, value: unknown): this {
    this.handlers.set(cmd, () => value);
    return this;
  }

  /** Kommando schlägt mit `error` fehl, wie ein `Err` aus Rust. */
  fails(cmd: string, error: CommandError): this {
    this.handlers.set(cmd, () => Promise.reject(error));
    return this;
  }

  /** Kommando antwortet erst, wenn der Test `resolve` aufruft. */
  waits(cmd: string): { resolve: (value: unknown) => void } {
    let resolve!: (value: unknown) => void;
    const pending = new Promise((r) => (resolve = r));
    this.handlers.set(cmd, () => pending);
    return { resolve: (value) => resolve(value) };
  }

  count(cmd: string): number {
    return this.calls.filter((c) => c.cmd === cmd).length;
  }

  clear(): void {
    clearMocks();
  }
}

export const ACCOUNT: Account = {
  id: "user-1",
  email: "alex.neumann@example.org",
  displayName: "Alex Neumann",
};

export function status(overrides: Partial<AuthStatus> = {}): AuthStatus {
  return {
    account: null,
    configured: true,
    problem: null,
    configPath: "/home/test/.config/io.github.BitShiftDev.daylane/config.json",
    ...overrides,
  };
}

export function message(overrides: Partial<MessageSummary> = {}): MessageSummary {
  return {
    id: "msg-1",
    subject: "Abstimmung Projektplan Q1",
    fromName: "Anna Berger",
    fromAddress: "anna.berger@example.org",
    receivedAt: "2026-12-08T07:42:10Z",
    isRead: false,
    preview: "Hallo zusammen, anbei der Entwurf.",
    ...overrides,
  };
}

import { texts } from "../texts/texts";

/** Fehlerarten der Rust-Kommandos, Spiegel von `ErrorKind` in `src-tauri/src/commands`. */
export type ErrorKind =
  | "notConfigured"
  | "signedOut"
  | "reauthRequired"
  /** Für diese Funktion fehlt noch eine Zustimmung bei Microsoft. */
  | "consentRequired"
  | "cancelled"
  | "denied"
  /** Die Organisation lässt Daylane erst nach einer Freigabe durch ihre IT zu. */
  | "adminConsentRequired"
  /** Statt des erwarteten Kontos hat sich ein anderes angemeldet. */
  | "otherAccount"
  /** Auf das geteilte Postfach hat das Konto keinen Zugriff (mehr). */
  | "noAccess"
  | "network"
  /** Der Anbieter antwortet gerade nur mit einem Serverfehler. */
  | "unavailable"
  | "notFound"
  | "invalid"
  | "other";

export interface CommandError {
  kind: ErrorKind;
  message: string;
}

/** Wandelt jede Ablehnung von `invoke` in einen `CommandError`. */
export function toCommandError(error: unknown): CommandError {
  if (
    typeof error === "object" &&
    error !== null &&
    "kind" in error &&
    "message" in error
  ) {
    return error as CommandError;
  }
  return { kind: "other", message: String(error) };
}

/** Text für eine Fehlermeldung in der Oberfläche. */
export function describeError(error: CommandError): string {
  switch (error.kind) {
    case "reauthRequired":
      return texts.common.errors.reauthRequired;
    case "network":
      return texts.common.errors.network(error.message);
    default:
      return error.message;
  }
}

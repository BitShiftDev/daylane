import type { TextsLike } from "../texts-like";

/** Was mehrere Bereiche gleich sagen. */
export const common = {
  cancel: "Abbrechen",
  dismiss: "Meldung schließen",
  /** Fehler, deren Text die Oberfläche statt des Kerns bestimmt (`command-error.ts`). */
  errors: {
    reauthRequired: "Die Anmeldung ist abgelaufen. Bitte melde dich erneut an.",
    network: (reason: string) => `Keine Verbindung zu Microsoft: ${reason}`,
  },
};

export type CommonTexts = TextsLike<typeof common>;

import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Spiegel von `AutoReply` in `src-tauri/src/model.rs`. */
export interface AutoReply {
  mode: "off" | "always" | "scheduled";
  /** Beginn und Ende in UTC, nur bei `scheduled`. */
  start: string | null;
  end: string | null;
  /** HTML für Absender aus der eigenen Organisation. */
  internalMessage: string;
  /** HTML für alle anderen Absender. */
  externalMessage: string;
  externalAudience: AutoReplyAudience;
}

/** Welche Absender außerhalb der Organisation eine Antwort bekommen. */
export type AutoReplyAudience = "none" | "contacts" | "all";

/** Tauri-Kommandos für die Abwesenheitsnotiz. */
@Service()
export class AutoReplyApi {
  /** Ohne Zustimmung bei Microsoft scheitert das mit `consentRequired`. */
  load(): Promise<AutoReply> {
    return invoke("auto_reply");
  }

  /** Zurück kommt, was danach beim Anbieter gilt. */
  save(reply: AutoReply): Promise<AutoReply> {
    return invoke("save_auto_reply", { reply });
  }

  /** Öffnet Microsofts Seite für die Zustimmung im Browser und wartet darauf. */
  allow(): Promise<void> {
    return invoke("allow_auto_reply");
  }
}

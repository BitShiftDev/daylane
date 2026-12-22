import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Eine eingeplante Mail im Posteingang; Spiegel von `MailPlan` in `commands/plans.rs`. */
export interface MailPlan {
  messageId: string;
  folderId: string;
  conversationId: string | null;
  subject: string | null;
  fromName: string | null;
  fromAddress: string | null;
  /** UTC, `YYYY-MM-DDTHH:MM:SSZ`. */
  start: string;
}

/** Zeitpunkt im Format des Rust-Kerns. */
export function planTime(start: Date): string {
  return start.toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** Tauri-Kommandos zum Einplanen von Mails. */
@Service()
export class PlanApi {
  /** Auch vergangene; ob ein Platz noch gilt, entscheidet `PlanStore`. */
  plans(): Promise<MailPlan[]> {
    return invoke("mail_plans");
  }

  /** Legt eine Mail auf `start` oder verlegt sie dorthin; kennzeichnet sie auch. */
  plan(messageId: string, start: string): Promise<void> {
    return invoke("plan_mail", { messageId, start });
  }

  unplan(messageId: string): Promise<void> {
    return invoke("unplan_mail", { messageId });
  }
}

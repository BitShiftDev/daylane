import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Ein von Hand sortierter Absender; Spiegel von `SenderGroup` in `commands/arrived.rs`. */
export interface SenderGroup {
  /** Klein geschrieben. */
  address: string;
  isPerson: boolean;
}

/** Spiegel von `ArrivedState` in `commands/arrived.rs`. */
export interface ArrivedState {
  /** Ältere Mails stehen nur im Posteingang, UTC. */
  since: string;
  /** Wohin Erledigtes geht, wenn es keinen Archivordner gibt. */
  doneFolderId: string | null;
  senders: SenderGroup[];
}

/** Tauri-Kommandos für „Angekommen“. */
@Service()
export class ArrivedApi {
  /** Der erste Aufruf für ein Konto legt den Beginn fest. */
  state(accountId: string): Promise<ArrivedState> {
    return invoke("arrived_state", { accountId });
  }

  setSenderGroup(accountId: string, address: string, isPerson: boolean): Promise<void> {
    return invoke("set_sender_group", { accountId, address, isPerson });
  }

  setDoneFolder(accountId: string, folderId: string): Promise<void> {
    return invoke("set_done_folder", { accountId, folderId });
  }
}

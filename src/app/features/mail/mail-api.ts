import { Service } from "@angular/core";
import { invoke } from "@tauri-apps/api/core";

/** Standardrollen, die `sync::WELL_KNOWN_FOLDERS` in Rust kennt. */
export type FolderRole =
  | "inbox"
  | "drafts"
  | "sentitems"
  | "outbox"
  | "archive"
  | "junkemail"
  | "deleteditems";

/** Spiegel der Rust-Typen in `src-tauri/src/commands`. */
export interface FolderSummary {
  id: string;
  parentId: string | null;
  name: string;
  role: FolderRole | null;
  unreadCount: number;
  totalCount: number;
}

export interface MessageSummary {
  id: string;
  conversationId: string | null;
  subject: string | null;
  fromName: string | null;
  fromAddress: string | null;
  receivedAt: string | null;
  isRead: boolean;
  hasAttachments: boolean;
  isFlagged: boolean;
  preview: string | null;
}

export interface SyncSummary {
  foldersChanged: number;
  messagesChanged: number;
}

/** Tauri-Kommandos für Ordner und Mails. */
@Service()
export class MailApi {
  /** Ordnerliste und Posteingang abgleichen. */
  syncMail(): Promise<SyncSummary> {
    return invoke("sync_mail");
  }

  /** Mails eines Ordners abgleichen; liefert die Zahl der Änderungen. */
  syncFolder(folderId: string): Promise<number> {
    return invoke("sync_folder", { folderId });
  }

  mailFolders(): Promise<FolderSummary[]> {
    return invoke("mail_folders");
  }

  folderMessages(folderId: string, limit: number): Promise<MessageSummary[]> {
    return invoke("folder_messages", { folderId, limit });
  }
}

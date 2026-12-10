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
  folderId: string;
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

/** Eine Konversation, wie sie die Liste eines Ordners zeigt. */
export interface ConversationSummary {
  /** Neueste Mail der Konversation in diesem Ordner. */
  latest: MessageSummary;
  /** Mails über alle Ordner, ohne Gelöschte und Junk (außer in diesen Ordnern). */
  messageCount: number;
  unreadCount: number;
  hasAttachments: boolean;
  isFlagged: boolean;
}

export interface Recipient {
  name: string | null;
  address: string | null;
}

export type BodyType = "html" | "text";

/** Mailtext, unverändert vom Anbieter; HTML ist noch nicht bereinigt. */
export interface MessageBody {
  contentType: BodyType;
  content: string;
}

export interface MessageDetail {
  toRecipients: Recipient[];
  ccRecipients: Recipient[];
  body: MessageBody;
}

export interface SyncSummary {
  foldersChanged: number;
  messagesChanged: number;
}

/** Tauri-Kommandos für Ordner und Mails. */
@Service()
export class MailApi {
  /** Ordnerliste, Posteingang und gesendete Elemente abgleichen. */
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

  /** Konversationen mit Mails im Ordner, nach ihrer neuesten Mail dort sortiert. */
  folderConversations(folderId: string, limit: number): Promise<ConversationSummary[]> {
    return invoke("folder_conversations", { folderId, limit });
  }

  /** Alle Mails der Konversation einer Mail, älteste zuerst, aus Sicht des Ordners. */
  conversationMessages(folderId: string, messageId: string): Promise<MessageSummary[]> {
    return invoke("conversation_messages", { folderId, messageId });
  }

  /** Empfänger und Text; der Text wird bei Bedarf beim Anbieter geholt. */
  messageDetail(messageId: string): Promise<MessageDetail> {
    return invoke("message_detail", { messageId });
  }

  /** Öffnet einen Link aus einer Mail im Systembrowser (nur http, https, mailto). */
  openLink(url: string): Promise<void> {
    return invoke("open_link", { url });
  }
}

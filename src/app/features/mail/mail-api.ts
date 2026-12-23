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

/** Woher ein gelöschter Ordner kam; `parentId` ist `null` auf oberster Ebene. */
export interface FolderOrigin {
  name: string;
  parentId: string | null;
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
  categories: string[];
  /** Vermutlich von einem Menschen, nach der Adresse des Absenders. */
  fromPerson: boolean;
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

/** Art einer ausgehenden Mail, Spiegel von `ComposeKind` in Rust. */
export type ComposeKind = "new" | "reply" | "replyAll" | "forward";

/** Eine Mail zum Senden; bei Antworten setzt der Anbieter das Zitat darunter. */
export interface OutgoingMail {
  /** Entwurf, aus dem die Mail entsteht; seine Anhänge gehen mit. */
  id: string | null;
  kind: ComposeKind;
  sourceMessageId: string | null;
  subject: string;
  to: Recipient[];
  cc: Recipient[];
  bcc: Recipient[];
  /** HTML aus dem Editor, ohne Zitat. */
  bodyHtml: string;
  /** Fester Zeitpunkt (UTC, ohne Millisekunden); `null` sendet nach der Bedenkzeit. */
  sendAt: string | null;
}

/** `queued`: wartet auf den (nächsten) Versuch; `failed`: vom Anbieter abgelehnt. */
export type OutboxStatus = "queued" | "failed";

/** Eine Mail, die noch nicht beim Anbieter angekommen ist. */
export interface OutboxItem {
  id: string;
  kind: ComposeKind;
  subject: string;
  to: Recipient[];
  status: OutboxStatus;
  attempts: number;
  lastError: string | null;
  createdAt: string;
  /** Beim ersten Versuch das Ende der Bedenkzeit oder der gewählte Zeitpunkt. */
  nextAttemptAt: string;
  /** Entwurf beim Anbieter; er steht bis zum Senden noch im Entwurfsordner. */
  remoteDraftId: string | null;
}

/** Ein Entwurf zum Speichern; `id` ist beim ersten Speichern `null`. */
export interface DraftInput {
  id: string | null;
  kind: ComposeKind;
  sourceMessageId: string | null;
  subject: string;
  to: Recipient[];
  cc: Recipient[];
  bcc: Recipient[];
  /** HTML aus dem Editor, ohne Zitat. */
  bodyHtml: string;
}

/** Ein lokaler Entwurf in der Liste des Entwurfsordners. */
export interface DraftItem {
  id: string;
  kind: ComposeKind;
  subject: string;
  to: Recipient[];
  preview: string;
  updatedAt: string;
  /** Derselbe Entwurf beim Anbieter, falls schon hochgeladen. */
  remoteDraftId: string | null;
  hasAttachments: boolean;
  lastError: string | null;
}

/** Eine Datei, die an einer ausgehenden Mail hängt. */
export interface AttachmentItem {
  id: string;
  name: string;
  contentType: string;
  size: number;
  /** Bild im Text, der mit `cid:` darauf verweist; `null` bei gewöhnlichen Anhängen. */
  contentId: string | null;
}

/** Alles zum Weiterbearbeiten eines Entwurfs. */
export interface DraftDetail {
  id: string;
  kind: ComposeKind;
  /** Bezugsmail, falls sie noch lokal liegt. */
  source: MessageSummary | null;
  sourceMessageId: string | null;
  subject: string;
  to: Recipient[];
  cc: Recipient[];
  bcc: Recipient[];
  bodyHtml: string;
  attachments: AttachmentItem[];
  /** Anhänge, die nur beim Anbieter liegen (etwa in Outlook angehängt). */
  hasRemoteAttachments: boolean;
}

/** `file`: Datei; `item`: angehängte Mail (als .eml); `reference`: Link in die Cloud. */
export type AttachmentKind = "file" | "item" | "reference";

/** Anhang einer empfangenen Mail, ohne Inhalt. */
export interface RemoteAttachment {
  id: string;
  name: string;
  contentType: string | null;
  size: number;
  isInline: boolean;
  kind: AttachmentKind;
}

/** Ein im Download-Ordner gespeicherter Anhang. */
export interface SavedFile {
  path: string;
  name: string;
  /** Das System darf die Datei gefahrlos öffnen (Dokument, Bild, Text). */
  canOpen: boolean;
}

/** Eine Mail-Aktion, Spiegel von `MailAction` in Rust. */
export type MailAction =
  | { action: "markRead" }
  | { action: "markUnread" }
  | { action: "flag" }
  | { action: "unflag" }
  | { action: "archive" }
  | { action: "delete" }
  | { action: "move"; folderId: string };

/** Was eine wartende Änderung an einer Mail tut; `delete` heißt endgültig löschen. */
export type MailChangeAction = "markRead" | "markUnread" | "flag" | "unflag" | "categorize" | "move" | "delete";

/** Eine eigene Änderung an einer Mail, die noch nicht beim Anbieter ist. */
export interface MailChange {
  id: string;
  action: MailChangeAction;
  /** Zielordner beim Verschieben. */
  folderName: string | null;
  folderRole: FolderRole | null;
  subject: string;
  status: OutboxStatus;
  attempts: number;
  lastError: string | null;
  createdAt: string;
  nextAttemptAt: string;
}

/** Größte Datei, die Graph als Anhang annimmt; Spiegel von `MAX_ATTACHMENT_SIZE`. */
export const MAX_ATTACHMENT_SIZE = 150 * 1024 * 1024;

/** Größtes Bild im Text; Spiegel von `MAX_IMAGE_SIZE`. */
export const MAX_INLINE_IMAGE_SIZE = 10 * 1024 * 1024;

/**
 * Inhalt für `add_attachment`: 4 Byte Länge der Angaben (Little Endian), die
 * Angaben als JSON, dann die Datei. So kommen die Bytes ohne Umweg über JSON
 * im Rust-Kern an.
 */
export function attachmentPayload(
  outboxId: string,
  name: string,
  contentType: string,
  content: Uint8Array,
  inline = false,
): Uint8Array {
  const header = new TextEncoder().encode(JSON.stringify({ outboxId, name, contentType, inline }));
  const payload = new Uint8Array(4 + header.length + content.length);
  new DataView(payload.buffer).setUint32(0, header.length, true);
  payload.set(header, 4);
  payload.set(content, 4 + header.length);
  return payload;
}

/** Liest einen Inhalt von `attachmentPayload`; für Demo und Tests. */
export function readAttachmentPayload(payload: Uint8Array): {
  outboxId: string;
  name: string;
  contentType: string;
  inline: boolean;
  content: Uint8Array;
} {
  const length = new DataView(payload.buffer, payload.byteOffset).getUint32(0, true);
  const header = JSON.parse(new TextDecoder().decode(payload.subarray(4, 4 + length)));
  return { ...header, content: payload.subarray(4 + length) };
}

/** Ein Bild, das der Mailtext selbst zeigt, etwa das Logo einer Signatur. */
export interface InlineImage {
  /** Worauf der Text mit `cid:` verweist. */
  contentId: string;
  /** `data:`-Adresse mit dem Inhalt. */
  url: string;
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

  /** Legt einen Ordner an, ohne `parentId` auf oberster Ebene, und gibt seine ID zurück. */
  createFolder(parentId: string | null, name: string): Promise<string> {
    return invoke("create_mail_folder", { parentId, name });
  }

  renameFolder(folderId: string, name: string): Promise<void> {
    return invoke("rename_mail_folder", { folderId, name });
  }

  /** Verschiebt einen Ordner samt Inhalt nach „Gelöschte Elemente“. */
  trashFolder(folderId: string): Promise<FolderOrigin> {
    return invoke("trash_mail_folder", { folderId });
  }

  /** Holt einen Ordner aus „Gelöschte Elemente“ zurück. */
  restoreFolder(folderId: string, { parentId, name }: FolderOrigin): Promise<void> {
    return invoke("restore_mail_folder", { folderId, parentId, name });
  }

  /** Löscht einen Ordner aus „Gelöschte Elemente“ samt Inhalt endgültig. */
  deleteFolder(folderId: string): Promise<void> {
    return invoke("delete_mail_folder", { folderId });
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

  /** Legt eine Mail in die Outbox; gesendet wird im Hintergrund. */
  queueMail(mail: OutgoingMail): Promise<OutboxItem> {
    return invoke("queue_mail", { mail });
  }

  /** Mails, die noch nicht beim Anbieter angekommen sind, älteste zuerst. */
  outboxItems(): Promise<OutboxItem[]> {
    return invoke("outbox_items");
  }

  retryOutboxItem(id: string): Promise<void> {
    return invoke("retry_outbox_item", { id });
  }

  /** Holt eine Mail zurück, die noch auf ihren Zeitpunkt wartet; sie ist dann wieder ein Entwurf. */
  recallOutboxItem(id: string): Promise<DraftDetail> {
    return invoke("recall_outbox_item", { id });
  }

  /** Nimmt eine Mail aus der Outbox und löscht ihren Entwurf beim Anbieter. */
  discardOutboxItem(id: string): Promise<void> {
    return invoke("discard_outbox_item", { id });
  }

  /** Öffnet einen Link aus einer Mail im Systembrowser (nur http, https, mailto). */
  openLink(url: string): Promise<void> {
    return invoke("open_link", { url });
  }

  /** Speichert einen Entwurf lokal und gibt seine ID zurück; `uploadNow` lädt ihn sofort hoch. */
  saveDraft(draft: DraftInput, uploadNow: boolean): Promise<string> {
    return invoke("save_draft", { draft, uploadNow });
  }

  /** Lokale Entwürfe, zuletzt bearbeitete zuerst. */
  drafts(): Promise<DraftItem[]> {
    return invoke("drafts");
  }

  openDraft(id: string): Promise<DraftDetail> {
    return invoke("open_draft", { id });
  }

  /** Öffnet einen Entwurf aus dem Entwurfsordner, auch einen in Outlook angefangenen. */
  adoptDraft(messageId: string): Promise<DraftDetail> {
    return invoke("adopt_draft", { messageId });
  }

  /** Hängt eine Datei an einen Entwurf; hochgeladen wird im Hintergrund. */
  async addAttachment(outboxId: string, file: File, inline = false): Promise<AttachmentItem> {
    const content = new Uint8Array(await file.arrayBuffer());
    return invoke(
      "add_attachment",
      attachmentPayload(outboxId, file.name, file.type, content, inline),
    );
  }

  removeAttachment(outboxId: string, attachmentId: string): Promise<void> {
    return invoke("remove_attachment", { outboxId, attachmentId });
  }

  /** Anhänge einer empfangenen Mail ohne die Bilder, die ihr Text zeigt; fragt den Anbieter. */
  messageAttachments(messageId: string): Promise<RemoteAttachment[]> {
    return invoke("message_attachments", { messageId });
  }

  /** Bilder, auf die der Mailtext mit `cid:` verweist; fragt den Anbieter. */
  messageInlineImages(messageId: string): Promise<InlineImage[]> {
    return invoke("message_inline_images", { messageId });
  }

  /** Bilder, die der Text eines Entwurfs zeigt. */
  draftInlineImages(id: string): Promise<InlineImage[]> {
    return invoke("draft_inline_images", { id });
  }

  /** Speichert einen Anhang im Download-Ordner. */
  saveAttachment(messageId: string, attachment: RemoteAttachment): Promise<SavedFile> {
    return invoke("save_attachment", {
      messageId,
      attachment: { id: attachment.id, name: attachment.name, kind: attachment.kind },
    });
  }

  /** Druckt ein Dokument aus `mail-print.ts`; `false`, wenn der Druckdialog abgebrochen wurde. */
  printMail(html: string): Promise<boolean> {
    return invoke("print_mail", { html });
  }

  /** Sichert ein Dokument als PDF im Download-Ordner; `name` ohne Endung. */
  saveMailPdf(html: string, name: string): Promise<SavedFile> {
    return invoke("save_mail_pdf", { html, name });
  }

  /** Öffnet einen gespeicherten Anhang oder zeigt ihn im Dateimanager (`reveal`). */
  openSavedFile(path: string, reveal: boolean): Promise<void> {
    return invoke("open_saved_file", { path, reveal });
  }

  /** Mails zu `query` aus allen Ordnern; mit `includeServer` auch beim Anbieter gesucht. */
  searchMessages(query: string, includeServer: boolean): Promise<MessageSummary[]> {
    return invoke("search_messages", { query, includeServer });
  }

  /**
   * Wendet eine Aktion an; mit `wholeConversations` steht jede ID für ihre
   * Konversation im Ordner `folderId`. Gibt die Zahl der geänderten Mails zurück.
   */
  applyMailAction(
    folderId: string,
    messageIds: string[],
    wholeConversations: boolean,
    action: MailAction,
  ): Promise<number> {
    return invoke("apply_mail_action", { folderId, messageIds, wholeConversations, action });
  }

  mailChanges(): Promise<MailChange[]> {
    return invoke("mail_changes");
  }

  retryMailChange(id: string): Promise<void> {
    return invoke("retry_mail_change", { id });
  }

  discardMailChange(id: string): Promise<void> {
    return invoke("discard_mail_change", { id });
  }
}

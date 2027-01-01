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
  /** Ältere Mails fehlen noch und kommen im Hintergrund nach. */
  olderMissing: boolean;
}

/** Ein eigenes Label; Mails nennen nur seine ID. */
export interface LabelSummary {
  id: string;
  /** Ganzer Name; `Verein/Chor` liegt unter `Verein`. */
  name: string;
  /** `#rrggbb`, wie beim Anbieter; `null` ohne eigene Farbe. */
  textColor: string | null;
  backgroundColor: string | null;
  /** Wann es in der Ordnerleiste steht. */
  sidebar: "show" | "showIfUnread" | "hide";
  /** Steht auch in Listen an den Mails, nicht nur an der offenen. */
  inLists: boolean;
  /** Ungelesene Mails, die schon da sind, ohne Gelöschte und Junk. */
  unreadCount: number;
  /** Vielleicht fehlen noch Mails; auch, solange niemand das Label geöffnet hat. */
  olderMissing: boolean;
}

/** Farben eines Labels; Gmail nimmt beide nur zusammen und nur aus seiner Palette. */
export interface LabelColor {
  textColor: string;
  backgroundColor: string;
}

/** Name eines Labels und das, unter dem es liegt; `null` auf oberster Ebene. Auch ein `/` im Namen gliedert. */
export interface LabelPlace {
  parentId: string | null;
  name: string;
}

export interface NewLabel extends Pick<LabelSummary, "sidebar" | "inLists"> {
  place: LabelPlace;
  color: LabelColor | null;
}

/** Was sich an einem Label ändern soll; alles andere bleibt, wie es beim Anbieter ist. */
export interface LabelEdit extends Partial<NewLabel> {
  /** So hieß es, als jemand anfing, es umzubenennen; daran findet ein zweiter Versuch den Rest. */
  formerName?: string;
  /** Nimmt ihm seine Farbe. */
  removesColor?: boolean;
}

/** Was mit einem Label verschwände. */
export interface LabelLoss {
  /** Mails, die es tragen; `null`, wenn der Anbieter es nicht sagt. */
  mails: number | null;
  /** IDs der Labels darunter. */
  below: string[];
}

/** Woher ein gelöschter Ordner kam; `parentId` ist `null` auf oberster Ebene. */
export interface FolderOrigin {
  name: string;
  parentId: string | null;
}

export interface MessageSummary {
  /** Konto oder geteiltes Postfach, in dem die Mail liegt; `id` gilt nur darin. */
  accountId: string;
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
  /** IDs der eigenen Labels dieser Mail. */
  labels: string[];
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
  /** IDs der eigenen Labels aller Mails, die `messageCount` zählt. */
  labels: string[];
  /**
   * Ordner der Mails, denen Verschieben, Archivieren und Löschen gelten: der gezeigte oder, in der
   * Ansicht eines Labels, alle, in denen eine Mail der Konversation es trägt.
   */
  folderIds: string[];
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

/**
 * `queued`: wartet auf den (nächsten) Versuch; `failed`: vom Anbieter abgelehnt;
 * `unclear`: Offen, ob die Mail hinausging, das entscheidet der Nutzer.
 */
export type OutboxStatus = "queued" | "failed" | "unclear";

/** Eine Mail, die noch nicht beim Anbieter angekommen ist. */
export interface OutboxItem {
  id: string;
  kind: ComposeKind;
  subject: string;
  to: Recipient[];
  status: OutboxStatus;
  /** Schon gesendet; nur die Kopie in „Gesendet“ fehlt noch. */
  accepted: boolean;
  attempts: number;
  lastError: string | null;
  /** Wartet, weil das Konto sein Sendelimit erreicht hat; weiter geht es um `nextAttemptAt`. */
  atSendLimit: boolean;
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
  | { action: "move"; folderId: string }
  | LabelAction;

/** Gibt und nimmt eigene Labels; mit `folderId` zieht die Mail dabei um. */
export interface LabelAction {
  action: "label";
  add: string[];
  remove: string[];
  folderId: string | null;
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
  accountId: string,
  outboxId: string,
  name: string,
  contentType: string,
  content: Uint8Array,
  inline = false,
): Uint8Array {
  const header = new TextEncoder().encode(
    JSON.stringify({ accountId, outboxId, name, contentType, inline }),
  );
  const payload = new Uint8Array(4 + header.length + content.length);
  new DataView(payload.buffer).setUint32(0, header.length, true);
  payload.set(header, 4);
  payload.set(content, 4 + header.length);
  return payload;
}

/** Liest einen Inhalt von `attachmentPayload`; für Demo und Tests. */
export function readAttachmentPayload(payload: Uint8Array): {
  accountId: string;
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
  syncMail(accountId: string): Promise<SyncSummary> {
    return invoke("sync_mail", { accountId });
  }

  /** Mails eines Ordners abgleichen; liefert die Zahl der Änderungen. */
  syncFolder(accountId: string, folderId: string): Promise<number> {
    return invoke("sync_folder", { accountId, folderId });
  }

  mailFolders(accountId: string): Promise<FolderSummary[]> {
    return invoke("mail_folders", { accountId });
  }

  /** Eigene Labels eines Kontos, nach Name. */
  mailLabels(accountId: string): Promise<LabelSummary[]> {
    return invoke("mail_labels", { accountId });
  }

  /** Legt ein Label an und gibt seine ID zurück. */
  createLabel(accountId: string, label: NewLabel): Promise<string> {
    return invoke("create_mail_label", { accountId, label });
  }

  /** Mit dem Namen eines Labels ändern sich auch die der Labels darunter. */
  changeLabel(accountId: string, labelId: string, edit: LabelEdit): Promise<void> {
    return invoke("change_mail_label", { accountId, labelId, edit });
  }

  /** Zählt beim Anbieter, was `deleteLabel` träfe. */
  labelLoss(accountId: string, labelId: string): Promise<LabelLoss> {
    return invoke("mail_label_loss", { accountId, labelId });
  }

  /** Löscht ein Label samt denen darunter endgültig; gibt es mehr als `knownBelow`, geschieht nichts. */
  deleteLabel(accountId: string, labelId: string, knownBelow: readonly string[]): Promise<void> {
    return invoke("delete_mail_label", { accountId, labelId, knownBelow });
  }

  /** Legt einen Ordner an, ohne `parentId` auf oberster Ebene, und gibt seine ID zurück. */
  createFolder(accountId: string, parentId: string | null, name: string): Promise<string> {
    return invoke("create_mail_folder", { accountId, parentId, name });
  }

  renameFolder(accountId: string, folderId: string, name: string): Promise<void> {
    return invoke("rename_mail_folder", { accountId, folderId, name });
  }

  /** Verschiebt einen Ordner samt Inhalt nach „Gelöschte Elemente“. */
  trashFolder(accountId: string, folderId: string): Promise<FolderOrigin> {
    return invoke("trash_mail_folder", { accountId, folderId });
  }

  /** Holt einen Ordner aus „Gelöschte Elemente“ zurück. */
  restoreFolder(
    accountId: string,
    folderId: string,
    { parentId, name }: FolderOrigin,
  ): Promise<void> {
    return invoke("restore_mail_folder", { accountId, folderId, parentId, name });
  }

  /** Löscht einen Ordner aus „Gelöschte Elemente“ samt Inhalt endgültig. */
  deleteFolder(accountId: string, folderId: string): Promise<void> {
    return invoke("delete_mail_folder", { accountId, folderId });
  }

  folderMessages(accountId: string, folderId: string, limit: number): Promise<MessageSummary[]> {
    return invoke("folder_messages", { accountId, folderId, limit });
  }

  /** Konversationen mit Mails im Ordner, nach ihrer neuesten Mail dort sortiert. */
  folderConversations(
    accountId: string,
    folderId: string,
    limit: number,
  ): Promise<ConversationSummary[]> {
    return invoke("folder_conversations", { accountId, folderId, limit });
  }

  /**
   * Neueste Mails mit einem eigenen Label, gleich in welchem Ordner, ohne Gelöschte und Junk.
   * Was noch fehlt, holt `syncFolder` mit der ID des Labels.
   */
  labelMessages(accountId: string, labelId: string, limit: number): Promise<MessageSummary[]> {
    return invoke("label_messages", { accountId, labelId, limit });
  }

  /** Konversationen, in denen eine Mail das Label trägt, nach der neuesten davon sortiert. */
  labelConversations(
    accountId: string,
    labelId: string,
    limit: number,
  ): Promise<ConversationSummary[]> {
    return invoke("label_conversations", { accountId, labelId, limit });
  }

  /** Neueste Mails aus den Posteingängen aller Konten unter „Alle Konten“. */
  jointMessages(limit: number): Promise<MessageSummary[]> {
    return invoke("joint_messages", { limit });
  }

  /** Dasselbe nach Konversationen; jede gehört zu genau einem Konto. */
  jointConversations(limit: number): Promise<ConversationSummary[]> {
    return invoke("joint_conversations", { limit });
  }

  /** Alle Mails der Konversation einer Mail, älteste zuerst, aus Sicht des Ordners. */
  conversationMessages(
    accountId: string,
    folderId: string,
    messageId: string,
  ): Promise<MessageSummary[]> {
    return invoke("conversation_messages", { accountId, folderId, messageId });
  }

  /** Empfänger und Text; der Text wird bei Bedarf beim Anbieter geholt. */
  messageDetail(accountId: string, messageId: string): Promise<MessageDetail> {
    return invoke("message_detail", { accountId, messageId });
  }

  /** Legt eine Mail in die Outbox; gesendet wird im Hintergrund. */
  queueMail(accountId: string, mail: OutgoingMail): Promise<OutboxItem> {
    return invoke("queue_mail", { accountId, mail });
  }

  /** Mails, die noch nicht beim Anbieter angekommen sind, älteste zuerst. */
  outboxItems(accountId: string): Promise<OutboxItem[]> {
    return invoke("outbox_items", { accountId });
  }

  retryOutboxItem(accountId: string, id: string): Promise<void> {
    return invoke("retry_outbox_item", { accountId, id });
  }

  /** Eine Mail mit offenem Ausgang gilt als gesendet und kommt nur noch in „Gesendet“. */
  confirmOutboxItem(accountId: string, id: string): Promise<void> {
    return invoke("confirm_outbox_item", { accountId, id });
  }

  /** Holt eine Mail zurück, die noch auf ihren Zeitpunkt wartet; sie ist dann wieder ein Entwurf. */
  recallOutboxItem(accountId: string, id: string): Promise<DraftDetail> {
    return invoke("recall_outbox_item", { accountId, id });
  }

  /** Verschickt einen Entwurf von einem anderen Konto; er zieht samt Anhängen dorthin um. */
  changeDraftSender(accountId: string, id: string, senderId: string): Promise<void> {
    return invoke("change_draft_sender", { accountId, id, senderId });
  }

  /** Nimmt eine Mail aus der Outbox und löscht ihren Entwurf beim Anbieter. */
  discardOutboxItem(accountId: string, id: string): Promise<void> {
    return invoke("discard_outbox_item", { accountId, id });
  }

  /** Öffnet einen Link aus einer Mail im Systembrowser (nur http, https, mailto). */
  openLink(url: string): Promise<void> {
    return invoke("open_link", { url });
  }

  /** Speichert einen Entwurf lokal und gibt seine ID zurück; `uploadNow` lädt ihn sofort hoch. */
  saveDraft(accountId: string, draft: DraftInput, uploadNow: boolean): Promise<string> {
    return invoke("save_draft", { accountId, draft, uploadNow });
  }

  /** Lokale Entwürfe, zuletzt bearbeitete zuerst. */
  drafts(accountId: string): Promise<DraftItem[]> {
    return invoke("drafts", { accountId });
  }

  openDraft(accountId: string, id: string): Promise<DraftDetail> {
    return invoke("open_draft", { accountId, id });
  }

  /** Öffnet einen Entwurf aus dem Entwurfsordner, auch einen in Outlook angefangenen. */
  adoptDraft(accountId: string, messageId: string): Promise<DraftDetail> {
    return invoke("adopt_draft", { accountId, messageId });
  }

  /** Hängt eine Datei an einen Entwurf; hochgeladen wird im Hintergrund. */
  async addAttachment(
    accountId: string,
    outboxId: string,
    file: File,
    inline = false,
  ): Promise<AttachmentItem> {
    const content = new Uint8Array(await file.arrayBuffer());
    return invoke(
      "add_attachment",
      attachmentPayload(accountId, outboxId, file.name, file.type, content, inline),
    );
  }

  removeAttachment(accountId: string, outboxId: string, attachmentId: string): Promise<void> {
    return invoke("remove_attachment", { accountId, outboxId, attachmentId });
  }

  /** Anhänge einer empfangenen Mail ohne die Bilder, die ihr Text zeigt; fragt den Anbieter. */
  messageAttachments(accountId: string, messageId: string): Promise<RemoteAttachment[]> {
    return invoke("message_attachments", { accountId, messageId });
  }

  /** Bilder, auf die der Mailtext mit `cid:` verweist; fragt den Anbieter. */
  messageInlineImages(accountId: string, messageId: string): Promise<InlineImage[]> {
    return invoke("message_inline_images", { accountId, messageId });
  }

  /** Bilder, die der Text eines Entwurfs zeigt. */
  draftInlineImages(accountId: string, id: string): Promise<InlineImage[]> {
    return invoke("draft_inline_images", { accountId, id });
  }

  /** Speichert einen Anhang im Download-Ordner. */
  saveAttachment(
    accountId: string,
    messageId: string,
    attachment: RemoteAttachment,
  ): Promise<SavedFile> {
    return invoke("save_attachment", {
      accountId,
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
  searchMessages(
    accountId: string,
    query: string,
    includeServer: boolean,
  ): Promise<MessageSummary[]> {
    return invoke("search_messages", { accountId, query, includeServer });
  }

  /**
   * Wendet eine Aktion an; mit `wholeConversations` steht jede ID für ihre
   * Konversation im Ordner `folderId` oder in der Ansicht des Labels `labelId`. Gibt die Zahl der
   * geänderten Mails zurück.
   */
  applyMailAction(
    accountId: string,
    folderId: string,
    messageIds: string[],
    wholeConversations: boolean,
    action: MailAction,
    labelId: string | null = null,
  ): Promise<number> {
    return invoke("apply_mail_action", {
      accountId,
      folderId,
      ...(labelId !== null && { labelId }),
      messageIds,
      wholeConversations,
      action,
    });
  }
}

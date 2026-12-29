import { readAttachmentPayload } from "../features/mail/mail-api";

/** Kommandos, die für das ganze Programm gelten; alle anderen nennen in `accountId` ihr Konto. */
const WITHOUT_ACCOUNT: ReadonlySet<string> = new Set([
  "auth_status",
  "sign_in",
  "cancel_sign_in",
  "find_mail_server",
  "add_mail_account",
  "joint_messages",
  "joint_conversations",
  "open_link",
  "open_saved_file",
  "print_mail",
  "save_mail_pdf",
  "language",
  "settings",
  "update_settings",
  "quit",
]);

export function needsAccount(cmd: string): boolean {
  // Kommandos von Tauri selbst, etwa für das Fenster, kennen keine Konten.
  return !cmd.startsWith("plugin:") && !WITHOUT_ACCOUNT.has(cmd);
}

/** Konto, das der Aufruf nennt; Anhänge kommen als Bytes und tragen es in ihrem Kopf. */
export function namedAccount(args: Record<string, unknown> | Uint8Array): string | undefined {
  return args instanceof Uint8Array
    ? readAttachmentPayload(args).accountId
    : (args["accountId"] as string | undefined);
}

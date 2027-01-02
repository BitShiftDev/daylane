import { texts } from "../../texts/texts";
import type { AttachmentItem } from "./mail-api";

/** So groß darf eine fertige Mail bei Gmail höchstens sein; Spiegel von `google::upload::MAX_MAIL`. */
export const MAX_GMAIL_SIZE = 36_700_160;

const MB = 1024 * 1024;

type File = Pick<AttachmentItem, "size" | "contentType">;

/**
 * Was Anhänge in der fertigen Mail mindestens belegen, in Bytes: Dateien stehen dort als Text,
 * 57 Bytes je Zeile mit 78 Zeichen (`compose::base64_lines`). Eine angehängte Mail darf auch
 * bleiben, wie sie ist.
 */
function sizeInMail({ size, contentType }: File): number {
  return contentType === "message/rfc822"
    ? size
    : 4 * Math.ceil(size / 3) + 2 * Math.ceil(size / 57);
}

/**
 * Warum eine Mail allein mit diesen Anhängen für Gmail zu groß ist, sonst `null`. Genau misst erst
 * der Kern, aber was hier zu groß ist, lehnt auch er ab. Die Mail rundet auf und die Grenze ab,
 * damit nie zweimal dieselbe Zahl dasteht.
 */
export function tooLargeForGmail(files: readonly File[]): string | null {
  const size = files.reduce((sum, file) => sum + sizeInMail(file), 0);
  return size > MAX_GMAIL_SIZE
    ? texts.compose.tooLargeForGmail(Math.ceil(size / MB), Math.floor(MAX_GMAIL_SIZE / MB))
    : null;
}

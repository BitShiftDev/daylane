import { formatNumber } from "../../texts/format";
import { texts } from "../../texts/texts";

/** Dateigröße für Menschen: „820 Byte“, „12 KB“, „3,4 MB“. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) {
    return texts.common.bytes(bytes);
  }
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = value < 10 ? 1 : 0;
  return `${formatNumber(value, { maximumFractionDigits: digits })} ${units[unit]}`;
}

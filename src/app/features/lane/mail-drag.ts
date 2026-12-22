/** Kennung einer gezogenen Mail; nur Daylane selbst setzt sie. */
const MAIL_TYPE = "application/x-daylane-mail";

/** Beginnt, eine Mail zu ziehen; `image` hängt dabei am Zeiger. */
export function startMailDrag(event: DragEvent, messageId: string, image?: Element | null): void {
  const data = event.dataTransfer;
  if (!data) {
    return;
  }
  data.effectAllowed = "move";
  data.setData(MAIL_TYPE, messageId);
  if (image) {
    data.setDragImage(image, 0, 0);
  }
}

/** Wird gerade eine Mail gezogen? Welche, gibt der Browser erst beim Ablegen heraus. */
export function isMailDrag(event: DragEvent): boolean {
  return event.dataTransfer?.types.includes(MAIL_TYPE) ?? false;
}

export function draggedMail(event: DragEvent): string | null {
  return event.dataTransfer?.getData(MAIL_TYPE) || null;
}

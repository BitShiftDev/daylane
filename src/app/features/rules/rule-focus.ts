/**
 * Fokus auf die Überschrift um `host`, in den Einstellungen wie im Fenster „Neue
 * Regel“. Für Meldungen, deren Knopf samt Fokus mit ihnen verschwindet.
 */
export function focusHeading(host: HTMLElement): void {
  host
    .closest("dialog, section")
    ?.querySelector<HTMLElement>(":is(h2, h3)[tabindex='-1']")
    ?.focus();
}

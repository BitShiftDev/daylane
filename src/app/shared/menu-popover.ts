/** Abstand eines Menüs zum Fensterrand, in Pixeln. */
const MARGIN = 8;

/** Öffnet das Menü als Popover unter `button`, unten im Fenster darüber. jsdom kennt keine Popover. */
export function showMenu(menu: HTMLElement, button: HTMLElement): void {
  if (typeof menu.showPopover === "function" && !isShown(menu)) {
    menu.showPopover();
  }
  const anchor = button.getBoundingClientRect();
  const { width, height } = menu.getBoundingClientRect();
  const below = anchor.bottom + height + MARGIN <= window.innerHeight;
  menu.style.top = `${below ? anchor.bottom : Math.max(MARGIN, anchor.top - height)}px`;
  menu.style.left = `${Math.min(anchor.left, window.innerWidth - width - MARGIN)}px`;
}

export function hideMenu(menu: HTMLElement): void {
  if (isShown(menu)) {
    menu.hidePopover();
  }
}

function isShown(menu: HTMLElement): boolean {
  return typeof menu.showPopover === "function" && menu.matches(":popover-open");
}

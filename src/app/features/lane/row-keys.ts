import type { ShortcutHandlers } from "../../shared/shortcuts/shortcut-service";
import { RowSelection } from "./row-selection";

/**
 * Tastatur einer Mailliste der neuen Oberfläche: Pfeile bewegen den Fokus,
 * ohne etwas zu öffnen, Leertaste und Umschalt+Pfeil wählen aus. Wirkt nur,
 * wenn der Fokus in einer Zeile (`data-key`) von `host` steht.
 */
export class RowKeys {
  constructor(
    private readonly host: HTMLElement,
    private readonly selection: RowSelection,
  ) {}

  handlers(): ShortcutHandlers {
    return {
      mailListNext: () => this.step(1, false),
      mailListPrevious: () => this.step(-1, false),
      mailExtendNext: () => this.step(1, true),
      mailExtendPrevious: () => this.step(-1, true),
      mailListFirst: () => this.jump(0),
      mailListLast: () => this.jump(-1),
      mailListToggle: () => this.inRow((key) => this.selection.toggle(key)),
      mailSelectAll: () => this.inRow(() => this.selection.selectAll()),
    };
  }

  /** `key` der Zeile, in der der Fokus steht. */
  focusedKey(): string | null {
    const row = this.host.ownerDocument.activeElement?.closest("li")?.querySelector("[data-key]");
    return row instanceof HTMLElement && this.host.contains(row) ? row.dataset["key"]! : null;
  }

  focus(key: string | null): boolean {
    const row = [...this.host.querySelectorAll<HTMLElement>("[data-key]")].find(
      (el) => el.dataset["key"] === key,
    );
    row?.focus();
    return row !== undefined;
  }

  private inRow(run: (key: string) => void): boolean {
    const key = this.focusedKey();
    if (key === null) {
      return false;
    }
    run(key);
    return true;
  }

  private step(offset: 1 | -1, extend: boolean): boolean {
    return this.inRow((key) => {
      const next = this.selection.adjacent(key, offset);
      if (next) {
        if (extend) {
          this.selection.extendTo(next.key);
        }
        this.focus(next.key);
      }
    });
  }

  private jump(index: 0 | -1): boolean {
    return this.inRow(() => this.focus(this.selection.order().at(index)?.key ?? null));
  }
}

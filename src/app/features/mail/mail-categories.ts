import { Component, computed, input } from "@angular/core";

import { texts } from "../../texts/texts";
import { avatarHue } from "../contacts/contact-format";

/**
 * Kategorien einer Mail als kleine Schilder. Die Farbe folgt dem Namen; die
 * aus Outlook kennt Daylane nicht, dafür bräuchte es eine weitere Berechtigung.
 */
@Component({
  selector: "app-mail-categories",
  template: `
    @if (shown().length > 0) {
      <span class="visually-hidden">{{ label }} </span>
      @for (category of shown(); track category.name) {
        <span class="category dl-hue" [style.--hue]="category.hue" [title]="category.name">{{
          category.name
        }}</span>
      }
      @if (hidden(); as names) {
        <span class="more" [title]="names.join(', ')">+{{ names.length }}</span>
      }
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    .category {
      display: inline-block;
      overflow: hidden;
      max-width: 9rem;
      margin-inline-end: 0.3rem;
      padding: 0 0.45em;
      border-radius: 6px;
      background: var(--category-bg);
      color: var(--category-fg);
      font-size: 0.85rem;
      font-weight: 500;
      line-height: 1.35;
      text-overflow: ellipsis;
      vertical-align: bottom;
      white-space: nowrap;
    }
    .more {
      margin-inline-end: 0.3rem;
      color: var(--muted);
      font-size: 0.85rem;
    }
  `,
})
export class MailCategories {
  protected readonly label = texts.mail.list.categories;

  readonly categories = input.required<readonly string[]>();
  /** In Listen zeigen wir nur die ersten; der Rest steht im Hinweistext. */
  readonly limit = input(Infinity);

  protected readonly shown = computed(() =>
    this.categories()
      .slice(0, this.limit())
      .map((name) => ({ name, hue: avatarHue(name.toLowerCase()) })),
  );

  protected readonly hidden = computed(() => {
    const rest = this.categories().slice(this.limit());
    return rest.length > 0 ? rest : null;
  });
}

import { Component } from "@angular/core";

import { Icon } from "./icon";
import { ICON_NAMES } from "./icons";

/** Übersicht aller Icons in allen Größen; nur im Entwicklungsmodus erreichbar. */
@Component({
  selector: "app-icon-gallery",
  imports: [Icon],
  template: `
    <h1>Icons</h1>
    <p class="muted">{{ names.length }} Icons, Raster 24 × 24, Innenabstand 2, Strich 2</p>
    <table>
      <thead>
        <tr>
          <th scope="col">Name</th>
          @for (size of sizes; track size) {
            <th scope="col">{{ size }} px</th>
          }
        </tr>
      </thead>
      <tbody>
        @for (name of names; track name) {
          <tr>
            <th scope="row"><code>{{ name }}</code></th>
            @for (size of sizes; track size) {
              <td><dl-icon [name]="name" [size]="size" /></td>
            }
          </tr>
        }
      </tbody>
    </table>
  `,
  styles: `
    :host {
      display: block;
      padding: 1.5rem;
    }
    table {
      border-collapse: collapse;
    }
    th,
    td {
      padding: 0.5rem 1rem;
      border-bottom: 1px solid var(--line);
      text-align: left;
    }
    td dl-icon {
      background: var(--surface);
    }
    .muted {
      color: var(--muted);
    }
  `,
})
export class IconGallery {
  protected readonly names = ICON_NAMES;
  protected readonly sizes = [16, 20, 24, 48];
}

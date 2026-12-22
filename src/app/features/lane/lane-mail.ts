import { Component, inject } from "@angular/core";

import { Arrived } from "./arrived";
import { FolderStore } from "./folder-store";
import { LaneFolder } from "./lane-folder";

/**
 * Mail in der neuen Oberfläche: „Angekommen“, oder ein Ordner bzw. die Suche,
 * auch wenn eine Meldung in einen anderen Ordner führt.
 */
@Component({
  selector: "app-lane-mail",
  imports: [Arrived, LaneFolder],
  template: `
    @if (folders.shown()) {
      <app-lane-folder />
    } @else {
      <app-arrived />
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-rows: minmax(0, 1fr);
      height: 100%;
    }
  `,
})
export class LaneMail {
  protected readonly folders = inject(FolderStore);
}

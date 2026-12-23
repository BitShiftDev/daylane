import { Component, inject, viewChild } from "@angular/core";

import { registerShortcuts } from "../../shared/shortcuts/shortcut-service";
import { Finder } from "../finder/finder";
import type { FinderTargets } from "../finder/finder-targets";
import { SettingsStore } from "../settings/settings-store";
import { WorkspaceStore } from "../workspace/workspace-store";
import { FolderStore } from "./folder-store";
import { LaneNavigator } from "./lane-navigator";
import { PersonStore } from "./person-store";

/** Suchfeld in der Kopfzeile der Zeitspur; ersetzt dort auch die Suche in Mails und Kontakten. */
@Component({
  selector: "app-lane-finder",
  imports: [Finder],
  template: `<app-finder [targets]="targets" />`,
  styles: `
    :host {
      display: block;
      min-width: 0;
    }
  `,
})
export class LaneFinder {
  private readonly navigator = inject(LaneNavigator);
  private readonly folders = inject(FolderStore);
  private readonly people = inject(PersonStore);
  private readonly workspace = inject(WorkspaceStore);
  private readonly settings = inject(SettingsStore);

  private readonly finder = viewChild.required(Finder);

  protected readonly targets: FinderTargets = {
    home: {
      title: "Zu „Angekommen“",
      also: "Mail Posteingang",
      run: () => {
        this.folders.hide();
        this.workspace.select("mail");
      },
    },
    everyone: {
      title: "Alle Personen",
      also: "Kontakte Verzeichnis",
      run: () => {
        this.people.close();
        this.workspace.select("contacts");
      },
    },
    otherLayout: {
      title: "Zur klassischen Oberfläche wechseln",
      also: "alte Layout Ansicht umschalten",
      run: () => this.settings.update("general", { layout: "classic" }),
    },
    openFolder: (id, accountId) => this.navigator.openFolder(id, accountId),
    openHits: (text) => this.navigator.openHits(text),
    openMail: (message, query) => this.navigator.openMail(message, query),
    openPerson: ({ address, name }) => this.navigator.openPerson(address, name),
    personDetail: ({ address, name }) => (name ? address : undefined),
  };

  constructor() {
    registerShortcuts({
      find: () => this.finder().focus(),
      mailSearch: () => this.finder().focus(),
      contactsSearch: () => this.finder().focus(),
    });
  }
}

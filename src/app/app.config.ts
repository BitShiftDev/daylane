import {
  ApplicationConfig,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { provideRouter } from "@angular/router";

import { routes } from "./app.routes";
import { AppColors } from "./features/settings/app-colors";
import { SettingsStore } from "./features/settings/settings-store";
import { SelectMenus } from "./shared/select-menu";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes),
    // Bereiche und Listen starten gleich mit den gespeicherten Einstellungen.
    provideAppInitializer(() => {
      // Setzt die eigenen Farben, sobald sie gelesen sind.
      inject(AppColors);
      // Hört ab jetzt auf alle Auswahlfelder.
      inject(SelectMenus);
      return inject(SettingsStore).load();
    }),
  ],
};

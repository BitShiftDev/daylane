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

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes),
    // Bereiche und Listen starten gleich mit den gespeicherten Einstellungen.
    provideAppInitializer(() => {
      // Setzt die eigenen Farben, sobald sie gelesen sind.
      inject(AppColors);
      return inject(SettingsStore).load();
    }),
  ],
};

import {
  ApplicationConfig,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from "@angular/core";
import { provideRouter } from "@angular/router";

import { routes } from "./app.routes";
import { SettingsStore } from "./features/settings/settings-store";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes),
    // Bereiche und Listen starten gleich mit den gespeicherten Einstellungen.
    provideAppInitializer(() => inject(SettingsStore).load()),
  ],
};

import { isDevMode } from "@angular/core";
import { Routes } from "@angular/router";

/** Nur im Entwicklungsmodus: Übersicht aller Icons. */
const devRoutes: Routes = [
  {
    path: "dev/icons",
    loadComponent: () =>
      import("./shared/icons/icon-gallery").then((m) => m.IconGallery),
  },
];

export const routes: Routes = [
  {
    path: "",
    loadComponent: () =>
      import("./features/account/account-home").then((m) => m.AccountHome),
  },
  ...(isDevMode() ? devRoutes : []),
];

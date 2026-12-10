import { Routes } from "@angular/router";

export const routes: Routes = [
  {
    path: "",
    loadComponent: () =>
      import("./features/account/account-home").then((m) => m.AccountHome),
  },
];

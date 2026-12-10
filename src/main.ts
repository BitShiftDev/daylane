import { bootstrapApplication } from "@angular/platform-browser";
import { AppComponent } from "./app/app.component";
import { appConfig } from "./app/app.config";
import { installDemoMode } from "./app/demo/demo-mode";

// Nur im Demo-Build aktiv (`npm run start:demo`), sonst ohne Wirkung.
installDemoMode();

bootstrapApplication(AppComponent, appConfig).catch((err) =>
  console.error(err),
);

import { bootstrapApplication } from "@angular/platform-browser";

import { demoLanguage, installDemoMode } from "./app/demo/demo-mode";
import { coreLanguage, loadLanguage } from "./app/texts/load-language";

/**
 * Zuerst die Sprache, dann alles andere: Viele Module legen ihre Texte schon
 * beim Laden fest. Hier darf deshalb nichts aus `features` oder `shared` fest
 * importiert sein, auch nicht über Umwege.
 */
async function start(): Promise<void> {
  await loadLanguage(demoLanguage() ?? (await coreLanguage()));
  // Nur im Demo-Build aktiv (`npm run start:demo`), sonst ohne Wirkung.
  await installDemoMode();
  const [{ AppComponent }, { appConfig }] = await Promise.all([
    import("./app/app.component"),
    import("./app/app.config"),
  ]);
  await bootstrapApplication(AppComponent, appConfig);
}

start().catch((err) => console.error(err));

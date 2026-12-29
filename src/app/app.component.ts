import { Component } from "@angular/core";
import { RouterOutlet } from "@angular/router";
import { isTauri } from "@tauri-apps/api/core";

import { TitleBar } from "./features/window/title-bar";

@Component({
  selector: "app-root",
  imports: [RouterOutlet, TitleBar],
  templateUrl: "./app.component.html",
  styleUrl: "./app.component.css",
})
export class AppComponent {
  /** Die Demo läuft im Browser, der hat seine eigene Leiste. */
  protected readonly inWindow = isTauri();
}

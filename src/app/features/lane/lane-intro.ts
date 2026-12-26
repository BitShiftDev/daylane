import { Component, inject } from "@angular/core";

import { Mascot, MascotSwitch } from "../../shared/mascot";
import { chordLabel } from "../../shared/shortcuts/key-chord";
import { SHORTCUTS } from "../../shared/shortcuts/shortcut-catalog";
import { texts } from "../../texts/texts";
import { CalendarAccount } from "../account/own-account";
import { SettingsStore } from "../settings/settings-store";

/**
 * Kurzer Einstieg über „Angekommen“, bis man ihn wegklickt. Wer von der
 * klassischen Oberfläche kommt, sucht zuerst die Ordnerliste und den Weg
 * zurück; beides steht deshalb hier.
 */
@Component({
  selector: "app-lane-intro",
  imports: [Mascot],
  template: `
    <section aria-labelledby="lane-intro-title">
      <header>
        @if (mascot.shown()) {
          <img dlMascot="winkt" />
        }
        <h3 id="lane-intro-title">{{ t.title }}</h3>
      </header>
      <ul>
        <li>
          <strong>{{ t.day }}</strong>
          {{ calendar.available() ? t.dayText : t.dayTextMailOnly }}
        </li>
        <li>
          <strong>{{ t.open }}</strong>
          <kbd>{{ doneKey }}</kbd>{{ t.openText }}
        </li>
        <li>
          <strong>{{ t.rest }}</strong>
          @for (key of findKeys; track key) {
            <kbd>{{ key }}</kbd>&ngsp;
          }
          {{ t.restText }}
        </li>
      </ul>
      <div class="buttons">
        <button type="button" class="primary" (click)="dismiss()">{{ t.understood }}</button>
        <button type="button" class="quiet" (click)="useClassic()">
          {{ useClassicLabel }}
        </button>
      </div>
    </section>
  `,
  styles: `
    section {
      margin-block: 0.4rem 1.2rem;
      padding: 1.1rem 1.25rem;
      border-radius: 16px;
      background: var(--surface);
    }
    header {
      display: flex;
      align-items: center;
      gap: 0.7rem;
      margin-bottom: 0.7rem;
    }
    h3 {
      margin: 0;
      font-size: 1.13rem;
      font-weight: 700;
    }
    ul {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 1rem 2rem;
      margin: 0;
      padding: 0;
      list-style: none;
      line-height: 1.5;
    }
    strong {
      display: block;
    }
    kbd {
      padding: 0.05rem 0.4rem;
      border: 1px solid var(--line);
      border-radius: 5px;
      background: var(--bg);
      font: inherit;
      font-size: 0.9em;
    }
    .buttons {
      display: flex;
      flex-wrap: wrap;
      gap: 0.6rem;
      margin-top: 1rem;
    }
    button {
      min-height: 2.75rem;
      font-weight: 600;
    }
  `,
})
export class LaneIntro {
  protected readonly t = texts.lane.intro;
  protected readonly useClassicLabel = texts.finder.lane.otherLayout.title;
  protected readonly doneKey = chordLabel(SHORTCUTS.mailArchive.keys[0]).join("+");
  protected readonly findKeys = chordLabel(SHORTCUTS.find.keys[0]);

  protected readonly mascot = inject(MascotSwitch);
  protected readonly calendar = inject(CalendarAccount);
  private readonly settings = inject(SettingsStore);

  protected dismiss(): void {
    this.settings.update("general", { introSeen: true });
  }

  protected useClassic(): void {
    this.settings.update("general", { introSeen: true, layout: "classic" });
  }
}

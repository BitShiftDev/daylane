import { Component, inject } from "@angular/core";

import { SettingsStore } from "../settings/settings-store";

/**
 * Kurzer Einstieg über „Angekommen“, bis man ihn wegklickt. Wer von der
 * klassischen Oberfläche kommt, sucht zuerst die Ordnerliste und den Weg
 * zurück; beides steht deshalb hier.
 */
@Component({
  selector: "app-lane-intro",
  template: `
    <section aria-labelledby="lane-intro-title">
      <h3 id="lane-intro-title">So funktioniert Daylane</h3>
      <ul>
        <li>
          <strong>Oben läuft dein Tag.</strong>
          Termine und eingeplante Mails liegen auf derselben Spur.
        </li>
        <li>
          <strong>Darunter wartet, was noch offen ist.</strong>
          <kbd>E</kbd> erledigt eine Mail. Beim Lesen stehen freie Lücken bereit, in die du sie
          legen kannst.
        </li>
        <li>
          <strong>Alles andere findet die Suche.</strong>
          <kbd>Strg</kbd> <kbd>K</kbd> öffnet Ordner, Personen, Mails und Befehle.
        </li>
      </ul>
      <div class="buttons">
        <button type="button" class="primary" (click)="dismiss()">Verstanden</button>
        <button type="button" class="quiet" (click)="useClassic()">
          Zur klassischen Oberfläche wechseln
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
    h3 {
      margin: 0 0 0.7rem;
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
  private readonly settings = inject(SettingsStore);

  protected dismiss(): void {
    this.settings.update("general", { introSeen: true });
  }

  protected useClassic(): void {
    this.settings.update("general", { introSeen: true, layout: "classic" });
  }
}

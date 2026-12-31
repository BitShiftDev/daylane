import { Component } from "@angular/core";

import { texts } from "../../texts/texts";

/**
 * Knopf „Mit Google anmelden“. Aussehen, Schrift und Beschriftung folgen der Vorgabe
 * von Google (https://developers.google.com/identity/branding-guidelines); frei sind
 * nur die Größe im Ganzen und die Rundung.
 */
@Component({
  selector: "button[dlGoogleButton]",
  template: `
    <svg viewBox="0 0 48 48" aria-hidden="true">
      <path
        fill="#ea4335"
        d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"
      />
      <path
        fill="#4285f4"
        d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"
      />
      <path
        fill="#fbbc05"
        d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"
      />
      <path
        fill="#34a853"
        d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"
      />
    </svg>
    {{ label }}
  `,
  styles: `
    /* Alles hängt an der Schriftgröße, damit die Verhältnisse der Vorgabe bleiben (14 px Schrift, 40 px hoch). */
    :host {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: calc(10em / 14);
      min-height: calc(40em / 14);
      padding: 0 calc(12em / 14);
      border-color: var(--google-line);
      background: var(--google-bg);
      color: var(--google-fg);
      font-family: "Google Sans", "Schibsted Grotesk Variable", sans-serif;
      font-size: 1rem;
      font-weight: 500;
      line-height: calc(20 / 14);
    }
    :host(:hover:not(:disabled)) {
      background: color-mix(in srgb, var(--google-fg) 8%, var(--google-bg));
    }
    /* Neben dem Knopf von Microsoft: Laut Vorgabe darf dieser nicht hinter ihm zurückstehen. */
    :host(.raised) {
      box-shadow: 0 6px 18px -8px color-mix(in srgb, var(--shadow) 35%, transparent);
    }
    svg {
      flex: none;
      width: calc(20em / 14);
      height: calc(20em / 14);
    }
  `,
})
export class GoogleButton {
  protected readonly label = texts.signIn.button.google;
}

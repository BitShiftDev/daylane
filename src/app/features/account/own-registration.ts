import { Component, computed, inject, signal } from "@angular/core";
import { FormField, FormRoot, disabled, form, pattern, required } from "@angular/forms/signals";

import { Icon } from "../../shared/icons/icon";
import { SessionStore } from "./session-store";

const CLIENT_ID = /^\s*[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\s*$/i;
/** Mandanten-ID, Domain oder eines der Wörter von Microsoft; genauer prüft der Rust-Kern. */
const TENANT = /^\s*[a-z0-9][a-z0-9.-]*\s*$/i;

/**
 * Anmelden mit der App-Registrierung der eigenen Organisation statt der von
 * Daylane. Steht hinter einer Zeile zum Aufklappen, weil es kaum jemand braucht.
 */
@Component({
  selector: "app-own-registration",
  imports: [FormField, FormRoot, Icon],
  template: `
    @if (allowed()) {
      <details>
        <summary>
          <dl-icon name="chevron-right" [size]="16" />
          Mit eigener App-Registrierung anmelden
        </summary>
        <form [formRoot]="f">
          <p class="hint">
            Nur nötig, wenn deine IT Daylane selbst registriert hat. Beide Angaben bekommst du von ihr.
          </p>
          <label for="own-client-id">Client-ID</label>
          <input
            id="own-client-id"
            type="text"
            autocomplete="off"
            spellcheck="false"
            aria-describedby="own-client-id-error"
            [formField]="f.clientId"
          />
          <p id="own-client-id-error" class="problem" [hidden]="!shows(f.clientId())">
            {{ f.clientId().errors()[0]?.message }}
          </p>
          @if (fixedTenant(); as tenant) {
            <p class="hint">
              Diese Installation lässt nur Konten aus <code>{{ tenant }}</code> zu.
            </p>
          } @else {
            <label for="own-tenant">Tenant</label>
            <input
              id="own-tenant"
              type="text"
              autocomplete="off"
              spellcheck="false"
              placeholder="firma.example"
              aria-describedby="own-tenant-hint own-tenant-error"
              [formField]="f.tenant"
            />
            <p id="own-tenant-hint" class="hint">Tenant-ID oder Domain deiner Organisation.</p>
            <p id="own-tenant-error" class="problem" [hidden]="!shows(f.tenant())">
              {{ f.tenant().errors()[0]?.message }}
            </p>
          }
          <button type="submit" [disabled]="session.busy() !== 'idle'">Anmelden</button>
        </form>
      </details>
    }
  `,
  styles: `
    summary {
      display: flex;
      align-items: center;
      gap: 0.4rem;
      padding: var(--own-registration-padding, 0.75rem 1rem);
      color: var(--muted);
      cursor: pointer;
      list-style: none;
    }
    summary::-webkit-details-marker {
      display: none;
    }
    summary:hover {
      color: var(--text);
    }
    details[open] summary dl-icon {
      rotate: 90deg;
    }
    form {
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 0.35rem;
      padding: var(--own-registration-padding, 0.25rem 1rem 1rem);
    }
    input {
      width: min(100%, 24rem);
      padding: 0.45rem 0.6rem;
      border: 1px solid var(--line);
      border-radius: 8px;
      background: var(--bg);
      color: inherit;
      font: inherit;
    }
    :is(input, summary):focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }
    label:not(:first-of-type) {
      margin-top: 0.5rem;
    }
    button {
      margin-top: 0.6rem;
    }
    p {
      margin: 0;
    }
    .hint {
      color: var(--muted);
      font-size: 0.92em;
      line-height: 1.45;
    }
    .problem {
      color: var(--error-fg);
    }
  `,
})
export class OwnRegistrationForm {
  protected readonly session = inject(SessionStore);

  private readonly status = computed(() =>
    this.session.status.hasValue() ? this.session.status.value() : null,
  );
  protected readonly allowed = computed(() => this.status()?.ownRegistrationAllowed ?? false);
  /** Legt `config.json` fest, welche Organisation gilt, ist hier nichts zu wählen. */
  protected readonly fixedTenant = computed(() => this.status()?.fixedTenant ?? null);

  private readonly model = signal({ clientId: "", tenant: "" });
  protected readonly f = form(
    this.model,
    (p) => {
      required(p.clientId, { message: "Bitte die Client-ID eintragen." });
      pattern(p.clientId, CLIENT_ID, {
        message: "Eine Client-ID sieht aus wie 00000000-0000-0000-0000-000000000000.",
      });
      disabled(p.tenant, { when: () => this.fixedTenant() !== null });
      required(p.tenant, { message: "Bitte Tenant-ID oder Domain eintragen." });
      pattern(p.tenant, TENANT, { message: "Das ist keine Tenant-ID und keine Domain." });
    },
    { submission: { action: async () => this.signIn() } },
  );

  protected shows(field: { touched(): boolean; invalid(): boolean }): boolean {
    return field.touched() && field.invalid();
  }

  private async signIn(): Promise<undefined> {
    const { clientId, tenant } = this.model();
    await this.session.signIn({
      registration: {
        clientId: clientId.trim(),
        tenant: this.fixedTenant() ? null : tenant.trim(),
      },
    });
    return undefined;
  }
}

import { Component, computed, inject, input, signal } from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { SettingsStore } from "../settings/settings-store";
import { adminConsentUrl } from "./admin-consent";
import { BrowserRequest, SessionStore } from "./session-store";

/** Was die IT tun muss, wenn eine Organisation Daylane erst freigeben will, samt Link für sie. */
@Component({
  selector: "app-admin-consent-help",
  imports: [Icon],
  template: `
    <ol>
      <li>
        {{ t.sendLink }}
        @if (link(); as url) {
          <span class="link">
            <code>{{ url }}</code>
            <button type="button" (click)="copy(url)">
              <dl-icon [name]="copied() ? 'check' : 'draft'" [size]="16" />
              {{ copied() ? t.copied : t.copyLink }}
            </button>
          </span>
        }
        <span class="visually-hidden" role="status">{{ copied() ? t.linkCopied : "" }}</span>
      </li>
      <li>{{ t.approve }}</li>
      <li>{{ t.retry }}</li>
    </ol>
    <p>{{ t.note }}</p>
  `,
  styles: `
    ol,
    p {
      margin: 0;
      line-height: 1.5;
    }
    ol {
      padding-left: 1.3rem;
    }
    li + li,
    p {
      margin-top: 0.5rem;
    }
    .link {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.5rem;
      margin-top: 0.35rem;
    }
    code {
      flex: 0 1 auto;
      min-width: 0;
      padding: 0.35rem 0.6rem;
      border: 1px solid var(--line);
      border-radius: 6px;
      background: var(--bg);
      color: var(--text);
      font-size: 0.87em;
      overflow-wrap: anywhere;
      user-select: all;
    }
    button {
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
    }
  `,
})
export class AdminConsentHelp {
  protected readonly t = texts.signIn.adminConsent;
  private readonly session = inject(SessionStore);
  private readonly settings = inject(SettingsStore);

  /** Was nicht durchging; es sagt, um welche App-Registrierung es geht. */
  readonly request = input.required<BrowserRequest>();

  protected readonly link = computed(() => {
    const { accountId, registration } = this.request();
    const account = this.session.accounts().find((a) => a.id === accountId);
    const own = registration ?? account?.ownRegistration;
    const setup = this.settings.setup();
    const clientId = own?.clientId ?? setup?.clientId;
    return clientId ? adminConsentUrl(clientId, own?.tenant ?? setup?.tenant ?? null) : null;
  });
  protected readonly copied = signal(false);

  protected async copy(url: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(url);
      this.copied.set(true);
    } catch {
      // Dann bleibt das Markieren von Hand.
    }
  }
}

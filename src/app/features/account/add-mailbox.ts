import { Component, computed, inject, input, signal } from "@angular/core";
import { FormField, FormRoot, form, required, validate } from "@angular/forms/signals";

import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { isPlausibleAddress } from "../mail/recipients";
import type { SignedInAccount } from "./account-api";
import { SessionStore } from "./session-store";

/** Geteiltes Postfach über seine Adresse hinzufügen; steht unter jedem Konto, das welche haben kann. */
@Component({
  selector: "app-add-mailbox",
  imports: [FormField, FormRoot, Icon],
  template: `
    @let id = "mailbox-address-" + owner().id;
    <details [open]="open()" (toggle)="toggled($event)">
      <summary>
        <dl-icon name="chevron-right" [size]="16" />
        {{ t.title }}
      </summary>
      <form [formRoot]="f">
        <label [for]="id">{{ t.address }}</label>
        <div class="line">
          <input
            [id]="id"
            type="email"
            autocomplete="off"
            spellcheck="false"
            [placeholder]="t.addressExample"
            [attr.aria-describedby]="id + '-error ' + id + '-hint'"
            [formField]="f.address"
          />
          <button type="submit" [disabled]="session.busy() !== 'idle'">
            {{ adding() ? t.checking : t.submit }}
          </button>
        </div>
        <p
          [id]="id + '-error'"
          class="problem"
          [hidden]="!(f.address().touched() && f.address().invalid())"
        >
          {{ f.address().errors()[0]?.message }}
        </p>
        <p [id]="id + '-hint'" class="hint">{{ t.hint }}</p>
      </form>
    </details>
    <p class="visually-hidden" role="status">{{ announcement() }}</p>
  `,
  styles: `
    summary {
      display: flex;
      align-items: center;
      gap: 0.4rem;
      padding: 0.6rem 1rem;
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
      display: grid;
      gap: 0.35rem;
      padding: 0.25rem 1rem 1rem;
    }
    .line {
      display: flex;
      flex-wrap: wrap;
      gap: 0.5rem;
    }
    input {
      flex: 0 1 22rem;
      min-width: 0;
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
    :host-context([data-layout="lane"]) button {
      min-height: 2.75rem;
      border-radius: 10px;
      font-weight: 600;
    }
  `,
})
export class AddMailbox {
  protected readonly t = texts.accounts.addMailbox;
  protected readonly session = inject(SessionStore);

  readonly owner = input.required<SignedInAccount>();

  protected readonly open = signal(false);
  protected readonly announcement = signal("");
  /** Läuft gerade für dieses Konto und nicht für ein anderes. */
  protected readonly adding = computed(
    () => this.session.busy() === "adding" && this.session.request().accountId === this.owner().id,
  );

  private readonly model = signal({ address: "" });
  protected readonly f = form(
    this.model,
    (p) => {
      required(p.address, { message: this.t.addressMissing });
      validate(p.address, ({ value }) =>
        !value().trim() || isPlausibleAddress(value().trim())
          ? null
          : { kind: "address", message: this.t.addressInvalid },
      );
    },
    { submission: { action: async () => this.add() } },
  );

  protected toggled(event: Event): void {
    this.open.set((event.target as HTMLDetailsElement).open);
  }

  private async add(): Promise<undefined> {
    const address = this.model().address.trim();
    this.announcement.set("");
    if (await this.session.addMailbox(this.owner().id, address)) {
      this.f().reset({ address: "" });
      this.open.set(false);
      this.announcement.set(this.t.added(address));
    }
    return undefined;
  }
}

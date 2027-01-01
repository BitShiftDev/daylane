import {
  Component,
  DOCUMENT,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from "@angular/core";

import { Icon } from "../../shared/icons/icon";
import { StepFocus } from "../../shared/step-focus";
import { formatList } from "../../texts/format";
import { texts } from "../../texts/texts";
import { SessionStore } from "../account/session-store";
import type { Signature } from "./settings-api";
import { SignatureEditor } from "./signature-editor";
import { SignatureStore, SignatureUse, signatureName } from "./signature-store";

const USES: readonly SignatureUse[] = ["newMail", "replies"];

/** Die Signaturen in den Einstellungen: Liste samt Editor und die Vorgaben des gezeigten Kontos. */
@Component({
  selector: "app-signature-section",
  imports: [Icon, SignatureEditor, StepFocus],
  templateUrl: "./signature-section.html",
  styleUrl: "./signature-section.css",
})
export class SignatureSection {
  protected readonly t = texts.settings.signatures;
  protected readonly common = texts.common;
  protected readonly uses = USES;
  protected readonly nameOf = signatureName;

  protected readonly session = inject(SessionStore);
  protected readonly store = inject(SignatureStore);
  private readonly document = inject(DOCUMENT);
  private readonly injector = inject(Injector);

  private readonly addButton = viewChild<ElementRef<HTMLElement>>("create");

  /** Signatur, deren Editor offen ist. */
  protected readonly open = signal<string | null>(null);
  /** Signatur, vor deren Löschen gerade nachgefragt wird. */
  protected readonly deleting = signal<string | null>(null);

  /** Wem die Vorgaben gehören; `null` bei nur einem Konto. */
  protected readonly address = computed(() => {
    const account = this.session.account();
    return account && this.session.distinguishingName(account.id);
  });

  protected toggle(id: string): void {
    this.deleting.set(null);
    this.open.update((open) => (open === id ? null : id));
  }

  protected add(accountId: string): void {
    const { id } = this.store.add(accountId);
    this.deleting.set(null);
    this.open.set(id);
    this.afterRender(() => {
      const name = this.document.querySelector<HTMLInputElement>("#signature-name");
      name?.focus();
      name?.select();
    });
  }

  protected remove(id: string): void {
    this.deleting.set(null);
    this.store.remove(id);
    this.afterRender(() => this.addButton()?.nativeElement.focus());
  }

  /** Was das Löschen an den Vorgaben ändert; `null`, wenn die Signatur nirgends eine ist. */
  protected consequence({ id }: Signature): string | null {
    const accounts = this.store.accountsWith(id).map((accountId) => this.session.find(accountId));
    const known = accounts.flatMap((account) => account?.email ?? []);
    const signedOut = accounts.length - known.length;
    return accounts.length > 0
      ? this.t.deleteDefault(
          formatList([...known, ...(signedOut > 0 ? [this.t.signedOut(signedOut)] : [])]),
        )
      : null;
  }

  private afterRender(action: () => void): void {
    afterNextRender(action, { injector: this.injector });
  }
}

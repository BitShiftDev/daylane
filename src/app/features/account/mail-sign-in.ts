import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from "@angular/core";
import { FormField, FormRoot, form, hidden, required, validate } from "@angular/forms/signals";

import { CommandError, describeError, toCommandError } from "../../shared/command-error";
import { Icon } from "../../shared/icons/icon";
import { texts } from "../../texts/texts";
import { MailApi } from "../mail/mail-api";
import { isPlausibleAddress } from "../mail/recipients";
import { AccountApi, Encryption, MailServerLookup } from "./account-api";
import { type MailSignIn, SessionStore } from "./session-store";

/** Port für IMAP mit TLS von Anfang an. */
const IMAPS = "993";
/** Übliche Ports zum Senden. */
const SMTP_PORTS: Record<Encryption, string> = { tls: "465", startTls: "587" };

/**
 * Fenster, in dem sich ein Konto über IMAP anmeldet: erst die Adresse, dann das
 * Passwort und, wenn Daylane sie nicht kennt, die Server. Braucht ein Konto nur
 * ein neues Passwort, beginnt es dort.
 */
@Component({
  selector: "app-mail-sign-in",
  imports: [FormField, FormRoot, Icon],
  templateUrl: "./mail-sign-in.html",
  styleUrl: "./mail-sign-in.css",
})
export class MailSignInDialog {
  protected readonly t = texts.accounts.mailSignIn;
  protected readonly cancelLabel = texts.common.cancel;
  protected readonly describeError = describeError;

  protected readonly session = inject(SessionStore);
  private readonly api = inject(AccountApi);
  private readonly mailApi = inject(MailApi);
  private readonly injector = inject(Injector);

  readonly request = input.required<MailSignIn>();

  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>("dialog");

  /** Das Konto, das ein neues Passwort braucht. */
  protected readonly account = computed(() => this.request().account);

  /** Was zur Adresse bekannt ist; `null`, solange sie noch nicht feststeht. */
  protected readonly found = signal<MailServerLookup | null>(null);
  protected readonly step = computed(() => {
    if (this.account()) {
      return "password";
    }
    const found = this.found();
    return found ? (found.microsoft ? "microsoft" : "password") : "address";
  });
  protected readonly searching = signal(false);
  /** Die Felder zu den Servern sind offen. */
  protected readonly editsServer = signal(false);
  protected readonly connecting = computed(() => this.session.busy() === "connecting");
  protected readonly error = signal<CommandError | null>(null);

  protected readonly title = computed(() => {
    if (this.account()) {
      return this.t.renewTitle;
    }
    return this.step() === "microsoft" ? this.t.microsoftTitle : this.t.title;
  });
  /** Die Anmeldung bei Microsoft ist auf diesem Rechner eingerichtet. */
  protected readonly microsoftReady = computed(() => {
    const status = this.session.status.hasValue() ? this.session.status.value() : null;
    return status !== null && status.configured && status.problem === null;
  });
  protected readonly hintText = computed(() => {
    const hint = this.found()?.hint;
    return hint ? this.t.hints[hint.kind](hint.provider) : null;
  });

  /** Wohin das Passwort geht, solange die Felder dazu geschlossen sind. */
  protected readonly serverNames = computed(() => {
    const found = this.found();
    const hosts = [this.account()?.mailServer?.host, found?.server?.host, found?.outgoing?.host];
    return [...new Set(hosts.filter(Boolean))].join(", ");
  });

  private readonly addressModel = signal({ address: "" });
  protected readonly address = computed(
    () => this.account()?.email ?? this.addressModel().address.trim(),
  );
  protected readonly addressForm = form(
    this.addressModel,
    (p) => {
      required(p.address, { message: this.t.addressMissing });
      validate(p.address, ({ value }) =>
        !value().trim() || isPlausibleAddress(value().trim())
          ? null
          : { kind: "address", message: this.t.addressInvalid },
      );
    },
    { submission: { action: async () => this.search() } },
  );

  protected readonly model = signal({
    name: "",
    password: "",
    host: "",
    port: IMAPS,
    user: "",
    outgoingHost: "",
    outgoingPort: SMTP_PORTS.tls,
    encryption: "tls" as Encryption,
    outgoingUser: "",
  });
  protected readonly f = form(
    this.model,
    (p) => {
      required(p.password, { message: this.t.passwordMissing });
      for (const field of [
        p.host,
        p.port,
        p.user,
        p.outgoingHost,
        p.outgoingPort,
        p.encryption,
        p.outgoingUser,
      ]) {
        hidden(field, { when: () => !this.editsServer() });
      }
      required(p.host, { message: this.t.hostMissing });
      required(p.user, { message: this.t.userMissing });
      validate(p.port, ({ value }) =>
        isPort(value()) ? null : { kind: "port", message: this.t.portInvalid },
      );
      required(p.outgoingHost, { message: this.t.outgoingHostMissing });
      validate(p.outgoingPort, ({ value }) =>
        isPort(value()) ? null : { kind: "port", message: this.t.outgoingPortInvalid },
      );
    },
    { submission: { action: async () => this.connect() } },
  );

  constructor() {
    effect(() => {
      const dialog = this.dialog().nativeElement;
      if (dialog.open) {
        return;
      }
      // jsdom kennt `showModal` nicht; dort genügt das Attribut.
      if (typeof dialog.showModal === "function") {
        dialog.showModal();
      } else {
        dialog.setAttribute("open", "");
      }
      this.focusInput();
    });
  }

  protected shows(field: { touched(): boolean; invalid(): boolean }): boolean {
    return field.touched() && field.invalid();
  }

  private async search(): Promise<undefined> {
    this.error.set(null);
    this.searching.set(true);
    try {
      const found = await this.api.findMailServer(this.address());
      const { host, port, user } = found.server ?? {
        host: "",
        port: IMAPS,
        user: this.address(),
      };
      const { outgoing } = found;
      const encryption = outgoing?.encryption ?? "tls";
      this.model.update(({ name }) => ({
        name,
        password: "",
        host,
        port: String(port),
        user,
        outgoingHost: outgoing?.host ?? "",
        outgoingPort: outgoing ? String(outgoing.port) : SMTP_PORTS[encryption],
        encryption,
        outgoingUser: outgoing && outgoing.user !== user ? outgoing.user : "",
      }));
      this.f().reset();
      this.editsServer.set(!found.server || !outgoing);
      this.found.set(found);
    } catch (error) {
      this.error.set(toCommandError(error));
    } finally {
      this.searching.set(false);
    }
    this.focusInput();
    return undefined;
  }

  private async connect(): Promise<undefined> {
    const { name, password, host, port, user, encryption, ...m } = this.model();
    const account = this.account();
    this.error.set(null);
    try {
      if (account) {
        await this.session.renewMailPassword(account.id, password);
      } else {
        const server = { host: host.trim(), port: Number(port), user: user.trim() };
        const outgoing = {
          host: m.outgoingHost.trim(),
          port: Number(m.outgoingPort),
          encryption,
          user: m.outgoingUser.trim(),
        };
        await this.session.addMailAccount(this.address(), name.trim(), password, server, outgoing);
      }
      this.close();
    } catch (error) {
      const refused = toCommandError(error);
      this.error.set(refused);
      // Lehnt der Server nicht ab, sondern antwortet er gar nicht richtig, liegt es an ihm.
      if (refused.kind !== "denied" && !account) {
        this.editsServer.set(true);
      }
      this.focusInput(refused.kind === "denied" || account ? "password" : "host");
    }
    return undefined;
  }

  protected editServer(): void {
    this.editsServer.set(true);
    this.focusInput("host");
  }

  /** Wer beim üblichen Port war, ist es nach dem Wechsel wieder. */
  protected switchPort(): void {
    this.model.update((m) => {
      const other = SMTP_PORTS[m.encryption === "tls" ? "startTls" : "tls"];
      const isUsual = m.outgoingPort.trim() === other;
      return isUsual ? { ...m, outgoingPort: SMTP_PORTS[m.encryption] } : m;
    });
  }

  /** Zurück zur Adresse; das Passwort dazu gilt für die nächste nicht mehr. */
  protected changeAddress(): void {
    this.found.set(null);
    this.error.set(null);
    this.model.update((m) => ({ ...m, password: "" }));
    this.focusInput();
  }

  protected signInAtMicrosoft(): void {
    this.close();
    void this.session.signIn();
  }

  protected async openHint(url: string): Promise<void> {
    try {
      await this.mailApi.openLink(url);
    } catch (error) {
      this.error.set(toCommandError(error));
    }
  }

  protected cancel(event: Event): void {
    event.preventDefault();
    // Was der Server gerade prüft, lässt sich nicht zurückholen; das Konto käme trotzdem dazu.
    if (!this.connecting()) {
      this.close();
    }
  }

  private close(): void {
    // Vor dem Entfernen: So gibt der Browser den Fokus dorthin zurück, wo er war.
    this.dialog().nativeElement.close?.();
    this.session.closeMailSignIn();
  }

  /** Setzt den Fokus in das Feld `name`, sonst auf das erste, das etwas braucht. */
  private focusInput(name?: string): void {
    afterNextRender(
      () => {
        const dialog = this.dialog().nativeElement;
        const wanted = name
          ? dialog.querySelector<HTMLInputElement>(`[data-field="${name}"]`)
          : (dialog.querySelector<HTMLInputElement>("[data-field]:placeholder-shown") ??
            dialog.querySelector<HTMLElement>("[data-field], .primary"));
        wanted?.focus();
        if (name === "password") {
          (wanted as HTMLInputElement).select();
        }
      },
      { injector: this.injector },
    );
  }
}

function isPort(value: string): boolean {
  const port = Number(value);
  return /^\s*\d+\s*$/.test(value) && port >= 1 && port <= 65535;
}

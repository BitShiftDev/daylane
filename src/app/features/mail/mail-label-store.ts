import { Service, computed, inject, resource } from "@angular/core";

import { parseHex, readableOn, toHex } from "../../shared/contrast";
import { loadOwned, ownedKey } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { LabelSummary, MailApi } from "./mail-api";

/** Ein Label, wie es an einer Mail steht. */
export interface MailLabel {
  id: string;
  /** Ganzer Name, etwa `Verein/Chor`. */
  name: string;
  /** Der letzte Teil davon, `Chor`. */
  shortName: string;
  background: string;
  color: string;
  inLists: boolean;
}

/**
 * Die eigenen Labels aller Konten, die welche haben. Mails nennen nur IDs; Name und Farbe
 * kommen von hier, damit ein neuer Name gleich überall gilt. `MailStore` meldet jeden Abruf,
 * auch einen ohne geänderte Mails: Ein neuer Name ändert an ihnen nichts.
 */
@Service()
export class MailLabelStore {
  private readonly api = inject(MailApi);
  private readonly session = inject(SessionStore);

  private readonly accountIds = computed<readonly string[]>(
    () =>
      this.session
        .accounts()
        .filter((a) => a.capabilities.labels)
        .map((a) => a.id),
    { equal: (a, b) => a.join("\n") === b.join("\n") },
  );

  private readonly labels = resource({
    params: () => this.accountIds(),
    loader: ({ params: ids }) => loadOwned(ids, (id) => this.api.mailLabels(id)),
  });

  /** Nach Konto und ID: Zwei Konten können verschiedene Labels mit derselben ID haben. */
  private readonly known = computed<ReadonlyMap<string, MailLabel>>(
    () =>
      new Map(
        (this.labels.hasValue() ? this.labels.value() : []).map((label) => [
          ownedKey(label.accountId, label.id),
          shown(label),
        ]),
      ),
  );

  /** Die Labels unter `ids`, nach Name. Was die Liste nicht kennt, gibt es nicht mehr. */
  find(accountId: string, ids: readonly string[]): MailLabel[] {
    return ids
      .flatMap((id) => this.known().get(ownedKey(accountId, id)) ?? [])
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  /** Ein Abruf dieses Kontos ist fertig; die Labels können jetzt andere sein. */
  noteSynced(accountId: string): void {
    if (this.accountIds().includes(accountId)) {
      this.labels.reload();
    }
  }
}

function shown({ id, name, textColor, backgroundColor, inLists }: LabelSummary): MailLabel {
  const background = parseHex(backgroundColor ?? "");
  return {
    id,
    name,
    shortName: name.split("/").at(-1)!.trim() || name,
    background: background ? toHex(background) : "var(--label-bg)",
    color: background
      ? toHex(readableOn(background, parseHex(textColor ?? "")))
      : "var(--label-fg)",
    inLists,
  };
}

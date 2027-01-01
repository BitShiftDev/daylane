import { Service, computed, inject, linkedSignal, resource } from "@angular/core";

import { parseHex, readableOn, toHex } from "../../shared/contrast";
import { Owned, groupBy, loadOwned, ownedKey } from "../account/owned";
import { SessionStore } from "../account/session-store";
import { LabelColor, LabelSummary, MailApi } from "./mail-api";

/** Ein Label, wie es an einer Mail und in der Ordnerleiste steht. */
export interface MailLabel
  extends Pick<LabelSummary, "id" | "inLists" | "sidebar" | "unreadCount" | "olderMissing"> {
  /** Ganzer Name, etwa `Verein/Chor`. */
  name: string;
  /** Der letzte Teil davon, `Chor`. */
  shortName: string;
  background: string;
  color: string;
  /** Die Farben, wie sie beim Anbieter stehen; `null` ohne eigene. */
  ownColor: LabelColor | null;
}

const NO_LABELS: readonly MailLabel[] = [];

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

  /** Was zuletzt gelesen wurde. Kommt ein Konto dazu, bleibt es bis zum Ergebnis dabei. */
  private readonly all = linkedSignal<
    (LabelSummary & Owned)[] | null,
    readonly (MailLabel & Owned)[]
  >({
    source: () => (this.labels.hasValue() ? this.labels.value() : null),
    computation: (labels, previous) => labels?.map(shown) ?? previous?.value ?? [],
  });

  private readonly byAccount = computed(
    () => new Map(groupBy(this.all(), (l) => l.accountId).map((own) => [own[0].accountId, own])),
  );

  /** Nach Konto und ID: Zwei Konten können verschiedene Labels mit derselben ID haben. */
  private readonly known = computed<ReadonlyMap<string, MailLabel>>(
    () => new Map(this.all().map((label) => [ownedKey(label.accountId, label.id), label])),
  );

  /** Alle Labels eines Kontos, auch in der Leiste ausgeblendete. */
  of(accountId: string | undefined): readonly MailLabel[] {
    return this.byAccount().get(accountId ?? "") ?? NO_LABELS;
  }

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

  /** Liest die Labels eines Kontos neu und wartet darauf. */
  async reread(accountId: string): Promise<void> {
    const labels = (await loadOwned([accountId], (id) => this.api.mailLabels(id))).map(shown);
    this.all.update((all) => [...all.filter((l) => l.accountId !== accountId), ...labels]);
  }

  /** An Mails hat sich etwas geändert; damit vielleicht auch, wie viele ungelesen sind. */
  refresh(): void {
    if (this.accountIds().length > 0) {
      this.labels.reload();
    }
  }
}

function shown({
  name,
  textColor,
  backgroundColor,
  ...label
}: LabelSummary & Owned): MailLabel & Owned {
  const background = parseHex(backgroundColor ?? "");
  return {
    ...label,
    name,
    shortName: name.split("/").at(-1)!.trim() || name,
    background: background ? toHex(background) : "var(--label-bg)",
    color: background
      ? toHex(readableOn(background, parseHex(textColor ?? "")))
      : "var(--label-fg)",
    ownColor: backgroundColor === null ? null : { textColor: textColor ?? "", backgroundColor },
  };
}

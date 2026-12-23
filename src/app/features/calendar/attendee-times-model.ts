import type { AttendeeTimes, BusyTime } from "./calendar-api";
import { addDays, splitWall, wallToUtc } from "./calendar-time";

/** So viele Tage ab dem Tag des Termins holt eine Abfrage, für Vorschläge an anderen Tagen. */
const DAYS = 8;
/** Der Anbieter beantwortet weniger als 62 Tage. */
const MAX_DAYS = 60;
const DAY_MS = 86_400_000;
const MINUTE_MS = 60_000;

/** Vorgeschlagen wird zwischen 8 und 18 Uhr, wie bei den Lücken in „Angekommen“. */
const FIRST_HOUR = 8;
const LAST_HOUR = 18;
const STEP_MINUTES = 30;
const SUGGESTIONS = 3;
/** Höchstens so viele Vorschläge je Tag, damit auch ein anderer Tag vorkommt. */
const SUGGESTIONS_PER_DAY = 2;

export interface Span {
  start: Date;
  end: Date;
}

/** Jemand, dessen Zeiten gefragt sind. */
export interface Invitee {
  address: string;
  /** Anzeigename; „Du“ für das eigene Konto. */
  name: string;
  self: boolean;
}

/** Der Termin, wie er vor der Änderung war; er steht schon in den Kalendern. */
export interface OriginalEvent extends Span {
  /** Kleingeschriebene Adressen, bei denen er im Kalender steht; bei einem selbst gilt das immer. */
  addresses: ReadonlySet<string>;
}

/** Belegte Zeit als Zeitpunkte. */
export interface Block extends Span {
  status: BusyTime["status"];
}

/** Zustand einer Person zur Zeit des Termins; `hidden`: nicht sichtbar. */
export type Availability = "free" | BusyTime["status"] | "hidden";

export interface InviteeTimes extends Invitee {
  /** `null`, wenn der Anbieter die Zeiten nicht zeigt. */
  blocks: Block[] | null;
  availability: Availability;
  /** Die belegte Zeit, die dem Termin im Weg steht. */
  conflict: Block | null;
}

/** Was am stärksten stört, zuerst. */
const SEVERITY: BusyTime["status"][] = ["oof", "busy", "tentative", "unknown"];

/**
 * Zeitraum für die Abfrage: ab Beginn des ersten Tags, damit sie bei einer
 * anderen Uhrzeit am selben Tag gleich bleibt. `null` bei sehr langen Terminen.
 */
export function queryWindow({ start, end }: Span, timeZone: string): Span | null {
  if (end < start || end.getTime() - start.getTime() > (MAX_DAYS - 1) * DAY_MS) {
    return null;
  }
  const midnight = (day: string) => wallToUtc(day, "00:00", timeZone)!;
  const first = splitWall(start, timeZone).date;
  const until = midnight(addDays(first, DAYS));
  const last = midnight(addDays(splitWall(end, timeZone).date, 1));
  return { start: midnight(first), end: last > until ? last : until };
}

/**
 * Verbindet Personen mit den Antworten des Anbieters. `ownElsewhere` sind die
 * belegten Zeiten aus den anderen eigenen Konten; sie zählen in der eigenen Zeile.
 */
export function inviteeTimes(
  people: readonly Invitee[],
  answers: readonly AttendeeTimes[],
  event: Span,
  original: OriginalEvent | null,
  ownElsewhere: readonly AttendeeTimes[] = [],
): InviteeTimes[] {
  const byAddress = new Map(answers.map((a) => [a.address.toLowerCase(), a.busy]));
  return people.map((person) => {
    const key = person.address.toLowerCase();
    const busy = byAddress.get(key);
    if (!busy) {
      return { ...person, blocks: null, availability: "hidden", conflict: null };
    }
    let blocks = toBlocks(busy);
    if (original && (person.self || original.addresses.has(key))) {
      blocks = without(blocks, original);
    }
    if (person.self) {
      blocks = [...blocks, ...ownElsewhere.flatMap((own) => blocksElsewhere(own, original))];
    }
    const conflict = worst(blocks.filter((b) => overlaps(b, event)));
    return { ...person, blocks, availability: conflict?.status ?? "free", conflict };
  });
}

function toBlocks(busy: readonly BusyTime[]): Block[] {
  return busy.map((b) => ({ start: new Date(b.start), end: new Date(b.end), status: b.status }));
}

/** Ist auch das andere eigene Konto eingeladen, steht der Termin dort ein zweites Mal. */
function blocksElsewhere({ address, busy }: AttendeeTimes, original: OriginalEvent | null): Block[] {
  const blocks = toBlocks(busy ?? []);
  return original?.addresses.has(address.toLowerCase()) ? without(blocks, original) : blocks;
}

/** Nimmt den Termin selbst heraus, höchstens einmal: Ein zweiter zur selben Zeit stört wirklich. */
function without(blocks: Block[], own: Span): Block[] {
  const index = blocks.findIndex(
    (b) => b.start.getTime() === own.start.getTime() && b.end.getTime() === own.end.getTime(),
  );
  return blocks.filter((_, i) => i !== index);
}

function worst(blocks: readonly Block[]): Block | null {
  for (const status of SEVERITY) {
    const found = blocks.find((b) => b.status === status);
    if (found) {
      return found;
    }
  }
  return null;
}

/** Berühren sich nur die Ränder, stört das nicht; ein Termin ohne Dauer belegt seine Minute. */
function overlaps(block: Span, event: Span): boolean {
  const end = Math.max(event.end.getTime(), event.start.getTime() + MINUTE_MS);
  return block.start.getTime() < end && block.end > event.start;
}

/**
 * Nächste Zeiten gleicher Dauer, zu denen alle mit sichtbaren Zeiten frei
 * sind: werktags zwischen 8 und 18 Uhr, nie in der Vergangenheit.
 */
export function commonTimes(
  people: readonly InviteeTimes[],
  event: Span,
  timeZone: string,
  now: Date,
): Span[] {
  const blocks = people.flatMap((p) => p.blocks ?? []);
  const duration = event.end.getTime() - event.start.getTime();
  const first = splitWall(event.start, timeZone).date;
  const found: Span[] = [];
  for (let d = 0; d < DAYS && found.length < SUGGESTIONS; d++) {
    const day = addDays(first, d);
    const weekday = new Date(`${day}T00:00:00Z`).getUTCDay();
    if (weekday === 0 || weekday === 6) {
      continue;
    }
    const close = wallToUtc(day, clock(LAST_HOUR), timeZone)!.getTime();
    let cursor = wallToUtc(day, clock(FIRST_HOUR), timeZone)!.getTime();
    let today = 0;
    while (
      cursor + duration <= close &&
      today < SUGGESTIONS_PER_DAY &&
      found.length < SUGGESTIONS
    ) {
      const span = { start: new Date(cursor), end: new Date(cursor + duration) };
      if (span.start >= now && !blocks.some((b) => overlaps(b, span))) {
        found.push(span);
        today++;
        // Der nächste Vorschlag soll sich nicht mit diesem überschneiden.
        cursor += Math.max(STEP_MINUTES, Math.ceil(duration / MINUTE_MS / STEP_MINUTES) * STEP_MINUTES) * MINUTE_MS;
      } else {
        cursor += STEP_MINUTES * MINUTE_MS;
      }
    }
  }
  return found;
}

const clock = (hour: number) => `${String(hour).padStart(2, "0")}:00`;

/** Der Ausschnitt des Tags, den die Balken zeigen: 8 bis 18 Uhr, mehr, wenn der Termin es braucht. */
export function dayScale(event: Span, timeZone: string): Span & { hours: { label: string; at: number }[] } {
  const day = splitWall(event.start, timeZone).date;
  const next = addDays(day, 1);
  const midnight = wallToUtc(next, "00:00", timeZone)!;
  const startHour = Number(splitWall(event.start, timeZone).time.slice(0, 2));
  const end = splitWall(event.end, timeZone);
  const endHour =
    event.end >= midnight ? 24 : Number(end.time.slice(0, 2)) + (end.time.endsWith("00") ? 0 : 1);
  const from = Math.min(FIRST_HOUR, startHour);
  const to = Math.max(LAST_HOUR, endHour);
  const at = (hour: number) =>
    hour === 24 ? midnight : wallToUtc(day, clock(hour), timeZone)!;
  const scale = { start: at(from), end: at(to) };
  const step = to - from > 12 ? 4 : 2;
  const hours = [];
  for (let hour = Math.ceil(from / step) * step; hour < to; hour += step) {
    hours.push({ label: String(hour), at: position(at(hour), scale) });
  }
  return { ...scale, hours };
}

function position(at: Date, scale: Span): number {
  const share = (at.getTime() - scale.start.getTime()) / (scale.end.getTime() - scale.start.getTime());
  return Math.min(100, Math.max(0, share * 100));
}

/** Lage auf dem Balken in Prozent; `null`, wenn die Zeit außerhalb liegt. */
export function barPlace(span: Span, scale: Span): { left: number; width: number } | null {
  const left = position(span.start, scale);
  const width = position(span.end, scale) - left;
  return width > 0 ? { left, width } : null;
}

const AVAILABILITY: Record<Availability, string> = {
  free: "frei",
  tentative: "mit Vorbehalt",
  busy: "beschäftigt",
  oof: "abwesend",
  unknown: "vielleicht belegt",
  hidden: "Zeiten nicht sichtbar",
};

/** Zustand in Worten, etwa „beschäftigt 10:00–11:30“. */
export function describeAvailability(person: InviteeTimes, event: Span, timeZone: string): string {
  const text = AVAILABILITY[person.availability];
  if (!person.conflict) {
    return text;
  }
  const { start, end } = person.conflict;
  const from = splitWall(start, timeZone);
  const to = splitWall(end, timeZone);
  if (from.date === to.date) {
    const sameDay = from.date === splitWall(event.start, timeZone).date;
    return `${text} ${sameDay ? "" : `${shortDay(start, timeZone)}, `}${from.time}–${to.time}`;
  }
  // Endet es um Mitternacht, gehört der Tag danach nicht mehr dazu.
  const lastDay = new Date(end.getTime() - 1);
  if (from.time === "00:00" && to.time === "00:00") {
    const one = splitWall(lastDay, timeZone).date === from.date;
    return `${text} ${one ? "ganztägig" : `bis ${shortDay(lastDay, timeZone)}`}`;
  }
  return `${text} bis ${shortDay(end, timeZone)}, ${to.time}`;
}

/** „Mi., 30.12.“ */
export function shortDay(at: Date, timeZone: string): string {
  return new Intl.DateTimeFormat("de-DE", {
    weekday: "short",
    day: "numeric",
    month: "numeric",
    timeZone,
  }).format(at);
}

/** „Mi., 30.12., 10:00–11:00“ */
export function describeSpan({ start, end }: Span, timeZone: string): string {
  return `${shortDay(start, timeZone)}, ${splitWall(start, timeZone).time}–${splitWall(end, timeZone).time}`;
}

/** Ein Satz über alle; ganz oben, weil er meist reicht. */
export function summarize(people: readonly InviteeTimes[]): string {
  const others = people.filter((p) => !p.self);
  if (others.every((p) => p.availability === "hidden")) {
    return others.length === 1
      ? "Microsoft zeigt von dieser Person keine Zeiten."
      : "Microsoft zeigt von den Teilnehmenden keine Zeiten.";
  }
  const cannot = people.filter((p) => p.availability === "busy" || p.availability === "oof");
  if (cannot.length > 0) {
    return `${subject(cannot, ["hast", "hat", "haben"])} keine Zeit.`;
  }
  const maybe = people.filter((p) => p.availability === "tentative" || p.availability === "unknown");
  if (maybe.length > 0) {
    return `${subject(maybe, ["kannst", "kann", "können"])} vielleicht nicht.`;
  }
  return people.some((p) => p.availability === "hidden")
    ? "Alle, deren Zeiten sichtbar sind, haben Zeit."
    : "Alle haben Zeit.";
}

/** Wer es ist, mit dem passenden Verb: `[du, eine Person, mehrere]`. */
function subject(people: readonly Invitee[], verbs: [string, string, string]): string {
  if (people.length === 1) {
    return `${people[0].name} ${people[0].self ? verbs[0] : verbs[1]}`;
  }
  // „Du und Jana habt“ klänge anders als „Anna und Jana haben“; gezählt stimmt es immer.
  return people.length === 2 && !people.some((p) => p.self)
    ? `${people[0].name} und ${people[1].name} ${verbs[2]}`
    : `${people.length} Personen ${verbs[2]}`;
}

import { say } from "./demo-text";

/** Erfundene Personen, die in mehreren Beispieldaten vorkommen. */

export interface DemoPerson {
  name: string;
  address: string;
}

/** Adresse aus Vor- und Nachname, etwa `anna.berger@example.org`. */
function person(name: string, address = `${name.toLowerCase().replace(" ", ".")}@example.org`): DemoPerson {
  return { name, address };
}

export const ALEX = person(say({ de: "Alex Neumann", en: "Alex Newman" }));
export const ANNA = person(say({ de: "Anna Berger", en: "Anna Baker" }));
export const BEN = person(say({ de: "Ben Hoff", en: "Ben Hale" }));
export const CARLA = say({
  de: person("Carla Weiß", "carla.weiss@example.org"),
  en: person("Carla White"),
});
export const JANA = say({
  de: person("Jana Köhler", "jana.koehler@example.org"),
  en: person("Jenna Cole"),
});
export const JOERG = say({
  de: person("Jörg Krämer", "joerg.kraemer@example.org"),
  en: person("George Cramer"),
});
export const JONAS = person(say({ de: "Jonas Wagner", en: "Joel Walker" }));
export const MAREK = person("Marek Nowak");
export const SOPHIE = person(say({ de: "Sophie Wagner", en: "Sophie Walker" }));

/** Absender einer Mail in den Beispieldaten. */
export function from({ name, address }: DemoPerson): { fromName: string; fromAddress: string } {
  return { fromName: name, fromAddress: address };
}

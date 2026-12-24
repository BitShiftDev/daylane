/**
 * Form eines deutschen Textobjekts, die jede andere Sprache haben muss: gleiche
 * Schlüssel, Texte als `string`, Funktionen mit denselben Parametern. Fehlt in
 * einer Sprache ein Text oder ist einer übrig, scheitert die Typprüfung.
 */
export type TextsLike<T> = T extends string
  ? string
  : T extends (...args: infer A) => infer R
    ? (...args: A) => TextsLike<R>
    : { readonly [K in keyof T]: TextsLike<T[K]> };

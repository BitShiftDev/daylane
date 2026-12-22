// Friert Object.prototype ein, damit fremder Code dort nichts unterschiebt.
//
// `freezePrototype` von Tauri tut dasselbe, verbietet aber auch, geerbte Namen
// an gewöhnlichen Objekten zu setzen (`instanz.constructor = …`). FullCalendar
// macht das, und der klassische Kalender bliebe leer. Deshalb werden die Werte
// vorher zu Settern, die am Objekt selbst eine eigene Eigenschaft anlegen.
"use strict";
const proto = Object.prototype;
for (const key of Reflect.ownKeys(proto)) {
  const property = Object.getOwnPropertyDescriptor(proto, key);
  if (!("value" in property)) continue;
  Object.defineProperty(proto, key, {
    configurable: false,
    enumerable: false,
    get: () => property.value,
    set(value) {
      if (this === proto) throw new TypeError("Object.prototype ist eingefroren");
      Object.defineProperty(this, key, {
        value,
        configurable: true,
        enumerable: true,
        writable: true,
      });
    },
  });
}
Object.freeze(proto);

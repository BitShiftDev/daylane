import { german } from "./app/texts/de";
import { activate } from "./app/texts/texts";

// Wie `main.ts`: Die Sprache steht fest, bevor die Tests Module der App laden.
activate({ language: "de", locale: "de-DE" }, german);

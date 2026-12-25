/**
 * Findet feste Texte der Oberfläche und des Kerns, für `check-texts.mjs`.
 *
 * Vorlagen und TypeScript zerlegt der jeweilige Compiler. In Vorlagen zählt
 * jeder sichtbare Text, in TypeScript alles, was deutsch oder wie eine
 * Beschriftung geschrieben ist (samt `"de-DE"`), in Rust nur, was deutsch
 * aussieht. Das entscheiden Buchstaben und häufige Wörter; vereinzelt trifft es
 * daneben.
 *
 * Ist eine Fundstelle doch kein Text der Oberfläche, nimmt ein Kommentar davor
 * sie mit einem Grund aus: `check:texts aus: nur in der Konsole`. Er gilt in
 * Rust für die nächste Anweisung oder den nächsten Block, in Vorlagen für das
 * nächste Element.
 */
import { parseTemplate } from "@angular/compiler";
import ts from "typescript";

/** Eigennamen; sie heißen in jeder Sprache gleich. */
const NAMES = /\b(?:Daylane|Microsoft|Outlook|Teams|Entra|DAYLANE_\w+)\b/g;
const WORD = /\p{L}{2,}/u;

const GERMAN_LETTER = /[äöüßÄÖÜ„]/;
/** Häufige Wörter, die in Kennungen, SQL und Protokollen nicht vorkommen; auch großgeschrieben. */
const GERMAN_WORDS = `
  aber alle allen als auch auf aus bei beim bis bitte da damit dann das dass dein deine deinem deinen
  deiner dem den der des die diese diesem diesen dieser dieses dir dort du durch ein eine einem einen
  einer eines erst es gibt hat heute hier hierher ihr ihre im ist jede jeder jedes jetzt kann kein keine
  keinem keinen keiner mehr mit morgen muss nach neu neue neuen neuer neues nicht nichts noch nur oder
  ohne schon sich sie sind und unter vielleicht vom von vor vorher werden wird wurde wurden zu zum zur
  zusammen zwischen
  archiviert beginnt fehlgeschlagen gelesen gesendet ungelesen unbekannt unbekannte unbekanntes verschoben`;
const GERMAN_NOUNS = `
  Abbrechen Absender Anhang Antwort Betreff Datei Datenbank Einstellungen Entwurf Ereignis Fehler
  Kalender Kategorie Kontakt Kontakte Konto Mails Minuten Ordner Postfach Profil Regel Regeln Serie
  Stunde Stunden Tag Tage Tagen Termin Termine Titel Uhr Woche Zeit Zeile Ziel`;
const words = (list) => list.trim().split(/\s+/);
const GERMAN_WORD = new RegExp(
  `(?<![\\w-])(?:(?:${[
    ...words(GERMAN_WORDS).map((word) => `[${word[0]}${word[0].toUpperCase()}]${word.slice(1)}`),
    ...words(GERMAN_NOUNS),
  ].join("|")})(?![\\w-])|[A-Z][a-z]+(?:ung|ungen|heit|keit|fehler)\\b)`,
);

/** Ein großgeschriebenes Wort oder ein Satz: `Abbrechen`, `Ganzer Tag`. */
const LABEL = /^[A-ZÄÖÜ][a-zäöüß]+(?:-[A-ZÄÖÜa-zäöüß]+)*(?:\s.*)?[.:…?!]?$/s;
/** Tasten und Schnittstellen, die wie ein Wort aussehen. */
const NOT_A_LABEL =
  /^(?:Alt|Arrow\w+|Backspace|Control|Ctrl|Date|Delete|End|Enter|Escape|Files|Home|Insert|Meta|Page(?:Up|Down)|Shift|Space|Tab)$/;

/** Ausnahme in einem Kommentar; ohne Grund zählt sie nicht. */
const EXEMPT = /check:texts aus: \S/;

/** Attribute, deren Wert jemand sieht oder vorgelesen bekommt. */
const VISIBLE_ATTRIBUTE =
  /^(?:alt|title|label|placeholder|aria-(?:label|description|placeholder|roledescription|valuetext))$/;

export function isGerman(text) {
  return GERMAN_LETTER.test(text) || GERMAN_WORD.test(text);
}

/** Text in einer Vorlage: jedes Wort, das kein Eigenname ist. */
function isVisible(text) {
  return WORD.test(text.replace(NAMES, ""));
}

/** Zeichenkette in Code, die jemand zu lesen bekommt und die keine Kennung ist, oder Deutsch als Sprache für `Intl`. */
function isLabel(text) {
  const rest = text.replace(NAMES, "").trim();
  return (
    /^de(?:-DE)?$/.test(text) ||
    (WORD.test(rest) && (isGerman(rest) || (LABEL.test(rest) && !NOT_A_LABEL.test(rest))))
  );
}

/** Feste Texte einer Datei als `{ line, text }`; was für eine Datei, sagt die Endung. */
export function findTexts(path, source) {
  const find = path.endsWith(".html") ? inTemplate : path.endsWith(".rs") ? inRust : inTypeScript;
  return find(source, path)
    .sort((a, b) => a.offset - b.offset)
    .map(({ offset, text }) => ({
      line: source.slice(0, offset).split("\n").length,
      text: text.replace(/\s+/g, " ").trim(),
    }));
}

// ---------- Vorlagen ----------

/** Geht durch alles, was der Compiler liefert: Elemente, Blöcke und Ausdrücke. */
function inTemplate(source, path, start = 0) {
  const { nodes, errors, commentNodes } = parseTemplate(source, path, {
    preserveWhitespaces: false,
    collectCommentNodes: true,
  });
  if (errors?.length) {
    throw new Error(`${path}: ${errors[0].msg}`);
  }
  /** Wo die Elemente beginnen, vor denen eine Ausnahme steht. */
  const exempt = new Set(
    commentNodes
      .filter(({ value }) => EXEMPT.test(value))
      .map(({ sourceSpan: { end } }) => end.offset + source.slice(end.offset).search(/\S|$/)),
  );
  const found = [];
  const seen = new Set();
  const visit = (node, at) => {
    if (typeof node !== "object" || node === null || seen.has(node)) {
      return;
    }
    seen.add(node);
    if (kindOf(node) === "Other" && exempt.has(node.startSourceSpan?.start.offset)) {
      return;
    }
    if (Array.isArray(node)) {
      node.forEach((n) => visit(n, at));
      return;
    }
    const kind = kindOf(node);
    // Ausdrücke haben Zahlen als Stelle, Elemente ein Objekt.
    const span = node.sourceSpan?.start;
    const offset = typeof span === "number" ? span : (span?.offset ?? at);
    const add = (text) => found.push({ offset: start + offset, text });
    if (kind === "Text" && isVisible(node.value)) {
      add(node.value);
    } else if (kind === "Attribute") {
      // Auch Eingaben eigener Komponenten, etwa `fileLabel="Archivieren"`.
      if (VISIBLE_ATTRIBUTE.test(node.name) ? isVisible(node.value) : isLabel(node.value)) {
        add(node.value);
      }
    } else if (kind === "Interpolation") {
      node.strings.filter(isVisible).forEach(add);
    } else if (kind === "Literal" && isLabel(node.text ?? node.value)) {
      add(node.text ?? node.value);
    }
    for (const [key, value] of Object.entries(node)) {
      if (!(kind === "Comparison" && isPlainText(value)) && !/span$/i.test(key)) {
        visit(value, offset);
      }
    }
  };
  visit(nodes, 0);
  return found;
}

/** Am Aufbau erkannt; die Namen der Klassen ändert der Build von Angular. */
function kindOf(node) {
  if (Array.isArray(node.strings) && Array.isArray(node.expressions)) {
    return "Interpolation";
  }
  if ("operation" in node && "left" in node) {
    return /^[!=]==?$/.test(node.operation) ? "Comparison" : "Other";
  }
  if (typeof node.text === "string" && !("value" in node) && typeof node.span?.start === "number") {
    return "Literal";
  }
  if (typeof node.value !== "string") {
    return "Other";
  }
  if (typeof node.span?.start === "number") {
    return "Literal";
  }
  if ("keySpan" in node) {
    return "Attribute";
  }
  return "name" in node ? "Other" : "Text";
}

function isPlainText(node) {
  return typeof node?.value === "string";
}

// ---------- TypeScript ----------

function inTypeScript(source, path) {
  const file = ts.createSourceFile(path, source, ts.ScriptTarget.Latest, true);
  const found = [];
  const visit = (node) => {
    if (isSkipped(node)) {
      return;
    }
    if (ts.isPropertyAssignment(node) && ts.isStringLiteralLike(node.initializer) && isInComponent(node)) {
      const name = node.name.getText(file);
      if (name === "template") {
        // Fluchtzeichen gäbe es nur für ` und $; bisher steht keines in einer Vorlage.
        found.push(...inTemplate(node.initializer.text, path, node.initializer.getStart(file) + 1));
      }
      if (name === "template" || name === "styles") {
        return;
      }
    }
    if (ts.isStringLiteralLike(node) && isLabel(node.text)) {
      found.push({ offset: node.getStart(file), text: node.text });
    } else if (ts.isTemplateExpression(node)) {
      const text = [node.head, ...node.templateSpans.map((s) => s.literal)].map((p) => p.text).join("…");
      if (isLabel(text)) {
        found.push({ offset: node.getStart(file), text });
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return found;
}

/** Was niemand in der Oberfläche liest: Typen, Importe, Vergleiche, Schlüssel und die Konsole. */
function isSkipped(node) {
  const { parent } = node;
  if (ts.isTypeNode(node) || ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
    return true;
  }
  if (ts.isCallExpression(node)) {
    return /^console\./.test(node.expression.getText());
  }
  // Fehler im Code selbst landen in der Konsole; Meldungen des Kerns sind `CommandError`.
  if (ts.isNewExpression(node)) {
    return /Error$/.test(node.expression.getText());
  }
  if (!parent || !ts.isStringLiteralLike(node)) {
    return false;
  }
  return (
    (ts.isPropertyAssignment(parent) && parent.name === node) ||
    (ts.isElementAccessExpression(parent) && parent.argumentExpression === node) ||
    (ts.isCaseClause(parent) && parent.expression === node) ||
    (ts.isBinaryExpression(parent) && /^[!=]==?$/.test(parent.operatorToken.getText()))
  );
}

function isInComponent(property) {
  const call = property.parent?.parent;
  return ts.isCallExpression(call) && ts.isDecorator(call.parent) && call.expression.getText() === "Component";
}

// ---------- Rust ----------

/** Kommentare, Zeichenketten (auch rohe) und einzelne Zeichen; `'a` allein ist eine Lebenszeit. */
const RUST_TOKEN =
  /\/\/[^\n]*|\/\*[\s\S]*?\*\/|\bb?r(#*)"([\s\S]*?)"\1|"((?:[^"\\]|\\[\s\S])*)"|'(?:[^'\\\n]|\\[^\n]+?)'/g;
/** Aufrufe, deren Text in der Konsole landet oder nur im Test auftaucht. */
const RUST_CONSOLE =
  /\b(?:e?print(?:ln)?|panic|unreachable|todo|(?:debug_)?assert(?:_eq|_ne)?)!\s*\(|\.expect\(/g;
const RUST_TEST = /#\[cfg\(test\)\]/g;

function inRust(source) {
  const strings = [];
  const exempt = [];
  // Ohne Kommentare und Zeichenketten lassen sich Klammern zählen.
  const code = source.replace(RUST_TOKEN, (token, _hashes, raw, plain, offset) => {
    const text = raw ?? plain?.replace(/\\\n\s*/g, "").replace(/\\(.)/g, "$1");
    if (text !== undefined) {
      strings.push({ offset, text });
    } else if (token.startsWith("//") && EXEMPT.test(token)) {
      exempt.push(offset);
    }
    return token.replace(/[^\n]/g, " ");
  });
  const skipped = [
    ...[...code.matchAll(RUST_CONSOLE)].map((m) => [m.index, closing(code, m.index + m[0].length - 1)]),
    ...[...code.matchAll(RUST_TEST)].map((m) => [m.index, endOfItem(code, m.index + m[0].length)]),
    ...exempt.map((offset) => [offset, endOfItem(code, offset)]),
  ];
  return strings.filter(
    ({ offset, text }) =>
      isGerman(text.replace(NAMES, "")) && !skipped.some(([from, to]) => from < offset && offset < to),
  );
}

/** Dateien, die es nur im Test gibt, aus `#[cfg(test)] mod name;`, auch mit `#[path = "…"]`. */
export function testFiles(source) {
  const modules =
    /#\[cfg\(test\)\]\s*(?:#\[path = "([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+);/g;
  return [...source.matchAll(modules)].map(([, path, name]) => ({ path, name }));
}

/** Stelle der Klammer, die zu der bei `open` gehört. */
function closing(code, open) {
  let depth = 0;
  for (let i = open; i < code.length; i++) {
    if ("([{".includes(code[i])) {
      depth++;
    } else if (")]}".includes(code[i]) && --depth === 0) {
      return i;
    }
  }
  return code.length;
}

/** Ende dessen, was nach einem Attribut kommt: ein Block in `{}` oder alles bis zum `;`. */
function endOfItem(code, from) {
  for (let i = from; i < code.length; i++) {
    if (code[i] === "{") {
      return closing(code, i);
    }
    if (code[i] === ";") {
      return i;
    }
    if (code[i] === "(" || code[i] === "[") {
      i = closing(code, i);
    }
  }
  return code.length;
}

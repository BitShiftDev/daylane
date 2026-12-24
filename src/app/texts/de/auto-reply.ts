import type { TextsLike } from "../texts-like";

/** Abwesenheitsnotiz in den Einstellungen und der Hinweis über den Mails. Ihr Text selbst wird nie übersetzt. */
export const autoReply = {
  title: "Abwesenheitsnotiz",

  consent: {
    title: "Einmal bei Microsoft zustimmen",
    text: "Die Notiz gehört zu den Einstellungen deines Postfachs. Damit Daylane sie lesen und ändern darf, fragt Microsoft dich im Browser einmal nach der Zustimmung.",
    hint: "In Firmen und Schulen muss das manchmal die IT freigeben. Alles andere in Daylane läuft auch ohne diese Zustimmung weiter.",
    waiting: "Warte auf deine Zustimmung im Browser …",
    allow: "Im Browser zustimmen",
    adminRequired: "Die Abwesenheitsnotiz muss deine IT erst freigeben.",
    denied: (reason: string) => `Microsoft hat die Zustimmung nicht erteilt: ${reason}`,
  },

  on: "Automatisch antworten",
  onHint: "Microsoft verschickt die Antworten, auch wenn Daylane nicht läuft.",
  scheduled: "Nur in einem Zeitraum",
  start: "Beginn",
  end: "Ende",

  reply: "Antwort",
  message: "Text der Antwort",
  audience: "Wer außerhalb deiner Organisation eine Antwort bekommt",
  audiences: { all: "Alle", contacts: "Nur meine Kontakte", none: "Niemand" },
  ownExternal: "Anderer Text für Absender von außerhalb",
  externalMessage: "Text für Absender von außerhalb",

  problems: {
    timesMissing: "Bitte Tag und Uhrzeit für Beginn und Ende angeben.",
    endBeforeStart: "Das Ende muss nach dem Beginn liegen.",
    endPast: "Das Ende ist schon vorbei.",
    messageMissing: "Bitte einen Text für die Antwort schreiben.",
    externalMissing: "Bitte einen Text für alle anderen schreiben.",
  },

  /** Stand in einem Satz; Zeitpunkte wie aus `planLabel`, etwa „am 4. Januar um 08:00“. */
  status: {
    on: "Deine Abwesenheitsnotiz ist an, bis du sie ausschaltest.",
    onUntil: (end: string) => `Deine Abwesenheitsnotiz ist an. Sie endet ${end}.`,
    planned: (start: string, end: string) =>
      `Deine Abwesenheitsnotiz beginnt ${start} und endet ${end}.`,
    off: "Deine Abwesenheitsnotiz ist aus.",
  },

  turnOff: "Ausschalten",
  change: "Ändern …",
};

export type AutoReplyTexts = TextsLike<typeof autoReply>;

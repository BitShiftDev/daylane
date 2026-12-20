import { TestBed } from "@angular/core/testing";

import { ShortcutService } from "./shortcut-service";

function press(target: EventTarget, key: string, init: KeyboardEventInit = {}): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event;
}

describe("ShortcutService", () => {
  let service: ShortcutService;

  beforeEach(() => {
    service = TestBed.inject(ShortcutService);
  });

  afterEach(() => {
    document.body.replaceChildren();
  });

  it("gibt das Kürzel an den zuletzt angemeldeten Handler", () => {
    const calls: string[] = [];
    service.register({ mailNew: () => void calls.push("alt") });
    service.register({ mailNew: () => void calls.push("neu") });

    const event = press(document, "n");

    expect(calls).toEqual(["neu"]);
    expect(event.defaultPrevented).toBe(true);
  });

  it("fragt ältere Handler, wenn der neueste nicht zuständig ist", () => {
    const calls: string[] = [];
    service.register({ mailDelete: () => void calls.push("alt") });
    service.register({ mailDelete: () => false });

    press(document, "Delete");

    expect(calls).toEqual(["alt"]);
  });

  it("lässt die Taste dem Browser, wenn niemand zuständig ist", () => {
    service.register({ mailSelectAll: () => false });

    expect(press(document, "a", { ctrlKey: true }).defaultPrevented).toBe(false);
  });

  it("wirkt in Eingabefeldern nur mit Strg", () => {
    const calls: string[] = [];
    service.register({ mailNew: () => void calls.push("neu") });
    const input = document.body.appendChild(document.createElement("input"));

    press(input, "n");
    expect(calls).toEqual([]);
    press(input, "n", { ctrlKey: true });
    expect(calls).toEqual(["neu"]);
  });

  it("übergeht Tasten, die ein Feld schon behandelt hat, und Wiederholungen", () => {
    const calls: string[] = [];
    service.register({ mailArchive: () => void calls.push("archiv") });
    const event = new KeyboardEvent("keydown", { key: "e", cancelable: true });
    event.preventDefault();

    service.dispatch(event);
    press(document, "e", { repeat: true });

    expect(calls).toEqual([]);
  });

  it("wiederholt Kürzel zum Blättern beim Gedrückthalten", () => {
    let steps = 0;
    service.register({ mailNext: () => void steps++ });

    press(document, ".", { ctrlKey: true });
    press(document, ".", { ctrlKey: true, repeat: true });

    expect(steps).toBe(2);
  });

  it("lässt bei offener Übersicht nur „?“ durch", () => {
    const calls: string[] = [];
    service.register({
      help: () => void calls.push("hilfe"),
      mailNew: () => void calls.push("neu"),
    });
    service.setHelpOpen(true);

    press(document, "n");
    press(document, "?", { shiftKey: true });

    expect(calls).toEqual(["hilfe"]);
  });

  it("meldet Handler wieder ab", () => {
    const calls: string[] = [];
    const stop = service.register({ mailNew: () => void calls.push("neu") });
    stop();

    press(document, "n");

    expect(calls).toEqual([]);
  });

  it("hört auch auf ein weiteres Dokument wie das eines Mail-iframes", () => {
    const calls: string[] = [];
    service.register({ mailReply: () => void calls.push("antworten") });
    const other = document.implementation.createHTMLDocument("Mail");
    service.listenTo(other);

    press(other.body, "r");

    expect(calls).toEqual(["antworten"]);
  });
});

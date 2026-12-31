import { render, screen } from "@testing-library/angular";
import { mockWindows } from "@tauri-apps/api/mocks";

import { MockCommands } from "../../testing/mock-commands";
import { TitleBar } from "./title-bar";

describe("TitleBar", () => {
  let commands: MockCommands;

  beforeEach(() => {
    commands = new MockCommands()
      .returns("plugin:window|is_maximized", false)
      .returns("plugin:window|minimize", null)
      .returns("plugin:window|toggle_maximize", null)
      .returns("plugin:window|start_dragging", null)
      .returns("plugin:window|close", null);
    mockWindows("main");
  });

  afterEach(() => {
    commands.clear();
    document.querySelectorAll("dialog").forEach((dialog) => dialog.remove());
  });

  async function show() {
    const result = await render(TitleBar);
    await result.fixture.whenStable();
    return result;
  }

  it("minimiert, maximiert und schließt das Fenster", async () => {
    await show();

    screen.getByRole("button", { name: "Minimieren" }).click();
    screen.getByRole("button", { name: "Maximieren" }).click();
    screen.getByRole("button", { name: "Schließen" }).click();

    expect(commands.count("plugin:window|minimize")).toBe(1);
    expect(commands.count("plugin:window|toggle_maximize")).toBe(1);
    expect(commands.count("plugin:window|close")).toBe(1);
  });

  it("bietet im maximierten Fenster das Wiederherstellen an und lässt den Rahmen weg", async () => {
    const { container, fixture } = await show();
    expect(container.querySelector(".frame")).not.toBeNull();

    commands.returns("plugin:window|is_maximized", true);
    await commands.emit("tauri://resize", { width: 1920, height: 1080 });
    await vi.waitFor(async () => {
      await fixture.whenStable();
      expect(screen.getByRole("button", { name: "Wiederherstellen" })).toBeTruthy();
    });
    expect(container.querySelector(".frame")).toBeNull();
  });

  it("nennt den Popups die Höhe nur, solange es die Leiste gibt", async () => {
    const { fixture } = await show();
    expect(document.documentElement.dataset["titleBar"]).toBe("");

    fixture.destroy();
    expect(document.documentElement.dataset["titleBar"]).toBeUndefined();
  });

  it("nimmt einem Textfeld den Fokus nicht", async () => {
    await show();
    const event = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    screen.getByRole("button", { name: "Minimieren" }).dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("zieht das Fenster erst, wenn sich der Zeiger bewegt, und maximiert bei einem Doppelklick", async () => {
    const { container } = await show();
    const bar = container.querySelector(".bar")!;
    const mouse = (type: string, clientX: number, buttons = 1) =>
      bar.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, clientX, buttons }));

    mouse("mousedown", 100);
    mouse("mousemove", 102);
    expect(commands.count("plugin:window|start_dragging")).toBe(0);
    mouse("mousemove", 106);
    mouse("mousemove", 120);
    expect(commands.count("plugin:window|start_dragging")).toBe(1);

    // Losgelassen, bevor sich etwas bewegt hat.
    mouse("mousedown", 100);
    mouse("mousemove", 120, 0);
    mouse("mousemove", 140);
    expect(commands.count("plugin:window|start_dragging")).toBe(1);

    mouse("dblclick", 100);
    expect(commands.count("plugin:window|toggle_maximize")).toBe(1);
  });

  it("zieht das Fenster nicht an den Knöpfen", async () => {
    await show();
    const button = screen.getByRole("button", { name: "Schließen" });
    button.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    button.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, buttons: 1, clientX: 50 }));
    expect(commands.count("plugin:window|start_dragging")).toBe(0);
  });

  describe("hinter einem offenen Dialog", () => {
    /** jsdom kennt keine Maße: Leiste oben über die Breite, „Schließen“ rechts, Dialog in der Mitte. */
    async function showBehindDialog() {
      const { container } = await show();
      const place = (element: Element, x: number, y: number, width: number, height: number) => {
        element.getBoundingClientRect = () => new DOMRect(x, y, width, height);
      };
      place(container.querySelector(".bar")!, 0, 0, 1000, 36);
      place(screen.getByRole("button", { name: "Schließen" }), 960, 4, 34, 28);
      const dialog = document.createElement("dialog");
      document.body.append(dialog);
      place(dialog, 300, 20, 400, 500);
      const clicked = vi.fn();
      dialog.addEventListener("mousedown", clicked);
      dialog.addEventListener("click", clicked);
      const press = (type: string, clientX: number, clientY: number) =>
        dialog.dispatchEvent(
          new MouseEvent(type, { bubbles: true, cancelable: true, clientX, clientY, buttons: 1 }),
        );
      return { press, clicked };
    }

    it("lässt sich das Fenster bewegen, maximieren und schließen", async () => {
      const { press, clicked } = await showBehindDialog();

      press("mousedown", 100, 10);
      press("mousemove", 110, 15);
      expect(commands.count("plugin:window|start_dragging")).toBe(1);
      press("dblclick", 100, 10);
      expect(commands.count("plugin:window|toggle_maximize")).toBe(1);

      press("mousedown", 970, 10);
      press("click", 970, 10);
      expect(commands.count("plugin:window|close")).toBe(1);
      expect(commands.count("plugin:window|start_dragging")).toBe(1);
      expect(clicked).not.toHaveBeenCalled();
    });

    it("bleiben Klicks auf und neben dem Dialog bei ihm", async () => {
      const { press, clicked } = await showBehindDialog();

      press("mousedown", 400, 25);
      press("mousemove", 410, 25);
      press("mousedown", 100, 300);
      press("mousemove", 110, 300);
      expect(clicked).toHaveBeenCalledTimes(2);
      expect(commands.count("plugin:window|start_dragging")).toBe(0);
    });
  });
});

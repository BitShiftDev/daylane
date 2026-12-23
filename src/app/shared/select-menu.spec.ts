import { Component, inject, signal } from "@angular/core";
import { fireEvent, render, screen, within } from "@testing-library/angular";

import { SelectMenus } from "./select-menu";

@Component({
  template: `
    @if (shown()) {
      <label for="folder">Ordner</label>
      <select id="folder" #folder (change)="picked.push(folder.value)">
        <option value="in">Posteingang</option>
        <option value="locked" disabled>Gesperrt</option>
        <optgroup label="Arbeit">
          <option value="news">Newsletter</option>
          <option value="projects">Projekte</option>
        </optgroup>
        @if (more()) {
          <option value="new">Neu dazu</option>
        }
      </select>
    }
    <dialog open><select aria-label="Im Dialog"><option>Eins</option></select></dialog>
    <button type="button">Draußen</button>
  `,
})
class Host {
  readonly menus = inject(SelectMenus);
  readonly shown = signal(true);
  readonly more = signal(false);
  readonly picked: string[] = [];
}

describe("SelectMenus", () => {
  const field = () => screen.getByLabelText<HTMLSelectElement>("Ordner", { selector: "select" });
  const list = () => screen.queryByRole("listbox", { name: "Ordner" });
  const active = () => document.getElementById(field().getAttribute("aria-activedescendant") ?? "");
  const press = (key: string) => fireEvent.keyDown(document.activeElement!, { key });

  it("klappt mit der Maus auf, statt der Liste des Browsers", async () => {
    await render(Host);

    // `false`: Die Vorgabe des Browsers ist abgefangen.
    expect(fireEvent.mouseDown(field())).toBe(false);

    expect(list()).not.toBeNull();
    expect(field().getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(field());
    expect(active()?.textContent).toContain("Posteingang");
    expect(screen.getByRole("option", { name: "Projekte, Arbeit" })).toBeTruthy();
    expect(screen.getAllByText("Arbeit")).toHaveLength(1);
  });

  it("übernimmt den angeklickten Eintrag und meldet ihn einmal", async () => {
    const { fixture } = await render(Host);
    fireEvent.mouseDown(field());

    fireEvent.click(screen.getByRole("option", { name: "Projekte, Arbeit" }));

    expect(field().value).toBe("projects");
    expect(fixture.componentInstance.picked).toEqual(["projects"]);
    expect(list()).toBeNull();
    expect(field().hasAttribute("aria-expanded")).toBe(false);
  });

  it("meldet nichts, wenn die Wahl dieselbe bleibt oder der Eintrag gesperrt ist", async () => {
    const { fixture } = await render(Host);
    fireEvent.mouseDown(field());

    fireEvent.click(list()!.querySelector('[aria-disabled="true"]')!);
    expect(list()).not.toBeNull();
    fireEvent.click(list()!.querySelector('[aria-selected="true"]')!);

    expect(list()).toBeNull();
    expect(fixture.componentInstance.picked).toEqual([]);
  });

  it("geht mit den Pfeiltasten über gesperrte Einträge hinweg", async () => {
    const { fixture } = await render(Host);
    field().focus();

    press("ArrowDown");
    press("ArrowDown");
    expect(active()?.textContent).toContain("Newsletter");
    press("End");
    expect(active()?.textContent).toContain("Projekte");
    press("ArrowDown");
    expect(active()?.textContent).toContain("Projekte");
    press("Enter");

    expect(fixture.componentInstance.picked).toEqual(["projects"]);
  });

  it("springt zum getippten Wort", async () => {
    await render(Host);
    field().focus();
    press("Enter");

    press("p");
    expect(active()?.textContent).toContain("Projekte");
    press("o");
    expect(active()?.textContent).toContain("Posteingang");
  });

  it("schließt mit Escape, ohne dass die Taste weiterläuft", async () => {
    const { fixture } = await render(Host);
    const outside = vi.fn();
    document.addEventListener("keydown", outside);
    field().focus();
    press(" ");
    press("ArrowDown");
    expect(list()).not.toBeNull();

    press("Escape");

    document.removeEventListener("keydown", outside);
    expect(list()).toBeNull();
    expect(outside).not.toHaveBeenCalled();
    expect(fixture.componentInstance.picked).toEqual([]);
    expect(field().value).toBe("in");
  });

  it("schließt bei einem Klick daneben und beim zweiten Klick auf das Feld", async () => {
    await render(Host);

    fireEvent.mouseDown(field());
    expect(list()).not.toBeNull();
    fireEvent.mouseDown(screen.getByRole("button", { name: "Draußen" }));
    expect(list()).toBeNull();

    fireEvent.mouseDown(field());
    expect(list()).not.toBeNull();
    fireEvent.mouseDown(field());
    expect(list()).toBeNull();
  });

  it("nimmt neue Einträge auf und schließt, wenn das Feld verschwindet", async () => {
    const { fixture } = await render(Host);
    fireEvent.mouseDown(field());

    fixture.componentInstance.more.set(true);
    await vi.waitFor(() => expect(within(list()!).getByRole("option", { name: "Neu dazu" })).toBeTruthy());

    expect(list()).not.toBeNull();
    fixture.componentInstance.shown.set(false);
    await vi.waitFor(() => expect(list()).toBeNull());
  });

  it("hängt die Liste in den Dialog, in dem das Feld steht", async () => {
    await render(Host);
    const inside = screen.getByLabelText("Im Dialog");

    fireEvent.mouseDown(inside);

    expect(inside.closest("dialog")!.querySelector('[role="listbox"]')).not.toBeNull();
  });
});

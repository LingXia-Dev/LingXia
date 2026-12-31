import { expect, type Fixture, type Locator } from '@lingxia/test';
import { type Drawing, type DrawingElement, parseDrawing, serializeDrawing, sketch } from '@liulidesign/huaping/schema';

export type Point = readonly [number, number];
type Elements = readonly DrawingElement[];

let made = 0;

/** Whether a finger draws, at any width: nothing hovers, and there is no hardware keyboard. */
export const isTouch = (t: Fixture) => t.app.logic.eval(({ lx }) => !/mac|windows/i.test(String(lx.host.info.os)));
/** Whether the app has a phone's width, where the tools are at the foot. */
export const isPhone = async (t: Fixture) => (await t.app.view.viewport()).width < 600;

/**
 * Whether the app may read the clipboard, which takes what was on it: HarmonyOS lets one without a permission of its own
 * only see what kind of thing is there.
 */
export const canReadClipboard = (t: Fixture) => t.app.logic.eval(async ({ lx }) => {
  await lx.clipboard.writeText('e2e');
  return lx.clipboard.readText().then(() => true, (error: { code?: string }) => { if (error.code === 'E_PERMISSION_DENIED') return false; throw error; });
});

/** A touch screen with room for a tool bar of its own. */
export const isTablet = async (t: Fixture) => (await isTouch(t)) && !(await isPhone(t));

type StyleGroup = 'arrange' | 'shape' | 'color' | 'fill' | 'line' | 'arrow' | 'text';

/** A drawing in a file on the device, opened from the home page and drawn on as a person does. */
export interface Board {
  readonly surface: Locator;
  readonly name: string;
  part(id: string): Locator;
  /** What the file on the device holds now. */
  file(): Promise<string>;
  /** Waits until all that was done is in the file: what the file does not have then was not done. */
  saved(): Promise<void>;
  /** Waits until the elements in the file are as `check` wants them, and gives them. */
  until(check: (elements: Elements) => boolean, why: string): Promise<Elements>;
  /** Writes the file from outside, as another app would. */
  write(drawing: Drawing): Promise<void>;
  /** Deletes the file from outside. */
  remove(): Promise<void>;
  /** What another file on the device holds. */
  read(path: string): Promise<Elements>;
  /** Back to the boards, and in again by the list of files. */
  openAgain(): Promise<void>;
  leave(): Promise<void>;
  tool(name: string): Promise<void>;
  /** From one place on the drawing to another; both in its own coordinates. */
  drag(from: Point, to: Point): Promise<void>;
  /** Moves what is at `from`: on a phone, where a finger alone moves the paper, it is picked first. */
  move(from: Point, to: Point): Promise<void>;
  tap(at: Point): Promise<void>;
  /** Opens the words of what is there. */
  doubleTap(at: Point): Promise<void>;
  /** Where a point of the drawing is on the page. */
  onPage(at: Point): Promise<Point>;
  /** An entry of the menu of what is selected; `within` names the menus it is behind. */
  menu(entry: string, ...within: string[]): Promise<void>;
  /** The menu of the board itself, opened at an empty place; with the mouse that is the middle of the board. */
  boardMenu(at: Point, entry: string, ...within: string[]): Promise<void>;
  /** Holds a pointer down there, a finger's or the mouse's. */
  hold(at: Point): ReturnType<Fixture['app']['view']['touch']>;
  undo(): Promise<void>;
  redo(): Promise<void>;
  /** The words being typed. */
  readonly words: Locator;
  /** Ends typing as a person does: Done on a phone, Escape on a desktop. */
  endWords(): Promise<void>;
  /** Asks for a color of the drawing, which the next press gives. */
  takeColor(name: 'stroke' | 'fill'): Promise<void>;
  /** Sets something in the style panel, wherever this width has it. */
  style(id: string): Promise<void>;
  styleNamed(name: string): Promise<void>;
  /** A choice in one row of the panel, both by their names. */
  choose(group: StyleGroup, row: string, name: string): Promise<void>;
  /** Anything else in the panel, while its group is open. */
  inStyle(group: StyleGroup, press: () => Promise<void>): Promise<void>;
  /** An entry of the menu of the board, by its button for fingers, by a right press at an empty place on a desktop; `within` names the menus it is behind. */
  boardAction(entry: string, at: Point, ...within: string[]): Promise<void>;
  /** Whether the grid shows, which is remembered from board to board. */
  setGrid(isOn: boolean): Promise<void>;
  key(...keys: string[]): Promise<void>;
  /** A letter or digit typed while the board has the keyboard. */
  letter(letter: string): Promise<void>;
}

/** Two shapes joined by an arrow, with room around them. */
export const pair = () =>
  sketch()
    .shape('one', 'rectangle', [0, 0, 180, 100], { text: '甲' })
    .shape('two', 'rectangle', [360, 0, 180, 100], { text: '乙' })
    .arrow('join', 'one', 'two')
    .drawing();

/** Only shapes that far apart that nothing done to one touches another. */
export const three = () =>
  sketch()
    .shape('a', 'rectangle', [0, 0, 120, 80])
    .shape('b', 'ellipse', [200, 60, 120, 80])
    .shape('c', 'diamond', [420, 160, 120, 80])
    .drawing();

/** Whether two numbers of a drawing are the same but for what counting in fractions leaves. */
export const isNear = (a: number, b: number, by = 0.01) => Math.abs(a - b) < by;

export const byId = (elements: Elements, id: string) => {
  const found = elements.find(element => element.id === id);
  if (!found) throw new Error(`"${id}" is not there: ${elements.map(element => element.id).join()}`);
  return found;
};

/** Waits until the page stands still. A caret blinks every half second, also one nobody sees, and does not count. */
export const still = (t: Fixture) => t.app.view.settled({ quietMs: 250 });

/** However many lines the buttons of a notice take, they stand on its card. */
export async function expectOnCard(t: Fixture, notice: string, buttons: readonly string[]): Promise<void> {
  const box = (id: string) => t.app.view.testId(`board-${id}`).boundingBox();
  const card = await box(notice);
  for (const button of buttons) {
    const { y, height } = await box(button);
    expect(y + height, button).toBeLessThanOrEqual(card.y + card.height);
  }
}

/** Ids as a test can name them: what was drawn in it has an id of its own making. */
export const idsOf = (elements: readonly { id: string }[]) => elements.map(({ id }) => (['a', 'b', 'c', 'theirs'].includes(id) ? id : 'own'));

/** Takes a test's file away, and the app's hold on it. */
export async function dropFile(t: Fixture, name: string): Promise<void> {
  await t.app.logic.eval(async ({ lx }, file) => {
    for (const handle of await lx.fs.handles()) if (handle.name === file) await handle.forget();
    const at = `lx://userdata/${file}` as const;
    if (await lx.fs.exists(at)) await lx.fs.remove(at);
  }, name);
}

export async function openBoard(t: Fixture, drawing: Drawing = sketch().drawing()): Promise<Board> {
  const name = `e2e-${Date.now().toString(36)}-${made++}.excalidraw`;
  const path = `lx://userdata/${name}`;
  await write(t, path, serializeDrawing(drawing));
  t.defer(() => dropFile(t, name));
  await t.app.nav.reset({ page: 'home' });
  await t.app.system.answer('pick.file.readwrite', { files: [`${(await t.app.info()).dataDir.replace(/[\\/]+$/, '')}/${name}`] });
  await t.app.view.testId('open-file').click();
  await ready(t);
  return boardOf(t, path, name);
}

/** One of the app's own boards. */
export async function openOwn(t: Fixture, board: string, mode: 'edit' | 'read' = 'edit'): Promise<void> {
  await t.app.nav.reset({ page: 'board', params: { board, mode } });
  await ready(t, mode);
}

const write = (t: Fixture, path: string, text: string) => t.app.logic.eval(({ lx }, at, body) => lx.fs.write(at as 'lx://userdata/a', body), path, text);
const ready = async (t: Fixture, mode: 'edit' | 'read' = 'edit') => {
  await expect(t.app.view.testId(mode === 'edit' ? 'board-surface' : 'board')).toBeVisible({ timeout: 20_000 });
  await expect(t.app.view.testId('saved')).toBeVisible();
  await still(t);
};

const GROUPS: Readonly<Record<string, string>> = { rectangle: 'shapes', diamond: 'shapes', ellipse: 'shapes', arrow: 'lines', line: 'lines', stickynote: 'more', frame: 'more', hand: 'more', laser: 'more', image: 'more', keep: 'more' };

function boardOf(t: Fixture, path: string, name: string): Board {
  const { view } = t.app;
  const part = (id: string) => view.testId(`board-${id}`);
  const surface = part('surface');
  const file = () => t.app.logic.eval(({ lx }, at) => lx.fs.file(at as 'lx://userdata/a').text(), path);
  const alive = async () => parseDrawing(await file()).drawing!.elements.filter(({ isDeleted }) => !isDeleted);
  const input = async () => ((await isTouch(t)) ? ('touch' as const) : ('mouse' as const));
  /** The place and scale of the drawing on the board, from what is on it; an empty board shows 0,0 in its corner at 100%. */
  const onSurface = async ([x, y]: Point): Promise<Point> => {
    const board = await surface.boundingBox();
    for (const { id, type, ...box } of await alive()) {
      if (!['rectangle', 'ellipse', 'diamond', 'stickynote'].includes(type) || box.angle || !(await part(id).count())) continue;
      const shown = await part(id).boundingBox();
      const zoom = shown.width / box.width;
      return [shown.x - board.x + (x - box.x) * zoom, shown.y - board.y + (y - box.y) * zoom];
    }
    return [x, y];
  };
  const open = async (id: string) => {
    if (await isPhone(t)) {
      const group = GROUPS[id];
      if (group) await part(`tool-${group}`).click();
    } else if ((id === 'keep' || !(await part(`tool-${id}`).count())) && (await isTouch(t))) await part('tool-more').click();
    await part(`tool-${id}`).click();
  };
  /** Opens the style panel where a button stands for it. Tells whether it did. */
  const openPanel = async (group: StyleGroup): Promise<boolean> => {
    const button = (await isPhone(t)) ? part('style') : part(`style-panel-${group}`);
    // What was just picked brings one of the two.
    await expect.poll(async () => (await part('style-panel').count()) + (await button.count())).toBeGreaterThan(0);
    if (await part('style-panel').count()) return false;
    await button.click();
    return true;
  };
  /** Presses something of the style panel: beside a wide board, behind a button of the rail on a narrower one, behind one button on a phone. */
  const styling = async (group: StyleGroup, press: () => Promise<void>) => {
    const isBehind = await openPanel(group);
    await press();
    // A palette over the panel goes first.
    for (let i = 0; isBehind && i < 3 && (await part('style-panel').count()); i++) await part('style-panel').press('Escape').catch(() => {});
  };
  const onPage = async (at: Point): Promise<Point> => {
    const [board, [x, y]] = [await surface.boundingBox(), await onSurface(at)];
    return [board.x + x, board.y + y];
  };
  /** Opens the menu of the board there, and gives what puts the paper back where it was. */
  const openMenu = async (at: Point): Promise<() => Promise<void>> => {
    const where = await onPage(at);
    if (await isTouch(t)) {
      const finger = await view.touch(where);
      await view.getByRole('menuitem').first().waitFor();
      await finger.up();
    } else {
      // A right press lands in the middle of the board: the paper goes there first.
      const [board, [x, y]] = [await surface.boundingBox(), await onSurface(at)];
      const [deltaX, deltaY] = [Math.round(x - board.width / 2), Math.round(y - board.height / 2)];
      const isMoved = (await alive()).length > 0 && Math.hypot(deltaX, deltaY) > 4;
      const slide = async (by: 1 | -1) => {
        await view.wheel(surface, { deltaX: by * deltaX, deltaY: by * deltaY, input: 'trackpad' });
        await still(t);
      };
      if (isMoved) await slide(1);
      await surface.hover();
      await surface.click({ button: 'right' });
      if (isMoved) return () => slide(-1);
    }
    return async () => {};
  };
  const go = async (entry: string, within: readonly string[]) => {
    for (const label of within) await view.getByRole('menuitem', { name: label }).click();
    const row = part(`menu-${entry}`);
    await row.click();
    // A menu of choices stays for another try, and the one it is in under it.
    for (let i = 0; i < 3 && within.length && (await view.getByRole('menuitem').count()); i++) await view.getByRole('menuitem').first().press('Escape').catch(() => {});
  };
  return {
    surface,
    name,
    part,
    file,
    async saved() {
      await still(t);
      await expect(view.testId('saved')).toHaveText('已保存');
    },
    async until(check, why) {
      let last: Elements = [];
      await expect.poll(async () => check((last = await alive())), { timeout: 12_000, message: why }).toBe(true);
      return last;
    },
    write: drawing => write(t, path, serializeDrawing(drawing)),
    remove: () => t.app.logic.eval(({ lx }, at) => lx.fs.remove(at as 'lx://userdata/a'), path),
    read: async from => parseDrawing(await t.app.logic.eval(({ lx }, at) => lx.fs.file(at as 'lx://userdata/a').text(), from)).drawing!.elements.filter(({ isDeleted }) => !isDeleted),
    async leave() {
      await view.testId('back').click();
      await expect(view.testId('open-file')).toBeVisible();
    },
    async openAgain() {
      if (await view.testId('back').count()) await this.leave();
      await view.testId(`recent-${name}`).click();
      await ready(t);
    },
    tool: open,
    async drag(from, to) {
      await view.scrub(surface, { from: await onSurface(from), to: await onSurface(to), input: await input() });
    },
    async move(from, to) {
      if (await isPhone(t)) {
        await this.tap(from);
        await expect(part('selection')).toBeInViewport();
      }
      await this.drag(from, to);
    },
    onPage,
    async tap(at) {
      await view.tap(await this.onPage(at), { input: await input() });
    },
    async doubleTap(at) {
      const [where, by] = [await this.onPage(at), { input: await input() }];
      await view.tap(where, by);
      await view.tap(where, by);
    },
    async menu(entry, ...within) {
      // The bar goes to what was just picked; pressed where it was, the paper would be.
      await still(t);
      await part('selection-more').click();
      for (const label of within) await view.getByRole('menuitem', { name: label }).click();
      await part(`selection-${entry}`).click();
    },
    async boardMenu(at, entry, ...within) {
      const back = await openMenu(at);
      await go(entry, within);
      // A window or an entry that moves the paper itself has the last word.
      if (!['fit', 'commands', 'find', 'openShelf', 'savePicture'].includes(entry)) await back();
    },
    async hold(at) { return view.touch(await this.onPage(at), { input: await input() }); },
    undo: () => part('undo').click(),
    redo: () => part('redo').click(),
    words: part('text'),
    async endWords() {
      if (await isTouch(t)) await part('done').click();
      else await part('text').press('Escape');
      await expect(part('text')).toHaveCount(0);
    },
    async takeColor(name) {
      const group = name === 'fill' ? 'fill' : 'color';
      await openPanel(group);
      await part(`style-panel-${name}-more`).click();
      await part(`style-panel-${name}-take`).click();
      await expect(part('style-panel')).toHaveCount(0);
    },
    style: id => styling(id.startsWith('fill') ? 'fill' : 'color', () => part(`style-panel-${id}`).click()),
    async choose(group, row, name) {
      await styling(group, async () => {
        const choice = view.getByRole('radiogroup', { name: row }).getByRole('radio', { name });
        if (!(await choice.count())) await part('style-panel-more').click();
        await choice.click();
      });
    },
    inStyle: styling,
    async boardAction(entry, at, ...within) {
      if (!(await isTouch(t))) return this.boardMenu(at, entry, ...within);
      // The bar comes down with a keyboard that goes away.
      await still(t);
      await part('tool-more').click();
      await go(entry, within);
    },
    async setGrid(isOn) {
      let back = async () => {};
      if (await isTouch(t)) await part('tool-more').click();
      else back = await openMenu([60, -80]);
      const row = part('menu-grid');
      if (((await row.getAttribute('aria-checked')) === 'true') === isOn) await row.press('Escape');
      else await row.click();
      await still(t);
      await back();
    },
    styleNamed: name => styling('line', () => view.getByRole('radio', { name }).first().click()),
    async key(...keys) {
      for (const key of keys) await part('keys').press(key);
    },
    // The field the letters go to never keeps one, which `type` reports as refused.
    letter: letter => part('keys').type(letter).catch((error: Error) => { if (!/E_EDIT_REFUSED/.test(error.message)) throw error; }),
  };
}

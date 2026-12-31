import { expect, type Fixture, test } from '@lingxia/test';
import { byId, dropFile, isNear, isPhone, isTouch, openBoard, pair, type Point, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const dirOf = async (t: Fixture) => (await t.app.info()).dataDir.replace(/[\\/]+$/, '');
const textOf = (t: Fixture, name: string) => t.app.logic.eval(async ({ lx }, at) => ((await lx.fs.exists(at as 'lx://userdata/a')) ? lx.fs.file(at as 'lx://userdata/a').text() : ''), `lx://userdata/${name}`);

test('what is picked is saved as an SVG and as a drawing, and the window comes back as it was left', async t => {
  const board = await openBoard(t, three());
  const save = async (name: string, kind: string) => {
    await t.app.system.answer('pick.saveFile', { files: [`${await dirOf(t)}/${name}`] });
    t.defer(() => dropFile(t, name));
    await board.tap([60, 40]);
    await board.menu('savePicture');
    await expect(board.part('export-preview')).toBeVisible();
    await t.app.view.getByRole('radio', { name: kind }).click();
    await board.part('export-save').click();
    await expect.poll(async () => (await textOf(t, name)).length, { timeout: 15_000 }).toBeGreaterThan(100);
    return textOf(t, name);
  };
  expect((await save('part.svg', 'SVG')).slice(0, 4)).toBe('<svg');
  await board.menu('savePicture');
  await expect(board.part('export-scale')).toHaveCount(0);
  await board.part('export').press('Escape');
  const { type, elements } = JSON.parse(await save('part.excalidraw', '可编辑文件'));
  expect([type, elements.map(({ id }: { id: string }) => id)]).toEqual(['excalidraw', ['a']]);
});

test('a drawing kept in My shapes is put on another board, and one removed comes back', async t => {
  const board = await openBoard(t, pair());
  await board.tap([20, 20]);
  await board.menu('keepShape');
  const first = board.part('my-shapes-shape-1');
  await expect(first).toBeVisible();
  const other = await openBoard(t, three());
  const shelf = async (at: Point) => ((await other.part('tool-my-shapes').count()) ? other.part('tool-my-shapes').click() : other.boardAction('openShelf', at));
  await shelf([60, 200]);
  const cells = t.app.view.testId('board-my-shapes').getByRole('listitem');
  const count = await cells.count();
  await first.click();
  const all = await other.until(elements => elements.length === 5, 'the shape and its words are there');
  expect(all.some(element => element.type === 'text' && element.text === '甲')).toBe(true);
  // The shape is in the middle of what was in sight.
  await shelf([300, -120]);
  await other.part('my-shapes-tidy').click();
  await first.click();
  await expect(cells).toHaveCount(count - 1);
  await other.part('my-shapes-restore').click();
  await expect(cells).toHaveCount(count);
  await first.click();
  await expect(cells).toHaveCount(count - 1);
});

test('My shapes go to a file, and come back from it without a second copy of any', async t => {
  const board = await openBoard(t, pair());
  await board.tap([20, 20]);
  await board.menu('keepShape');
  const cells = t.app.view.testId('board-my-shapes').getByRole('listitem');
  await expect(board.part('my-shapes-shape-1')).toBeVisible();
  const count = await cells.count();
  const [name, path] = ['my-shapes.excalidrawlib', `${await dirOf(t)}/my-shapes.excalidrawlib`];
  t.defer(() => dropFile(t, name));
  await t.app.system.answer('pick.saveFile', { files: [path] });
  await board.part('my-shapes-save').click();
  await expect.poll(async () => (await textOf(t, name)).length).toBeGreaterThan(100);
  expect(JSON.parse(await textOf(t, name)).libraryItems).toHaveLength(count);
  const read = async () => {
    await t.app.system.answer('pick.file', { files: [path] });
    await board.part('my-shapes-open').click();
  };
  await board.part('my-shapes-tidy').click();
  await board.part('my-shapes-shape-1').click();
  await expect(cells).toHaveCount(count - 1);
  await read();
  await expect(cells).toHaveCount(count);
  await read();
  await still(t);
  await expect(cells).toHaveCount(count);
  await board.part('my-shapes-shape-1').click();
  await expect(cells).toHaveCount(count - 1);
});

test('the style brush gives a look to what is pressed until it is put away', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.style('stroke-red');
  await board.until(elements => byId(elements, 'a').strokeColor === '#e03131', 'one is red');
  if (await isPhone(t)) await board.menu('brush');
  else await board.part('selection-brush').click();
  // Dragged, it moves the paper and paints nothing.
  await board.drag([260, 100], [290, 120]);
  await board.saved();
  expect(byId(await board.until(() => true, ''), 'b').strokeColor).toBe('#1e1e1e');
  await board.tap([260, 100]);
  await board.until(elements => byId(elements, 'b').strokeColor === '#e03131', 'so is the other');
  await board.tap([250, 230]);
  await board.tap([480, 200]);
  await expect(board.part('selection')).toBeVisible();
  await board.saved();
  expect(byId(await board.until(() => true, ''), 'c').strokeColor).toBe('#1e1e1e');
});

test('a size and an angle are typed', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.inStyle('arrange', async () => {
    if (!(await board.part('style-panel-width').count())) await board.part('style-panel-more').click();
    for (const [name, value] of [['width', '240'], ['angle', '90']] as const) {
      const field = board.part(`style-panel-${name}`);
      await field.scrollIntoView();
      await field.fill(value);
      await field.press('Enter');
    }
  });
  const { width, angle } = byId(await board.until(elements => byId(elements, 'a').angle > 0, 'it is turned'), 'a');
  expect(width).toBe(240);
  expect(Math.abs(angle - Math.PI / 2)).toBeLessThan(0.001);
  // What was not finished with Enter is for this shape too, whatever is pressed next.
  await board.inStyle('arrange', async () => {
    const field = board.part('style-panel-height');
    await field.scrollIntoView();
    await field.fill('100');
    if (!(await isTouch(t))) await board.tap([480, 200]);
  });
  const all = await board.until(elements => byId(elements, 'a').height === 100, 'its height too');
  expect(byId(all, 'c').height).toBe(80);
});

test('a size that is typed on a touch screen stays in sight above the keyboard', async t => {
  if (!(await isTouch(t))) t.skip('needs a keyboard on the screen');
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  await board.inStyle('arrange', async () => {
    if (!(await board.part('style-panel-width').count())) await board.part('style-panel-more').click();
    const field = board.part('style-panel-width');
    await field.scrollIntoView();
    const { height } = await t.app.view.viewport();
    await t.app.view.tap(field);
    await expect(field).toBeFocused();
    await still(t);
    await expect(field).toBeInViewport();
    // All of it is above what the keyboard leaves of the board.
    const [box, tools] = [await field.boundingBox(), await board.surface.boundingBox()];
    expect(box.y + box.height).toBeLessThanOrEqual(Math.min(height, tools.y + tools.height));
    await field.fill('300');
    await field.press('Enter');
  });
  await board.until(elements => byId(elements, 'a').width === 300, 'it is as wide as was typed');
});

test('a width typed for several scales them together, and one undo takes it back', async t => {
  const board = await openBoard(t, three());
  await board.boardAction('selectAll', [60, 230]);
  await board.inStyle('arrange', async () => {
    if (!(await board.part('style-panel-width').count())) await board.part('style-panel-more').click();
    const field = board.part('style-panel-width');
    await field.scrollIntoView();
    await field.fill('1080');
    await field.press('Enter');
  });
  const all = await board.until(elements => isNear(byId(elements, 'c').width, 240), 'twice as large');
  for (const [id, box] of [['a', [0, 0, 240, 160]], ['b', [400, 120, 240, 160]], ['c', [840, 320, 240, 160]]] as const) {
    const { x, y, width, height } = byId(all, id);
    expect([x, y, width, height].every((value, at) => isNear(value, box[at], 0.1))).toBe(true);
  }
  await board.undo();
  await board.until(elements => isNear(byId(elements, 'c').width, 120), 'as they were');
});

test('a tap of two fingers takes back the last step, and a pinch does not', async t => {
  const board = await openBoard(t, three());
  if (!(await isTouch(t))) t.skip('needs fingers');
  await board.tap([60, 40]);
  await board.part('selection-delete').click();
  await board.until(elements => elements.length === 2, 'it is gone');
  await t.app.view.pinch(board.surface, { scale: 1.3, durationMs: 200 });
  await board.saved();
  expect(await board.until(() => true, '')).toHaveLength(2);
  // In one call, so that the device keeps the time of it, and moved a little: of fingers that keep still no page hears.
  await t.app.view.pinch(board.surface, { scale: 1.01, panX: 10, durationMs: 120 });
  await board.until(elements => elements.length === 3, 'it is back');
});

test('a stroke whose end is held becomes the shape it was meant to be, and one undo gives back the stroke', async t => {
  const board = await openBoard(t, three());
  await board.tool('pen');
  const points = Array.from({ length: 41 }, (_, i): Point => [90 + 70 * Math.cos((i / 40) * 2 * Math.PI), 230 + 45 * Math.sin((i / 40) * 2 * Math.PI)]);
  const finger = await board.hold(points[0]);
  for (const point of points.slice(1)) await finger.moveTo(await board.onPage(point), { durationMs: 16, steps: 1 });
  await finger.hold(900);
  await finger.up();
  const [made] = (await board.until(elements => elements.length === 4 && elements.some(({ type, id }) => type === 'ellipse' && id !== 'b'), 'an ellipse')).filter(({ type, id }) => type === 'ellipse' && id !== 'b');
  expect(Math.abs(made.width - 140)).toBeLessThan(16);
  await board.undo();
  await board.until(elements => elements.length === 4 && elements.some(({ type }) => type === 'freedraw'), 'the stroke');
});

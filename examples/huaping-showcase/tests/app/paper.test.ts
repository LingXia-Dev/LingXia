import { expect, test } from '@lingxia/test';
import { byId, canReadClipboard, isNear, openBoard, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('the paper takes another color, which the file keeps', async t => {
  const board = await openBoard(t, three());
  await board.boardAction('paper-cream', [60, 200], '画纸颜色');
  await expect.poll(async () => JSON.parse(await board.file()).appState?.viewBackgroundColor, { timeout: 8_000 }).toBe('#fffce8');
  await board.undo();
  await expect.poll(async () => JSON.parse(await board.file()).appState?.viewBackgroundColor ?? '#ffffff', { timeout: 8_000 }).toBe('#ffffff');
  expect(await board.until(() => true, '')).toHaveLength(3);
});

test('all is selected by the menu, and is moved as one', async t => {
  const board = await openBoard(t, three());
  await board.boardAction('selectAll', [60, 200]);
  await expect(board.part('selection')).toContainText('3');
  await board.drag([60, 40], [60, 70]);
  const moved = await board.until(elements => byId(elements, 'a').y > 15, 'it moved');
  const by = byId(moved, 'a').y;
  expect(Math.abs(byId(moved, 'b').y - 60 - by)).toBeLessThan(0.01);
  expect(Math.abs(byId(moved, 'c').y - 160 - by)).toBeLessThan(0.01);
});

test('words and a picture of what is selected are copied for another app', async t => {
  const board = await openBoard(t, pair());
  const clip = () => t.app.logic.eval(async ({ lx }) => {
    const read = await lx.clipboard.readText();
    return read.status === 'ok' ? (read.text ?? '') : '';
  });
  // Where the app may not read it, all there is to see is that nothing went wrong.
  const canRead = await canReadClipboard(t);
  await board.tap([20, 20]);
  await board.menu('copyWords');
  if (canRead) await expect.poll(clip, { timeout: 5_000 }).toBe('甲');
  await board.menu('savePicture');
  await t.app.view.getByRole('radio', { name: 'SVG' }).click();
  await board.part('export-copy').click();
  await expect(board.part('export')).toHaveCount(0);
  if (canRead) {
    await expect.poll(async () => (await clip()).slice(0, 4), { timeout: 5_000 }).toBe('<svg');
    expect(await clip()).toContain('甲');
  }
  await still(t);
  await expect(board.part('problem')).toHaveCount(0);
});

test('the buttons zoom in steps, and the number goes to full size', async t => {
  const board = await openBoard(t, three());
  const level = board.part('zoom-level');
  const step = (name: string) => board.part('zoom').getByRole('button', { name });
  if (!(await step('放大').count())) t.skip('two fingers do it at this width');
  const read = async () => Number((await level.textContent())?.replace(/\D/g, ''));
  const before = await read();
  await step('放大').click();
  await expect.poll(read, { timeout: 5_000 }).toBeGreaterThan(before);
  await step('缩小').click();
  await step('缩小').click();
  await expect.poll(read, { timeout: 5_000 }).toBeLessThan(before);
  await level.click();
  await expect.poll(read, { timeout: 5_000 }).toBe(100);
});

test('anything the board can do is found by its name', async t => {
  const board = await openBoard(t, three());
  const find = async (words: string) => {
    await board.boardAction('commands', [60, 230]);
    await board.part('commands-search').fill(words);
    await board.part('commands-search').press('Enter');
    await expect(board.part('commands')).toHaveCount(0);
  };
  await find('全选');
  await expect(board.part('selection')).toContainText('3');
  await find('米黄');
  await expect.poll(async () => JSON.parse(await board.file()).appState.viewBackgroundColor, { timeout: 8_000 }).toBe('#fffce8');
});

test('with the grid a new shape and one that is moved stand on its lines, and the file does not change for it', async t => {
  const board = await openBoard(t, three());
  const file = await board.file();
  t.defer(() => board.setGrid(false));
  await board.setGrid(false);
  await board.setGrid(true);
  await board.saved();
  expect(await board.file()).toBe(file);
  const isOn = (...numbers: number[]) => numbers.every(number => isNear(number / 20, Math.round(number / 20)));
  // From inside once it is picked: a phone has a handle in the middle of its edge.
  await board.tap([60, 0]);
  await expect(board.part('selection')).toBeInViewport();
  await board.drag([60, 40], [83, 47]);
  const { x, y } = byId(await board.until(elements => byId(elements, 'a').x > 1, 'it moved'), 'a');
  expect([x, y, isOn(x, y)]).toEqual([20, 0, true]);
  await board.tool('rectangle');
  await board.drag([33, 187], [128, 246]);
  const made = (await board.until(elements => elements.length === 4, 'the new one'))[3];
  expect(isOn(made.x, made.y, made.width, made.height)).toBe(true);
});

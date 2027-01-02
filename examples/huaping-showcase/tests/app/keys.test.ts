import { expect, test } from '@lingxia/test';
import type { DrawingElement } from '@liulidesign/huaping/schema';
import { byId, isPhone, isTouch, openBoard, pair, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('a letter or a digit takes a tool, and Escape lets go of it', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  if (await isPhone(t)) t.skip('needs a window with every tool in sight');
  const board = await openBoard(t, three());
  for (const [key, tool] of [['r', 'rectangle'], ['d', 'diamond'], ['o', 'ellipse'], ['a', 'arrow'], ['l', 'line'], ['p', 'pen'], ['t', 'text'], ['e', 'eraser'], ['v', 'select'], ['2', 'rectangle']] as const) {
    await board.letter(key);
    await expect(board.part(`tool-${tool}`)).toHaveAttribute('aria-pressed', 'true');
  }
  await board.key('Escape');
  await expect(board.part('tool-select')).toHaveAttribute('aria-pressed', 'true');
});

test('arrow keys nudge, with Shift further, and a run of them is one step to undo', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.key('ArrowRight', 'ArrowRight', 'Shift+ArrowDown');
  const moved = byId(await board.until(elements => byId(elements, 'a').y !== 0, 'it moved'), 'a');
  expect([moved.x, moved.y]).toEqual([2, 10]);
  await board.key('Mod+Z');
  await board.until(elements => byId(elements, 'a').x === 0 && byId(elements, 'a').y === 0, 'one undo takes all three back');
  await board.key('Mod+Shift+Z');
  await board.until(elements => byId(elements, 'a').x === 2, 'and one redo brings them again');
});

test('arrow keys that end where they began leave no step: undo takes back the move before', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  // By the outline, clear of the handles. It is picked on the way: a tap before would make two.
  await board.move([30, 0], [41.3, 53.7]);
  const { x } = byId(await board.until(elements => byId(elements, 'a').y !== 0, 'it was moved'), 'a');
  expect(x).not.toBe(0);
  // In one go: after a rest they would be steps of their own.
  await board.key('ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'ArrowLeft');
  await board.saved();
  await board.until(elements => byId(elements, 'a').x === x, 'it is back, to the last digit');
  await board.key('Mod+Z');
  await board.until(elements => byId(elements, 'a').x === 0, 'one undo takes the move back');
  await expect(board.part('undo')).toBeDisabled();
});

test('a flow is written without the mouse: Tab goes on, or makes the next step', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, pair());
  await board.tap([20, 20]);
  await expect(board.part('selection')).toBeInViewport();
  await board.key('Tab', 'Tab');
  await expect(board.words).toBeFocused();
  await board.words.type('丙');
  await board.words.press('Tab');
  await expect(board.words).toHaveValue('');
  await board.words.type('丁');
  await board.endWords();
  const all = await board.until(elements => elements.filter(({ type }) => type === 'rectangle').length === 4, 'two more steps are there');
  expect(all.filter(({ type }) => type === 'arrow')).toHaveLength(3);
  expect(all.flatMap(element => ('originalText' in element ? [element.originalText] : [])).sort()).toEqual(['丁', '丙', '乙', '甲']);
});

test('group, duplicate, lock, select all and delete by key', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.key('Mod+A', 'Mod+G');
  await board.until(elements => elements.every(({ groupIds }) => groupIds.length === 1), 'all are one group');
  await board.key('Mod+Shift+G');
  await board.until(elements => elements.every(({ groupIds }) => !groupIds.length), 'and no longer');
  await board.key('Mod+D');
  await board.until(elements => elements.length === 6, 'there is a copy of each');
  await board.key('Backspace');
  await board.until(elements => elements.length === 3, 'the copies are gone');
  await board.key('Mod+A', 'Mod+Shift+L');
  await board.until(elements => elements.every(({ locked }) => locked), 'all are locked');
  await board.key('Backspace');
  await board.key('Mod+Shift+L');
  await board.until(elements => elements.length === 3 && elements.every(({ locked }) => !locked), 'none was deleted, and all are free again');
});

test('the list of keys opens and closes, and the board has the keys again', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  await board.letter('?');
  await expect(board.part('shortcuts')).toBeVisible();
  await board.part('shortcuts').press('Escape');
  await expect(board.part('shortcuts')).toHaveCount(0);
  await expect(board.part('keys')).toBeFocused();
});

test('the words of what is picked grow a step by key, and back', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, pair());
  const words = (elements: readonly DrawingElement[]) => elements.flatMap(element => (element.type === 'text' && element.containerId === 'one' ? [element.fontSize] : []))[0];
  const was = words(await board.until(() => true, ''));
  await board.tap([40, 20]);
  await expect(board.part('selection')).toBeInViewport();
  await board.key('Mod+Shift+.');
  await board.until(elements => words(elements) > was, 'they are larger');
  await board.key('Mod+Shift+,');
  await board.until(elements => words(elements) === was, 'they are as they were');
});

test('after each window the board has the keys again, and what was picked is still picked', async t => {
  if (await isTouch(t)) t.skip('needs a hardware keyboard');
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const windows = { commands: () => board.key('Mod+/'), link: () => board.key('Mod+K'), find: () => board.key('Mod+F'), export: () => board.menu('savePicture'), shortcuts: () => board.letter('?') };
  for (const [id, open] of Object.entries(windows)) {
    await open();
    await expect(board.part(id), id).toBeVisible();
    await (id === 'find' ? board.part('find-words') : board.part(id)).press('Escape');
    await expect(board.part(id), id).toHaveCount(0);
    await expect(board.part('keys'), id).toBeFocused();
    await expect(board.part('selection'), id).toBeInViewport();
  }
  await board.key('ArrowRight');
  await board.until(elements => byId(elements, 'a').x === 1, 'and a key goes to it');
});

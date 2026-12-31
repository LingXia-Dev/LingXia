import { expect, type Fixture, test } from '@lingxia/test';
import { isPhone, isTouch, openBoard, still, three } from './board';
import { deviceOf, systemBack } from './device';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const pageName = async (t: Fixture) => (await t.app.nav.current()).name;

test('the system’s Back closes what is open, and only then leaves the board', async t => {
  const pressBack = systemBack(t);
  const board = await openBoard(t, three());
  await board.part('tool-more').click();
  await expect(board.part('menu-selectAll')).toBeVisible();
  await pressBack();
  await expect(board.part('menu-selectAll')).toHaveCount(0);
  await board.boardAction('savePicture', [60, 230]);
  await expect(board.part('export')).toBeVisible();
  await pressBack();
  await expect(board.part('export')).toHaveCount(0);
  expect(await pageName(t)).toBe('board');
  await pressBack();
  await expect.poll(() => pageName(t), { timeout: 8_000 }).toBe('home');
});

test('the system’s Back while words are typed keeps them', async t => {
  const pressBack = systemBack(t);
  const board = await openBoard(t, three());
  await board.tool('rectangle');
  await board.drag([40, 180], [160, 260]);
  await board.doubleTap([60, 40]);
  await board.words.type('没写完');
  // One puts the keyboard away, one ends typing, one leaves: which of them are one is up to the system.
  for (let i = 0; i < 4 && (await pageName(t)) === 'board'; i++) await pressBack();
  expect(await pageName(t)).toBe('home');
  await board.until(elements => elements.length === 5 && elements.some(element => element.type === 'text' && element.originalText === '没写完'), 'the shape and the words are in the file');
});

test('a phone on its side has every button on the page, and draws where the finger is', async t => {
  if (!(await isTouch(t)) || !(await isPhone(t))) t.skip('needs a phone');
  const { turnOver } = deviceOf(t);
  const board = await openBoard(t, three());
  await turnOver();
  await board.boardAction('fit', [60, 230]);
  await still(t);
  const { width, height } = await t.app.view.viewport();
  for (const id of ['tool', 'undo', 'redo', 'zoom-level']) {
    const box = await board.part(id).boundingBox();
    expect(box.x >= 0 && box.y >= 0 && box.x + box.width <= width + 0.5 && box.y + box.height <= height + 0.5, id).toBe(true);
  }
  await board.tool('ellipse');
  await board.drag([140, 180], [260, 240]);
  const made = (await board.until(elements => elements.length === 4, 'it is drawn'))[3];
  expect(Math.abs(made.x - 140) < 8 && Math.abs(made.y - 180) < 8 && Math.abs(made.width - 120) < 12).toBe(true);
});

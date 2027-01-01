import { expect, test } from '@lingxia/test';
import { sketch } from '@liulidesign/huaping/schema';
import { isPhone, isTouch, openBoard, openOwn, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('two fingers or the wheel zoom about where they are, and Fit shows all again', async t => {
  const board = await openBoard(t, three());
  const width = async (id: string) => (await board.part(id).boundingBox()).width;
  const before = await width('b');
  const [middle, box] = [await board.onPage([260, 100]), await board.surface.boundingBox()];
  await t.app.view.pinch(board.surface, { scale: 1.6, at: [middle[0] - box.x, middle[1] - box.y] });
  await still(t);
  expect((await width('b')) / before).toBeGreaterThan(1.3);
  const now = await board.part('b').boundingBox();
  expect(Math.hypot(now.x + now.width / 2 - middle[0], now.y + now.height / 2 - middle[1])).toBeLessThan(12);
  await board.boardMenu([260, 170], 'fit');
  await expect.poll(async () => Math.abs((await width('b')) - before) < 2, { timeout: 5_000 }).toBe(true);
});

test('the hand moves the paper, and nothing on it', async t => {
  const board = await openBoard(t, three());
  const file = await board.file();
  const before = await board.part('a').boundingBox();
  await board.tool('hand');
  const from = await board.onPage([60, 40]);
  await t.app.view.swipe({ from, to: [from[0] + 60, from[1] + 50], input: (await isTouch(t)) ? 'touch' : 'mouse' });
  await still(t);
  const after = await board.part('a').boundingBox();
  expect(Math.abs(after.x - before.x - 60)).toBeLessThan(12);
  expect(Math.abs(after.y - before.y - 50)).toBeLessThan(12);
  await board.saved();
  expect(await board.file()).toBe(file);
});

test('a word is found out of sight, step by step', async t => {
  const far = sketch().shape('near', 'rectangle', [0, 0, 160, 80], { text: '登录页' }).shape('far', 'rectangle', [6000, 4000, 160, 80], { text: '登录失败' }).drawing();
  const board = await openBoard(t, far);
  if (await isTouch(t)) await board.boardAction('find', [80, 200]);
  else await board.key('Mod+F');
  await board.part('find-words').fill('登录');
  await expect(board.part('find')).toContainText('1/2');
  await board.part('find-next').click();
  await expect(board.part('find')).toContainText('2/2');
  await still(t);
  await expect(board.part('far')).toBeInViewport();
  await board.part('find-close').click();
  await expect(board.part('find')).toHaveCount(0);
});

test('read only, it moves and zooms but takes no edit', async t => {
  await openOwn(t, 'sign-in', 'read');
  const { view } = t.app;
  await expect(view.testId('board-tool')).toHaveCount(0);
  await expect(view.testId('board-login')).toBeAttached();
  const place = () => view.testId('board-login').boundingBox();
  const was = await place();
  // A hand on a shape moves the whole paper, and picks nothing.
  const paper = await view.testId('board').boundingBox();
  const [x, y] = [was.x + was.width / 2 - paper.x, was.y + was.height / 2 - paper.y];
  await view.scrub(view.testId('board'), { from: [x, y], to: [x, y + 60] });
  const { y: at } = await place();
  expect(at).toBeGreaterThan(was.y + 30);
  await expect(view.testId('board-selection')).toHaveCount(0);
  await view.testId('board-zoom-level').click();
  await expect(view.testId('board-zoom-level')).toHaveText('100%');
  const seen = await place();
  await view.getByRole('radio', { name: '编辑' }).first().click();
  await expect(view.testId('board-tool')).toBeVisible();
  // Who saw something to change is still at it.
  const { x: left, width } = await place();
  expect(Math.abs(left - seen.x) + Math.abs(width - seen.width)).toBeLessThan(2);
});

for (const textScale of [1, 2])
  test(`everything on the bars is on the page, and the bar of what is selected is clear of it, with words ${textScale} times as large`, async t => {
    await t.app.view.environment({ textScale });
    const board = await openBoard(t, pair());
    await board.tap([20, 20]);
    await expect(board.part('selection')).toBeInViewport();
    const { width, height } = await t.app.view.viewport();
    const ids = ['tool', 'undo', 'redo', 'selection', 'selection-more', ...((await isPhone(t)) ? ['style'] : ['zoom'])];
    for (const id of ids) {
      const box = await board.part(id).boundingBox();
      expect(box.x, id).toBeGreaterThanOrEqual(0);
      expect(box.y, id).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width, id).toBeLessThanOrEqual(width + 0.5);
      expect(box.y + box.height, id).toBeLessThanOrEqual(height + 0.5);
    }
    const [bar, one] = [await board.part('selection').boundingBox(), await board.part('one').boundingBox()];
    const isOver = bar.x < one.x + one.width && one.x < bar.x + bar.width && bar.y < one.y + one.height && one.y < bar.y + bar.height;
    // A window this low has no place beside the shape for a bar with large words.
    if (height >= 400) expect(isOver).toBe(false);
  });

test('a board of thousands of elements takes a line and gives it back', async t => {
  await openOwn(t, 'large');
  const { view } = t.app;
  const surface = view.testId('board-surface');
  await still(t);
  await view.testId('board-tool-pen').click();
  await view.scrub(surface, { from: [80, 200], to: [260, 320], durationMs: 600 });
  await expect(view.testId('board-undo')).toBeEnabled();
  await view.testId('board-undo').click();
  await expect(view.testId('board-undo')).toBeDisabled();
  await still(t);
});

test('the wheel moves the paper, and zooms about the pointer while Mod is held', async t => {
  if (await isTouch(t)) t.skip('needs a mouse');
  const board = await openBoard(t, three());
  const before = await board.part('b').boundingBox();
  await t.app.view.wheel(board.surface, { deltaX: 48, deltaY: 48 });
  await still(t);
  const moved = await board.part('b').boundingBox();
  expect(Math.abs(moved.width - before.width)).toBeLessThan(0.5);
  expect(moved.x < before.x - 20 && moved.y < before.y - 20).toBe(true);
  const [{ x, y }, middle] = [await board.surface.boundingBox(), [moved.x + moved.width / 2, moved.y + moved.height / 2]];
  await t.app.view.wheel(board.surface, { deltaY: -96, ctrlKey: true, at: [middle[0] - x, middle[1] - y] });
  await still(t);
  const zoomed = await board.part('b').boundingBox();
  expect(zoomed.width).toBeGreaterThan(moved.width * 1.05);
  expect(Math.hypot(zoomed.x + zoomed.width / 2 - middle[0], zoomed.y + zoomed.height / 2 - middle[1])).toBeLessThan(6);
});

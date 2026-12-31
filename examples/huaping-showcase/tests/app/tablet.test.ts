import { expect, type Fixture, test } from '@lingxia/test';
import { byId, idsOf, isNear, isTablet, openBoard, pair, type Point, still, three } from './board';
import { deviceOf } from './device';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

const onlyTablet = async (t: Fixture) => { if (!(await isTablet(t))) t.skip('on a touch screen from 600 wide'); };
const middleOf = ({ x, y, width, height }: { x: number; y: number; width: number; height: number }): Point => [x + width / 2, y + height / 2];

test('a finger moves the paper from an empty place, and a shape from its own', async t => {
  await onlyTablet(t);
  const board = await openBoard(t, three());
  const file = await board.file();
  const before = await board.part('a').boundingBox();
  await board.drag([60, 250], [160, 310]);
  await still(t);
  const after = await board.part('a').boundingBox();
  expect(Math.abs(after.x - before.x - 100)).toBeLessThan(12);
  expect(Math.abs(after.y - before.y - 60)).toBeLessThan(12);
  await expect(board.part('selection')).toHaveCount(0);
  await board.saved();
  expect(await board.file()).toBe(file);
  await board.drag([60, 40], [60, 100]);
  const moved = await board.until(elements => byId(elements, 'a').y > 40, 'the shape moved');
  expect([byId(moved, 'b').y, byId(moved, 'c').y]).toEqual([60, 160]);
});

test('several are picked by a box while Pick several is on', async t => {
  await onlyTablet(t);
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.part('selection-several').click();
  await board.drag([170, 30], [570, 270]);
  await expect(board.part('selection')).toContainText('3');
});

test('More at the end of the tools has what the board can do', async t => {
  await onlyTablet(t);
  const board = await openBoard(t, three());
  const { width } = await t.app.view.viewport();
  const more = await board.part('tool-more').boundingBox();
  expect(more.x + more.width).toBeLessThanOrEqual(width);
  // No tool is out of sight: all but the two behind More on a small one are in the row.
  const last = await board.part('tool-eraser').boundingBox();
  expect(last.x + last.width).toBeLessThanOrEqual(more.x);
  await board.part('tool-more').click();
  for (const entry of ['selectAll', 'find', 'fit', 'savePicture']) await expect(board.part(`menu-${entry}`)).toBeVisible();
  await expect(board.part('tool-keep')).toBeVisible();
});

test('turned, the middle of the board stays in the middle, and nothing is changed', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  await board.drag([60, 250], [120, 290]);
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const file = await board.file();
  const away = async () => {
    const [paper, shape] = [middleOf(await board.surface.boundingBox()), middleOf(await board.part('b').boundingBox())];
    return [shape[0] - paper[0], shape[1] - paper[1]];
  };
  const before = await away();
  const back = await tablet.turnOver();
  const turned = await away();
  expect(Math.hypot(turned[0] - before[0], turned[1] - before[1])).toBeLessThan(3);
  await expect(board.part('selection')).toBeVisible();
  await board.drag([260, 100], [260, 150]);
  await board.until(elements => byId(elements, 'b').y > 90, 'it can be worked on');
  await board.undo();
  await board.until(elements => byId(elements, 'b').y === 60, 'and undone');
  await back();
  const again = await away();
  expect(Math.hypot(again[0] - before[0], again[1] - before[1])).toBeLessThan(3);
  expect(JSON.parse(await board.file()).elements).toHaveLength(JSON.parse(file).elements.length);
});

test('turned while words are typed, they are all there and in sight', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, pair());
  await board.doubleTap([90, 50]);
  await board.words.waitFor();
  await board.words.fill('转过来之前写的');
  await tablet.turnOver();
  await expect(board.words).toHaveValue('转过来之前写的');
  await expect(board.words).toBeInViewport();
  await board.words.fill('转过来之前写的，之后也写');
  await board.endWords();
  await board.until(elements => elements.some(element => element.type === 'text' && (element as unknown as { originalText: string }).originalText === '转过来之前写的，之后也写'), 'the words are in the file');
});

test('beside a panel the board is narrower, and keeps its tool and what is picked', async t => {
  await onlyTablet(t);
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeInViewport();
  const { width } = await board.surface.boundingBox();
  await t.app.view.testId('drill-open').click();
  await expect.poll(async () => (await board.surface.boundingBox()).width, { timeout: 5_000 }).toBeLessThan(width - 200);
  await still(t);
  await expect(board.part('selection')).toBeVisible();
  const [paper, bar] = [await board.surface.boundingBox(), await board.part('tool').boundingBox()];
  expect(bar.x).toBeGreaterThanOrEqual(paper.x);
  expect(bar.x + bar.width).toBeLessThanOrEqual(paper.x + paper.width);
  await board.part('selection-delete').click();
  await board.until(elements => elements.length === 2, 'what was picked is gone');
});

test('a pen draws, a finger then moves the paper, until it is told to draw', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  await board.tool('pen');
  await tablet.pen(await board.onPage([20, 200]), await board.onPage([160, 260]));
  const drawn = await board.until(elements => elements.length === 4, 'the stroke is there');
  const stroke = drawn.find(({ type }) => type === 'freedraw') as unknown as { x: number; y: number; width: number; height: number; points: unknown[]; pressures: unknown[]; simulatePressure: boolean };
  expect(isNear(stroke.width, 140, 14) && isNear(stroke.height, 60, 14)).toBe(true);
  expect(stroke.simulatePressure).toBe(false);
  expect(stroke.pressures).toHaveLength(stroke.points.length);

  // On this device somebody may have said before that fingers draw.
  await board.part('tool-more').click();
  const fingers = board.part('tool-finger');
  if ((await fingers.getAttribute('aria-checked')) === 'true') await fingers.click();
  else await fingers.press('Escape');
  await board.tool('pen');
  const before = await board.part('a').boundingBox();
  await board.drag([200, 220], [260, 260]);
  await still(t);
  expect((await board.part('a').boundingBox()).x - before.x).toBeGreaterThan(45);
  await board.saved();
  expect(idsOf(await board.until(() => true, ''))).toHaveLength(4);

  await board.part('tool-more').click();
  await board.part('tool-finger').click();
  await board.tool('pen');
  await board.drag([200, 220], [260, 260]);
  await board.until(elements => elements.length === 5, 'the finger draws');
});

test('two fingers move and zoom the paper as soon as the pen has written', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  await board.tool('pen');
  const before = await board.part('a').boundingBox();
  await tablet.pen(await board.onPage([20, 200]), await board.onPage([160, 260]), 200);
  await t.app.view.pinch(board.surface, { scale: 1.2, panX: 80, durationMs: 300 });
  await still(t);
  const after = await board.part('a').boundingBox();
  expect(after.width / before.width).toBeGreaterThan(1.12);
  await board.until(elements => elements.length === 4, 'the stroke stays');
});

test('a pen draws a box around several, and the eraser goes with it', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  await tablet.pen(await board.onPage([-15, -15]), await board.onPage([345, 160]));
  await expect(board.part('selection')).toContainText('2');
  await board.tool('eraser');
  await tablet.pen(await board.onPage([440, 200]), await board.onPage([500, 200]));
  const left = await board.until(elements => elements.length === 2, 'one is rubbed out');
  expect(idsOf(left)).toEqual(['a', 'b']);
});

test('a pen held still at the end of a stroke makes the clean shape', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  await board.tool('pen');
  const corners = [[20, 180], [90, 178], [160, 180], [161, 210], [160, 240], [90, 241], [20, 240], [19, 210], [21, 182]] as const;
  await tablet.penAlong(await Promise.all(corners.map(point => board.onPage(point))), 1_200);
  await board.until(elements => elements.length === 4 && elements[3].type === 'rectangle', 'a rectangle');
  await board.undo();
  await board.until(elements => elements.length === 4 && elements[3].type === 'freedraw', 'the ink');
});

test('a pen that goes around things picks them', async t => {
  await onlyTablet(t);
  const tablet = deviceOf(t);
  const board = await openBoard(t, three());
  const around = [[-20, 60], [-20, -30], [150, -40], [350, 0], [350, 170], [180, 170], [-10, 100]] as const;
  await tablet.penAlong(await Promise.all(around.map(point => board.onPage(point))));
  await expect(board.part('selection')).toContainText('2');
});

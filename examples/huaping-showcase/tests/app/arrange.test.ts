import { expect, test } from '@lingxia/test';
import { byId, isNear, isPhone, isTouch, openBoard, pair, still, three } from './board';

test.configure({ app: 'huaping-showcase', timeout: 120_000, pageHealth: { blank: false, frameGap: false } });

test('what is dragged moves with its label, and the arrow at it follows', async t => {
  const board = await openBoard(t, pair());
  const before = await board.until(() => true, '');
  await board.move([30, 20], [30, 170]);
  const after = await board.until(elements => byId(elements, 'one').y > 100, 'the shape moved');
  const by = byId(after, 'one').y - byId(before, 'one').y;
  const label = before.find(element => (element as { containerId?: string }).containerId === 'one')!;
  expect(Math.abs(byId(after, label.id).y - label.y - by)).toBeLessThan(1);
  expect(byId(after, 'two')).toEqual(byId(before, 'two'));
  expect(byId(after, 'join').height).toBeGreaterThan(60);
  await board.undo();
  const back = await board.until(elements => byId(elements, 'one').y === 0, 'one undo puts all of it back');
  expect(isNear(byId(back, 'join').height, byId(before, 'join').height)).toBe(true);
});

test('a corner makes it larger, the handle beside it turns it', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.drag([125, 85], [185, 145]);
  const larger = byId(await board.until(elements => byId(elements, 'a').width > 150, 'it is larger'), 'a');
  expect(Math.abs(larger.width - 180)).toBeLessThan(14);
  expect(Math.abs(larger.height - 140)).toBeLessThan(14);
  expect([larger.x, larger.y]).toEqual([0, 0]);
  await board.undo();
  await board.until(elements => byId(elements, 'a').width === 120, 'it is as before');
  // Above and beside the corner, clear of the buttons that add a shape on each side.
  const { width: shown } = await board.part('a').boundingBox();
  const { width: whole } = byId(await board.until(() => true, ''), 'a');
  const away = (6 + ((await isTouch(t)) ? 38 : 26) * 0.8) / (shown / whole);
  await board.drag([120 + away, -away], [120 + away, 80 + away]);
  const turned = byId(await board.until(elements => byId(elements, 'a').angle !== 0, 'it is turned'), 'a');
  // As far as the hand went around the middle.
  expect(Math.abs(turned.angle - 2 * Math.atan2(40 + away, 60 + away))).toBeLessThan(0.1);
  expect([turned.width, turned.height]).toEqual([120, 80]);
});

test('several are picked, grouped, moved as one and taken apart again', async t => {
  const board = await openBoard(t, three());
  if (await isTouch(t)) {
    await board.tap([60, 40]);
    await board.part('selection-several').click();
    await board.tap([260, 100]);
  } else await board.drag([-30, -30], [340, 150]);
  await board.menu('group');
  const grouped = await board.until(elements => byId(elements, 'a').groupIds.length === 1, 'they are a group');
  expect(byId(grouped, 'b').groupIds).toEqual(byId(grouped, 'a').groupIds);
  expect(byId(grouped, 'c').groupIds).toEqual([]);
  await board.drag([260, 100], [260, 220]);
  const moved = await board.until(elements => byId(elements, 'b').y > 150, 'one is dragged');
  expect(isNear(byId(moved, 'a').y, byId(moved, 'b').y - 60)).toBe(true);
  await board.menu('ungroup');
  await board.until(elements => elements.every(({ groupIds }) => !groupIds.length), 'the group is gone');
});

test('a press on a shape opens what can be done with it and leaves the drawing where it is', async t => {
  const board = await openBoard(t, three());
  const before = await board.part('c').boundingBox();
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeVisible();
  await still(t);
  expect(await board.part('c').boundingBox()).toEqual(before);
  await board.tap([60, 230]);
  await expect(board.part('selection')).toHaveCount(0);
  expect(await board.part('c').boundingBox()).toEqual(before);
});

test('two shapes that are picked are connected by the menu, once', async t => {
  const board = await openBoard(t, three());
  if (await isTouch(t)) {
    await board.tap([60, 40]);
    await board.part('selection-several').click();
    await board.tap([260, 100]);
  } else await board.drag([-30, -30], [340, 150]);
  await board.menu('connect');
  const made = await board.until(elements => elements.some(({ type }) => type === 'arrow'), 'an arrow joins them');
  const ends = made.find(({ type }) => type === 'arrow') as unknown as { startBinding: { elementId: string }; endBinding: { elementId: string } };
  expect([ends.startBinding.elementId, ends.endBinding.elementId]).toEqual(['a', 'b']);
  await board.tap([60, 40]);
  await board.drag([60, 40], [60, 220]);
  await board.until(elements => byId(elements, 'a').y > 150 && elements.find(({ type }) => type === 'arrow')!.y > 100, 'it follows them, and only what was pressed moved');
  await board.undo();
  await board.undo();
  await board.until(elements => elements.length === 3, 'each step is taken back');
});

test('aligned, spread out, mirrored and laid over one another by the menu', async t => {
  const board = await openBoard(t, three());
  await board.boardMenu([60, 230], 'selectAll');
  await board.menu('align-top', '对齐');
  await board.until(elements => elements.every(({ y }) => y === 0), 'all are at the top');
  await board.undo();
  await board.menu('distribute-x', '对齐');
  const spread = await board.until(elements => byId(elements, 'b').x !== 200, 'the middle one moved');
  expect(isNear(byId(spread, 'b').x, 210)).toBe(true);
  await board.undo();
  await board.until(elements => byId(elements, 'b').x === 200, 'back');
  await board.menu('flip-x');
  const flipped = await board.until(elements => byId(elements, 'a').x > 400, 'the first is at the other side');
  expect(['a', 'b', 'c'].map(id => Math.round(byId(flipped, id).x))).toEqual([420, 220, 0]);
  await board.undo();
  await board.until(elements => byId(elements, 'a').x === 0, 'and back again');
  await board.tap([400, 20]);
  await board.tap([60, 40]);
  await board.menu('front', '层级');
  const front = await board.until(elements => elements[2].id === 'a', 'it is over the others');
  expect(front.map(({ id }) => id)).toEqual(['b', 'c', 'a']);
  await board.menu('back', '层级');
  await board.until(elements => elements[0].id === 'a', 'it is under them');
});

test('a copy lands beside, a deletion comes back, and what is locked stays put', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await board.part('selection-duplicate').click();
  await board.until(elements => elements.length === 4, 'there is a copy');
  await board.part('selection-delete').click();
  await board.until(elements => elements.length === 3, 'the copy is gone');
  await board.tap([260, 100]);
  await board.menu('lock');
  await board.until(elements => byId(elements, 'b').locked === true, 'it is locked');
  await board.part('selection-unlock').waitFor();
  await board.drag([260, 100], [260, 240]);
  await board.tap([60, 40]);
  await board.drag([60, 40], [60, 100]);
  const after = await board.until(elements => byId(elements, 'a').y > 30, 'the other one moves');
  const { x, y, locked } = byId(after, 'b');
  expect({ x, y, locked }).toEqual({ x: 200, y: 60, locked: true });
});

test('a group is dragged without what is locked in it', async t => {
  const drawing = three();
  const board = await openBoard(t, { ...drawing, elements: drawing.elements.map(element => (element.id === 'c' ? element : { ...element, groupIds: ['g'], locked: element.id === 'b' })) });
  await board.tap([60, 0]);
  await expect(board.part('selection')).toBeInViewport();
  await board.drag([60, 40], [60, 190]);
  const after = await board.until(elements => byId(elements, 'a').y > 100, 'the free one moves');
  expect([byId(after, 'b').x, byId(after, 'b').y]).toEqual([200, 60]);
});

test('a frame around what is selected takes its name, and holds what is in it when it moves', async t => {
  const board = await openBoard(t, three());
  await board.tap([260, 100]);
  await board.menu('frame');
  const all = await board.until(elements => elements.some(({ type }) => type === 'frame'), 'the frame is there');
  const frame = all.find(({ type }) => type === 'frame')!;
  expect(byId(all, 'b').frameId).toBe(frame.id);
  expect(byId(all, 'a').frameId).toBeNull();
  await board.part('selection-text').click();
  await board.words.fill('第一阶段');
  await board.endWords();
  await board.until(elements => (byId(elements, frame.id) as unknown as { name: string }).name === '第一阶段', 'it has the name');
  const was = byId(all, 'b');
  // Its line is what is taken hold of, clear of the handles: inside it is what it holds.
  await board.drag([frame.x + frame.width / 4, frame.y + frame.height], [frame.x + frame.width / 4, frame.y + frame.height + 60]);
  const moved = await board.until(elements => byId(elements, frame.id).y !== frame.y, 'the frame moved');
  expect(isNear(byId(moved, 'b').y - was.y, byId(moved, frame.id).y - frame.y)).toBe(true);
  expect(byId(moved, 'a').y).toBe(0);
});

test('the style of what is selected is set beside the board, or on a phone behind its button', async t => {
  const board = await openBoard(t, three());
  await board.tap([60, 40]);
  await expect(board.part('selection')).toBeVisible();
  for (const [id, field, value] of [['stroke-red', 'strokeColor', '#e03131'], ['fill-mint', 'backgroundColor', '#b2f2bb']] as const) {
    await board.style(id);
    await board.until(elements => (byId(elements, 'a') as unknown as Record<string, unknown>)[field] === value, `${field} is ${value}`);
  }
  await board.styleNamed('虚线');
  await board.until(elements => byId(elements, 'a').strokeStyle === 'dashed', 'its line is dashed');
  expect(byId(await board.until(() => true, ''), 'b').strokeStyle).toBe('solid');
});

test('a finger goes around several while Pick several is on', async t => {
  if (!(await isTouch(t))) t.skip('needs a touch screen');
  const board = await openBoard(t, three());
  await board.tap([480, 200]);
  await board.part('selection-several').click();
  const around = [[-20, 60], [-20, -30], [150, -40], [350, 0], [350, 170], [180, 170], [-10, 100]] as const;
  const finger = await board.hold(around[0]);
  for (const point of around.slice(1)) await finger.moveTo(await board.onPage(point));
  await finger.up();
  await expect(board.part('selection')).toContainText('3');
});
